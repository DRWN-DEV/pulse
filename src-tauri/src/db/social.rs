use crate::db::Database;
use crate::models::{CreateSocialAccountInput, SocialAccount, UpdateSocialAccountInput};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

fn map_social_row(r: &rusqlite::Row<'_>) -> Result<SocialAccount, rusqlite::Error> {
    Ok(SocialAccount {
        id: r.get(0)?,
        name: r.get(1)?,
        platform: r.get(2)?,
        account_label: r.get::<_, String>(3).unwrap_or_default(),
        url: r.get(4)?,
        current_url: r.get(5)?,
        icon: r.get(6)?,
        color: r.get(7)?,
        profile_dir_key: r.get(8)?,
        is_pinned: r.get::<_, i64>(9)? != 0,
        auto_sleep_mins: r.get(10)?,
        muted: r.get::<_, i64>(11)? != 0,
        feed_blocker: r.get::<_, i64>(12)? != 0,
        zoom_level: r.get(13)?,
        user_agent_mode: r.get(14)?,
        sort_order: r.get(15)?,
        runtime_state: "sleeping".to_string(),
        last_active_at: None,
    })
}

impl Database {
    pub fn list_social_accounts(&self) -> Result<Vec<SocialAccount>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, platform, account_label, url, current_url, icon, color, profile_dir_key,
                        is_pinned, auto_sleep_mins, muted, feed_blocker, zoom_level, user_agent_mode, sort_order
                 FROM social_accounts
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], map_social_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_social_account(&self, id: &str) -> Result<Option<SocialAccount>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, name, platform, account_label, url, current_url, icon, color, profile_dir_key,
                    is_pinned, auto_sleep_mins, muted, feed_blocker, zoom_level, user_agent_mode, sort_order
             FROM social_accounts WHERE id = ?1",
            params![id],
            map_social_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn create_social_account(&self, input: CreateSocialAccountInput) -> Result<SocialAccount, String> {
        let id = format!("social-{}", Uuid::new_v4());
        let short_key = Uuid::new_v4().to_string().chars().take(8).collect::<String>();
        let clean_platform: String = input
            .platform
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        let profile_dir_key = format!(
            "{}_{}",
            if clean_platform.is_empty() { "custom" } else { &clean_platform },
            short_key
        );
        let now = Utc::now().to_rfc3339();
        let normalized_url = if input.url.starts_with("http://") || input.url.starts_with("https://") {
            input.url.trim().to_string()
        } else {
            format!("https://{}", input.url.trim())
        };
        let sleep_mins = input.auto_sleep_mins.unwrap_or(15).clamp(0, 240);
        let account_label = input
            .account_label
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let order: i64 = conn
                .query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM social_accounts", [], |r| r.get(0))
                .unwrap_or(0);
            conn.execute(
                "INSERT INTO social_accounts (id, name, platform, account_label, url, current_url, icon, color, profile_dir_key, is_pinned, auto_sleep_mins, muted, feed_blocker, zoom_level, user_agent_mode, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?8, 1, ?9, 0, 0, 1.0, 'desktop', ?10, ?11)",
                params![
                    id,
                    input.name.trim(),
                    input.platform.trim(),
                    account_label,
                    normalized_url,
                    input.icon,
                    input.color,
                    profile_dir_key,
                    sleep_mins,
                    order,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_social_account(&id)?
            .ok_or_else(|| "Social account missing after creation".to_string())
    }

    pub fn update_social_account(&self, input: UpdateSocialAccountInput) -> Result<SocialAccount, String> {
        let existing = self
            .get_social_account(&input.id)?
            .ok_or_else(|| format!("Social account not found: {}", input.id))?;
        let name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or(existing.name);
        let account_label = input
            .account_label
            .as_deref()
            .map(str::trim)
            .map(str::to_string)
            .unwrap_or(existing.account_label);
        let url = match input.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(u) if u.starts_with("http://") || u.starts_with("https://") => u.to_string(),
            Some(u) => format!("https://{u}"),
            None => existing.url,
        };
        let color = input
            .color
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or(existing.color);
        let auto_sleep_mins = input
            .auto_sleep_mins
            .map(|m| m.clamp(0, 240))
            .unwrap_or(existing.auto_sleep_mins);
        let is_pinned = input.is_pinned.unwrap_or(existing.is_pinned);

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE social_accounts
                 SET name = ?2, account_label = ?3, url = ?4, color = ?5, auto_sleep_mins = ?6, is_pinned = ?7
                 WHERE id = ?1",
                params![
                    input.id,
                    name,
                    account_label,
                    url,
                    color,
                    auto_sleep_mins,
                    if is_pinned { 1 } else { 0 }
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_social_account(&input.id)?
            .ok_or_else(|| "Social account disappeared after update".to_string())
    }

    pub fn delete_social_account(&self, id: &str) -> Result<Option<String>, String> {
        let acc = self.get_social_account(id)?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM social_accounts WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(acc.map(|a| a.profile_dir_key))
    }

    pub fn update_social_current_url(&self, id: &str, url: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("UPDATE social_accounts SET current_url = ?2 WHERE id = ?1", params![id, url])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_social_muted(&self, id: &str, muted: bool) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE social_accounts SET muted = ?2 WHERE id = ?1",
            params![id, if muted { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_social_sleep_mins(&self, id: &str, mins: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE social_accounts SET auto_sleep_mins = ?2 WHERE id = ?1",
            params![id, mins.clamp(0, 240)],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_social_feed_blocker(&self, id: &str, enabled: bool) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE social_accounts SET feed_blocker = ?2 WHERE id = ?1",
            params![id, if enabled { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_social_zoom(&self, id: &str, zoom: f64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE social_accounts SET zoom_level = ?2 WHERE id = ?1",
            params![id, zoom.clamp(0.5, 2.0)],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_social_ua_mode(&self, id: &str, mode: &str) -> Result<(), String> {
        let normalized = if mode == "mobile" { "mobile" } else { "desktop" };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE social_accounts SET user_agent_mode = ?2 WHERE id = ?1",
            params![id, normalized],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod multi_account_tests {
    use super::*;

    #[test]
    fn supports_multiple_isolated_accounts_per_platform_and_updates() {
        let tmp = std::env::temp_dir().join(format!(
            "pulse_multi_social_{}.db",
            Uuid::new_v4()
        ));
        let db = Database::open(&tmp).expect("open temp db");

        let a1 = db
            .create_social_account(CreateSocialAccountInput {
                name: "TikTok Creator".into(),
                platform: "tiktok".into(),
                account_label: Some("@creator_studio".into()),
                url: "https://www.tiktok.com".into(),
                icon: "music".into(),
                color: "#FF0050".into(),
                auto_sleep_mins: Some(20),
            })
            .expect("create tiktok 2");
        let a2 = db
            .create_social_account(CreateSocialAccountInput {
                name: "TikTok Agency".into(),
                platform: "tiktok".into(),
                account_label: Some("@agency_ops".into()),
                url: "https://www.tiktok.com".into(),
                icon: "music".into(),
                color: "#10B981".into(),
                auto_sleep_mins: Some(30),
            })
            .expect("create tiktok 3");

        assert_ne!(a1.profile_dir_key, a2.profile_dir_key);
        assert!(a1.profile_dir_key.starts_with("tiktok_"));
        assert!(a2.profile_dir_key.starts_with("tiktok_"));
        assert_eq!(a1.account_label, "@creator_studio");

        let updated = db
            .update_social_account(UpdateSocialAccountInput {
                id: a1.id.clone(),
                name: Some("TikTok Main Creator".into()),
                account_label: Some("@darwin_creator".into()),
                url: None,
                color: Some("#A855F7".into()),
                auto_sleep_mins: Some(45),
                is_pinned: None,
            })
            .expect("update account");
        assert_eq!(updated.name, "TikTok Main Creator");
        assert_eq!(updated.account_label, "@darwin_creator");
        assert_eq!(updated.color, "#A855F7");
        assert_eq!(updated.auto_sleep_mins, 45);

        // Verify Keep Alive (0 = Never auto-sleep) persists without clamping up to 1
        db.set_social_sleep_mins(&a1.id, 0).expect("set keep alive");
        let keep_alive = db.get_social_account(&a1.id).expect("read").expect("exists");
        assert_eq!(keep_alive.auto_sleep_mins, 0);
        assert_eq!(updated.profile_dir_key, a1.profile_dir_key);

        let all_tiktok: Vec<_> = db
            .list_social_accounts()
            .unwrap()
            .into_iter()
            .filter(|a| a.platform == "tiktok")
            .collect();
        assert_eq!(all_tiktok.len(), 3); // seeded main + 2 new isolated accounts

        let removed_key = db.delete_social_account(&a2.id).unwrap();
        assert_eq!(removed_key, Some(a2.profile_dir_key));
        assert!(db.get_social_account(&a1.id).unwrap().is_some());

        let _ = std::fs::remove_file(&tmp);
    }
}
