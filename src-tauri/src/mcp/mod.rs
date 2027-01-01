pub mod ai;
pub mod client;
pub mod server;

use crate::db::Database;
use crate::models::{
    BuiltInMcpStatus, McpElicitationRequest, McpLogEntry, McpPromptInfo, McpResourceInfo,
    McpServerConfig, McpToolInfo,
};
use chrono::Utc;
use client::McpConnection;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

const MAX_LOG_ENTRIES: usize = 250;

pub struct ServerRuntimeState {
    pub status: String,
    pub last_error: Option<String>,
    pub tools: Vec<McpToolInfo>,
    pub resources: Vec<McpResourceInfo>,
    pub prompts: Vec<McpPromptInfo>,
    pub connection: Option<Arc<McpConnection>>,
}

impl Default for ServerRuntimeState {
    fn default() -> Self {
        Self {
            status: "disconnected".to_string(),
            last_error: None,
            tools: Vec::new(),
            resources: Vec::new(),
            prompts: Vec::new(),
            connection: None,
        }
    }
}

#[derive(Clone)]
pub struct McpManager {
    pub runtimes: Arc<RwLock<HashMap<String, ServerRuntimeState>>>,
    pub logs: Arc<Mutex<VecDeque<McpLogEntry>>>,
    pub builtin_running: Arc<AtomicBool>,
    pub builtin_port: Arc<AtomicU64>,
    pub builtin_requests: Arc<AtomicU64>,
    pub builtin_shutdown: Arc<Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
    app_handle: Arc<RwLock<Option<AppHandle>>>,
    automations: Arc<RwLock<Option<crate::automations::AutomationManager>>>,
    brain: Arc<RwLock<Option<crate::brain::BrainManager>>>,
    trends: Arc<RwLock<Option<crate::trends::TrendEngine>>>,
    darwin: Arc<RwLock<Option<crate::darwin::DarwinManager>>>,
    research: Arc<RwLock<Option<crate::research::ResearchEngine>>>,
    noca: Arc<RwLock<Option<crate::noca::NocaManager>>>,
    elicitations: Arc<Mutex<HashMap<String, tokio::sync::oneshot::Sender<Value>>>>,
    resource_subscriptions: Arc<RwLock<std::collections::HashSet<String>>>,
}

impl Default for McpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl McpManager {
    pub fn new() -> Self {
        Self {
            runtimes: Arc::new(RwLock::new(HashMap::new())),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES))),
            builtin_running: Arc::new(AtomicBool::new(false)),
            builtin_port: Arc::new(AtomicU64::new(41937)),
            builtin_requests: Arc::new(AtomicU64::new(0)),
            builtin_shutdown: Arc::new(Mutex::new(None)),
            app_handle: Arc::new(RwLock::new(None)),
            automations: Arc::new(RwLock::new(None)),
            brain: Arc::new(RwLock::new(None)),
            trends: Arc::new(RwLock::new(None)),
            darwin: Arc::new(RwLock::new(None)),
            research: Arc::new(RwLock::new(None)),
            noca: Arc::new(RwLock::new(None)),
            elicitations: Arc::new(Mutex::new(HashMap::new())),
            resource_subscriptions: Arc::new(RwLock::new(std::collections::HashSet::new())),
        }
    }

    pub async fn attach_app(&self, app: AppHandle) {
        *self.app_handle.write().await = Some(app);
    }

    pub async fn app_handle(&self) -> Option<AppHandle> {
        self.app_handle.read().await.clone()
    }

    pub async fn attach_automations(&self, mgr: crate::automations::AutomationManager) {
        *self.automations.write().await = Some(mgr);
    }

    pub async fn automation_manager(&self) -> Option<crate::automations::AutomationManager> {
        self.automations.read().await.clone()
    }

    pub async fn attach_brain(&self, mgr: crate::brain::BrainManager) {
        *self.brain.write().await = Some(mgr);
    }

    pub async fn brain_manager(&self) -> Option<crate::brain::BrainManager> {
        self.brain.read().await.clone()
    }

    pub async fn attach_trends(&self, mgr: crate::trends::TrendEngine) {
        *self.trends.write().await = Some(mgr);
    }

    pub async fn trend_engine(&self) -> Option<crate::trends::TrendEngine> {
        self.trends.read().await.clone()
    }

    pub async fn attach_darwin(&self, mgr: crate::darwin::DarwinManager) {
        *self.darwin.write().await = Some(mgr);
    }

    pub async fn darwin_manager(&self) -> Option<crate::darwin::DarwinManager> {
        self.darwin.read().await.clone()
    }

    pub async fn attach_research(&self, mgr: crate::research::ResearchEngine) {
        *self.research.write().await = Some(mgr);
    }

    pub async fn research_engine(&self) -> Option<crate::research::ResearchEngine> {
        self.research.read().await.clone()
    }

    pub async fn attach_noca(&self, mgr: crate::noca::NocaManager) {
        *self.noca.write().await = Some(mgr);
    }

    pub async fn noca_manager(&self) -> Option<crate::noca::NocaManager> {
        self.noca.read().await.clone()
    }

    pub async fn subscribe_resource(&self, uri: &str) {
        self.resource_subscriptions
            .write()
            .await
            .insert(uri.to_string());
    }

    pub async fn unsubscribe_resource(&self, uri: &str) {
        self.resource_subscriptions.write().await.remove(uri);
    }

    pub async fn request_elicitation(&self, req: McpElicitationRequest) -> Result<Value, String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Value>();
        self.elicitations
            .lock()
            .await
            .insert(req.request_id.clone(), tx);
        self.emit_event(
            "pulse://mcp-elicitation-request",
            serde_json::to_value(&req).unwrap_or(Value::Null),
        )
        .await;
        match tokio::time::timeout(std::time::Duration::from_secs(180), rx).await {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(_)) => Ok(serde_json::json!({ "action": "cancel" })),
            Err(_) => {
                self.elicitations.lock().await.remove(&req.request_id);
                Ok(serde_json::json!({ "action": "cancel" }))
            }
        }
    }

    pub async fn resolve_elicitation(&self, request_id: &str, response: Value) -> Result<(), String> {
        if let Some(tx) = self.elicitations.lock().await.remove(request_id) {
            let _ = tx.send(response);
            Ok(())
        } else {
            Err(format!("No pending MCP elicitation `{request_id}`"))
        }
    }

    pub async fn emit_event(&self, event: &str, payload: Value) {
        if let Some(app) = self.app_handle.read().await.as_ref() {
            let _ = app.emit(event, payload);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn push_log(
        &self,
        server_id: &str,
        server_name: &str,
        direction: &str,
        method: &str,
        payload: Value,
        duration_ms: Option<u64>,
        is_error: bool,
    ) {
        let entry = McpLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            server_id: server_id.to_string(),
            server_name: server_name.to_string(),
            direction: direction.to_string(),
            method: method.to_string(),
            payload,
            duration_ms,
            is_error,
        };
        {
            let mut logs = self.logs.lock().await;
            if logs.len() >= MAX_LOG_ENTRIES {
                logs.pop_front();
            }
            logs.push_back(entry.clone());
        }
        self.emit_event("pulse://mcp-log", serde_json::to_value(&entry).unwrap_or(Value::Null))
            .await;
    }

    pub async fn list_logs(&self) -> Vec<McpLogEntry> {
        let logs = self.logs.lock().await;
        logs.iter().cloned().collect()
    }

    pub async fn clear_logs(&self) {
        self.logs.lock().await.clear();
    }

    pub async fn connected_count(&self) -> usize {
        self.runtimes
            .read()
            .await
            .values()
            .filter(|r| r.status == "connected")
            .count()
    }

    pub async fn enrich_servers(&self, servers: Vec<McpServerConfig>) -> Vec<McpServerConfig> {
        let rt = self.runtimes.read().await;
        servers
            .into_iter()
            .map(|mut s| {
                if let Some(state) = rt.get(&s.id) {
                    s.status = state.status.clone();
                    s.last_error = state.last_error.clone();
                    s.tool_count = state.tools.len();
                    s.resource_count = state.resources.len();
                    s.prompt_count = state.prompts.len();
                }
                s
            })
            .collect()
    }

    pub async fn list_all_tools(&self) -> Vec<McpToolInfo> {
        let rt = self.runtimes.read().await;
        rt.values().flat_map(|s| s.tools.clone()).collect()
    }

    pub async fn list_all_resources(&self) -> Vec<McpResourceInfo> {
        let rt = self.runtimes.read().await;
        rt.values().flat_map(|s| s.resources.clone()).collect()
    }

    pub async fn list_all_prompts(&self) -> Vec<McpPromptInfo> {
        let rt = self.runtimes.read().await;
        rt.values().flat_map(|s| s.prompts.clone()).collect()
    }

    pub async fn connect_server(&self, db: &Database, server_id: &str) -> Result<McpServerConfig, String> {
        let (cfg, maybe_conn) = self.connect_once(db, server_id).await?;
        if cfg.transport == "stdio" && cfg.auto_restart {
            if let Some(conn_arc) = maybe_conn {
                let mgr_watch = self.clone();
                let db_watch = db.clone();
                let sid = cfg.id.clone();
                let sname = cfg.name.clone();
                tokio::spawn(async move {
                    if let Some(exit_rx) = conn_arc.take_exit_watcher().await {
                        if let Ok(reason) = exit_rx.await {
                            let still_active = {
                                let rt = mgr_watch.runtimes.read().await;
                                rt.get(&sid).map(|s| s.status == "connected").unwrap_or(false)
                            };
                            if still_active {
                                mgr_watch
                                    .push_log(
                                        &sid,
                                        &sname,
                                        "system",
                                        "process_crashed_restarting",
                                        serde_json::json!({ "reason": reason }),
                                        None,
                                        true,
                                    )
                                    .await;
                                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                let _ = mgr_watch.connect_once(&db_watch, &sid).await;
                            }
                        }
                    }
                });
            }
        }
        Ok(cfg)
    }

    async fn connect_once(
        &self,
        db: &Database,
        server_id: &str,
    ) -> Result<(McpServerConfig, Option<Arc<McpConnection>>), String> {
        let cfg = db
            .get_mcp_server(server_id)?
            .ok_or_else(|| format!("MCP server not found: {server_id}"))?;

        // Disconnect any prior active connection for this server cleanly
        self.disconnect_server(server_id).await;

        {
            let mut rt = self.runtimes.write().await;
            let entry = rt.entry(server_id.to_string()).or_default();
            entry.status = "connecting".to_string();
            entry.last_error = None;
        }
        self.emit_event("pulse://mcp-status-changed", Value::Null).await;

        let conn_res = McpConnection::connect(&cfg, self.clone()).await;
        match conn_res {
            Ok((conn, tools, resources, prompts)) => {
                let conn_arc = Arc::new(conn);
                {
                    let mut rt = self.runtimes.write().await;
                    let entry = rt.entry(server_id.to_string()).or_default();
                    entry.status = "connected".to_string();
                    entry.last_error = None;
                    entry.tools = tools;
                    entry.resources = resources;
                    entry.prompts = prompts;
                    entry.connection = Some(conn_arc.clone());
                }
                self.push_log(
                    &cfg.id,
                    &cfg.name,
                    "system",
                    "connected",
                    serde_json::json!({ "transport": cfg.transport, "protocol": "2025-03-26" }),
                    None,
                    false,
                )
                .await;

                self.emit_event("pulse://mcp-status-changed", Value::Null).await;
                if let Some(brain) = self.brain_manager().await {
                    tokio::spawn(async move {
                        let _ = brain.reindex_all_memories().await;
                    });
                }
                let fallback = cfg.clone();
                let updated = self
                    .enrich_servers(vec![cfg])
                    .await
                    .into_iter()
                    .next()
                    .unwrap_or(fallback);
                Ok((updated, Some(conn_arc)))
            }
            Err(err) => {
                {
                    let mut rt = self.runtimes.write().await;
                    let entry = rt.entry(server_id.to_string()).or_default();
                    entry.status = "error".to_string();
                    entry.last_error = Some(err.clone());
                    entry.connection = None;
                }
                self.push_log(
                    &cfg.id,
                    &cfg.name,
                    "system",
                    "connect_error",
                    serde_json::json!({ "error": err }),
                    None,
                    true,
                )
                .await;
                self.emit_event("pulse://mcp-status-changed", Value::Null).await;
                Err(err)
            }
        }
    }

    pub async fn disconnect_server(&self, server_id: &str) {
        let old_conn = {
            let mut rt = self.runtimes.write().await;
            if let Some(state) = rt.get_mut(server_id) {
                state.status = "disconnected".to_string();
                state.last_error = None;
                state.tools.clear();
                state.resources.clear();
                state.prompts.clear();
                state.connection.take()
            } else {
                None
            }
        };
        if let Some(conn) = old_conn {
            conn.shutdown().await;
        }
        self.emit_event("pulse://mcp-status-changed", Value::Null).await;
    }

    pub async fn call_tool(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: Value,
    ) -> Result<Value, String> {
        let conn = {
            let rt = self.runtimes.read().await;
            rt.get(server_id)
                .and_then(|s| s.connection.clone())
                .ok_or_else(|| "MCP server is not connected".to_string())?
        };
        conn.request(
            "tools/call",
            serde_json::json!({
                "name": tool_name,
                "arguments": if arguments.is_object() { arguments } else { serde_json::json!({}) }
            }),
        )
        .await
    }

    pub async fn read_resource(&self, server_id: &str, uri: &str) -> Result<Value, String> {
        let conn = {
            let rt = self.runtimes.read().await;
            rt.get(server_id)
                .and_then(|s| s.connection.clone())
                .ok_or_else(|| "MCP server is not connected".to_string())?
        };
        conn.request("resources/read", serde_json::json!({ "uri": uri }))
            .await
    }

    pub async fn get_prompt(
        &self,
        server_id: &str,
        name: &str,
        arguments: Value,
    ) -> Result<Value, String> {
        let conn = {
            let rt = self.runtimes.read().await;
            rt.get(server_id)
                .and_then(|s| s.connection.clone())
                .ok_or_else(|| "MCP server is not connected".to_string())?
        };
        conn.request(
            "prompts/get",
            serde_json::json!({
                "name": name,
                "arguments": if arguments.is_object() { arguments } else { serde_json::json!({}) }
            }),
        )
        .await
    }

    pub fn builtin_status(&self) -> BuiltInMcpStatus {
        let port = self.builtin_port.load(Ordering::Relaxed) as u16;
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "pulse.exe".to_string());
        BuiltInMcpStatus {
            running: self.builtin_running.load(Ordering::Relaxed),
            port,
            http_endpoint: format!("http://127.0.0.1:{port}/mcp"),
            executable_path: exe,
            exposed_tools: server::BUILT_IN_TOOL_COUNT,
            requests_served: self.builtin_requests.load(Ordering::Relaxed),
        }
    }

    pub async fn start_builtin_http_server(&self, db: Database, port: u16) -> Result<BuiltInMcpStatus, String> {
        self.stop_builtin_http_server().await;
        server::spawn_http_server(db, self.clone(), port).await?;
        Ok(self.builtin_status())
    }

    pub async fn stop_builtin_http_server(&self) {
        if let Some(tx) = self.builtin_shutdown.lock().await.take() {
            let _ = tx.send(());
        }
        self.builtin_running.store(false, Ordering::Relaxed);
    }
}
