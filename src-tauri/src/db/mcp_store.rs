use crate::db::Database;
use crate::models::{AppSettings, McpServerConfig, UpdateSettingsInput, UpsertMcpServerInput};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use std::collections::HashMap;
use uuid::Uuid;

impl Database {
    pub fn list_mcp_servers(&self) -> Result<Vec<McpServerConfig>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, transport, command, args_json, env_json, url, headers_json, enabled, auto_restart, preset_key
                 FROM mcp_servers
                 ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let args_str: String = r.get(4)?;
                let env_str: String = r.get(5)?;
                let headers_str: String = r.get(7)?;
                Ok(McpServerConfig {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    transport: r.get(2)?,
                    command: r.get(3)?,
                    args: serde_json::from_str(&args_str).unwrap_or_default(),
                    env: serde_json::from_str(&env_str).unwrap_or_default(),
                    url: r.get(6)?,
                    headers: serde_json::from_str(&headers_str).unwrap_or_default(),
                    enabled: r.get::<_, i64>(8)? != 0,
                    auto_restart: r.get::<_, i64>(9)? != 0,
                    preset_key: r.get(10)?,
                    status: "disconnected".to_string(),
                    last_error: None,
                    tool_count: 0,
                    resource_count: 0,
                    prompt_count: 0,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_mcp_server(&self, id: &str) -> Result<Option<McpServerConfig>, String> {
        Ok(self.list_mcp_servers()?.into_iter().find(|s| s.id == id))
    }

    pub fn upsert_mcp_server(&self, input: UpsertMcpServerInput) -> Result<McpServerConfig, String> {
        let now = Utc::now().to_rfc3339();
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("mcp-{}", Uuid::new_v4()));
        let args_json = serde_json::to_string(&input.args.unwrap_or_default()).map_err(|e| e.to_string())?;
        let env_json = serde_json::to_string(&input.env.unwrap_or_default()).map_err(|e| e.to_string())?;
        let headers_json = serde_json::to_string(&input.headers.unwrap_or_default()).map_err(|e| e.to_string())?;
        let enabled = if input.enabled.unwrap_or(true) { 1 } else { 0 };
        let auto_restart = if input.auto_restart.unwrap_or(true) { 1 } else { 0 };

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let exists: i64 = conn
                .query_row("SELECT COUNT(*) FROM mcp_servers WHERE id = ?1", params![id], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if exists > 0 {
                conn.execute(
                    "UPDATE mcp_servers SET name = ?2, transport = ?3, command = ?4, args_json = ?5,
                                            env_json = ?6, url = ?7, headers_json = ?8, enabled = ?9,
                                            auto_restart = ?10, preset_key = ?11, updated_at = ?12
                     WHERE id = ?1",
                    params![
                        id,
                        input.name.trim(),
                        input.transport,
                        input.command,
                        args_json,
                        env_json,
                        input.url,
                        headers_json,
                        enabled,
                        auto_restart,
                        input.preset_key,
                        now
                    ],
                )
                .map_err(|e| e.to_string())?;
            } else {
                conn.execute(
                    "INSERT INTO mcp_servers (id, name, transport, command, args_json, env_json, url, headers_json, enabled, auto_restart, preset_key, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                    params![
                        id,
                        input.name.trim(),
                        input.transport,
                        input.command,
                        args_json,
                        env_json,
                        input.url,
                        headers_json,
                        enabled,
                        auto_restart,
                        input.preset_key,
                        now
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        self.get_mcp_server(&id)?
            .ok_or_else(|| "MCP server missing after upsert".to_string())
    }

    pub fn delete_mcp_server(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM mcp_servers WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn import_mcp_servers_json(&self, raw_json: &str) -> Result<Vec<McpServerConfig>, String> {
        let val: serde_json::Value =
            serde_json::from_str(raw_json).map_err(|e| format!("Invalid JSON: {e}"))?;
        let servers_obj = val
            .get("mcpServers")
            .and_then(|v| v.as_object())
            .or_else(|| val.as_object())
            .ok_or_else(|| "Expected an object with `mcpServers` map".to_string())?;

        let mut imported = Vec::new();
        for (name, cfg) in servers_obj {
            let Some(obj) = cfg.as_object() else {
                continue;
            };
            let url = obj
                .get("url")
                .or_else(|| obj.get("serverUrl"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let command = obj
                .get("command")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let transport = if url.is_some() && command.is_none() {
                "http".to_string()
            } else {
                "stdio".to_string()
            };
            let args: Vec<String> = obj
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let env: HashMap<String, String> = obj
                .get("env")
                .and_then(|v| v.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            let headers: HashMap<String, String> = obj
                .get("headers")
                .and_then(|v| v.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                        .collect()
                })
                .unwrap_or_default();

            let created = self.upsert_mcp_server(UpsertMcpServerInput {
                id: None,
                name: name.clone(),
                transport,
                command,
                args: Some(args),
                env: Some(env),
                url,
                headers: Some(headers),
                enabled: Some(true),
                auto_restart: Some(true),
                preset_key: None,
            })?;
            imported.push(created);
        }
        Ok(imported)
    }

    // ---- Settings ----
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_app_settings(&self, has_api_key: bool) -> Result<AppSettings, String> {
        let get = |k: &str, default: &str| {
            self.get_setting(k)
                .ok()
                .flatten()
                .unwrap_or_else(|| default.to_string())
        };
        Ok(AppSettings {
            theme: get("theme", "dark"),
            accent: get("accent", "indigo"),
            motion_intensity: get("motion_intensity", "hyper"),
            performance_mode: get("performance_mode", "full_potential"),
            global_hotkey: get("global_hotkey", "Ctrl+Shift+Space"),
            default_sleep_mins: get("default_sleep_mins", "15").parse().unwrap_or(15),
            focus_shield_auto: get("focus_shield_auto", "true") == "true",
            focus_sound_enabled: get("focus_sound_enabled", "true") == "true",
            minimize_to_tray: get("minimize_to_tray", "true") == "true",
            reminder_notifications: get("reminder_notifications", "true") == "true",
            auto_backup_hours: get("auto_backup_hours", "6").parse().unwrap_or(6),
            mcp_server_port: get("mcp_server_port", "41937").parse().unwrap_or(41937),
            mcp_server_enabled: get("mcp_server_enabled", "true") == "true",
            ai_provider: get("ai_provider", "gemini"),
            ai_model: get("ai_model", "gemini-3.5-flash-lite"),
            ai_endpoint: get("ai_endpoint", ""),
            has_api_key,
        })
    }

    pub fn update_app_settings(&self, input: UpdateSettingsInput, has_api_key: bool) -> Result<AppSettings, String> {
        if let Some(v) = input.theme {
            self.set_setting("theme", &v)?;
        }
        if let Some(v) = input.accent {
            self.set_setting("accent", &v)?;
        }
        if let Some(v) = input.motion_intensity {
            self.set_setting("motion_intensity", &v)?;
        }
        if let Some(v) = input.performance_mode {
            let clean = match v.trim().to_ascii_lowercase().as_str() {
                "eco" => "eco",
                "balanced" => "balanced",
                _ => "full_potential",
            };
            self.set_setting("performance_mode", clean)?;
            self.apply_performance_mode(clean);
        }
        if let Some(v) = input.global_hotkey {
            self.set_setting("global_hotkey", &v)?;
        }
        if let Some(v) = input.default_sleep_mins {
            self.set_setting("default_sleep_mins", &v.clamp(1, 240).to_string())?;
        }
        if let Some(v) = input.focus_shield_auto {
            self.set_setting("focus_shield_auto", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.focus_sound_enabled {
            self.set_setting("focus_sound_enabled", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.minimize_to_tray {
            self.set_setting("minimize_to_tray", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.reminder_notifications {
            self.set_setting("reminder_notifications", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.auto_backup_hours {
            self.set_setting("auto_backup_hours", &v.clamp(1, 168).to_string())?;
        }
        if let Some(v) = input.mcp_server_port {
            self.set_setting("mcp_server_port", &v.to_string())?;
        }
        if let Some(v) = input.mcp_server_enabled {
            self.set_setting("mcp_server_enabled", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.ai_provider {
            self.set_setting("ai_provider", &v)?;
        }
        if let Some(v) = input.ai_model {
            self.set_setting("ai_model", &v)?;
        }
        if let Some(v) = input.ai_endpoint {
            self.set_setting("ai_endpoint", &v)?;
        }
        self.get_app_settings(has_api_key)
    }
}
