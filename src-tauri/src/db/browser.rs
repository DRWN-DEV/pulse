use crate::db::Database;
use crate::models::{
    BrowserBookmark, BrowserHistoryEntry, BrowserSettings, ScrapeRecipe, ScrapeSnapshot,
    UpsertBookmarkInput, UpsertScrapeRecipeInput,
};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

impl Database {
    pub fn get_browser_settings(&self) -> BrowserSettings {
        self.get_setting("browser_settings_json")
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<BrowserSettings>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_browser_settings(
        &self,
        settings: &BrowserSettings,
    ) -> Result<BrowserSettings, String> {
        let mut clean = settings.clone();
        clean.tab_layout = if clean.tab_layout == "sidebar" {
            "sidebar".to_string()
        } else {
            "top".to_string()
        };
        clean.adblock_level = crate::browser::adblock::normalize_shield_level(&clean.adblock_level);
        clean.auto_sleep_mins = clean.auto_sleep_mins.clamp(0, 240);
        let json_str = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
        self.set_setting("browser_settings_json", &json_str)?;
        Ok(clean)
    }

    pub fn list_browser_bookmarks(&self) -> Result<Vec<BrowserBookmark>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, url, folder, favicon_color, is_speed_dial, sort_order, created_at
                 FROM browser_bookmarks
                 ORDER BY is_speed_dial DESC, sort_order ASC, created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(BrowserBookmark {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    url: r.get(2)?,
                    folder: r.get(3)?,
                    favicon_color: r.get(4)?,
                    is_speed_dial: r.get::<_, i64>(5)? != 0,
                    sort_order: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_browser_bookmark(
        &self,
        input: UpsertBookmarkInput,
    ) -> Result<BrowserBookmark, String> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("bmk-{}", &Uuid::new_v4().to_string()[..8]));
        let now = Utc::now().to_rfc3339();
        let url = if input.url.trim().starts_with("http://")
            || input.url.trim().starts_with("https://")
        {
            input.url.trim().to_string()
        } else {
            format!("https://{}", input.url.trim())
        };
        let title = if input.title.trim().is_empty() {
            url.clone()
        } else {
            input.title.trim().to_string()
        };
        let folder = input
            .folder
            .unwrap_or_else(|| "General".to_string())
            .trim()
            .to_string();
        let color = input
            .favicon_color
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "#06B6D4".to_string());
        let speed_dial = if input.is_speed_dial.unwrap_or(true) { 1 } else { 0 };

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let order: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM browser_bookmarks",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            conn.execute(
                "INSERT INTO browser_bookmarks (id, title, url, folder, favicon_color, is_speed_dial, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   title = excluded.title,
                   url = excluded.url,
                   folder = excluded.folder,
                   favicon_color = excluded.favicon_color,
                   is_speed_dial = excluded.is_speed_dial",
                params![id, title, url, folder, color, speed_dial, order, now],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_browser_bookmarks()?
            .into_iter()
            .find(|b| b.id == id)
            .ok_or_else(|| "Bookmark missing after save".to_string())
    }

    pub fn delete_browser_bookmark(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM browser_bookmarks WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn record_browser_history(&self, url: &str, title: &str) -> Result<(), String> {
        let clean_url = url.trim();
        if clean_url.is_empty() || clean_url == crate::browser::NEWTAB_URL {
            return Ok(());
        }
        let now = Utc::now().to_rfc3339();
        let clean_title = if title.trim().is_empty() {
            clean_url
        } else {
            title.trim()
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM browser_history WHERE url = ?1",
                params![clean_url],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(id) = existing {
            conn.execute(
                "UPDATE browser_history SET title = ?2, visit_count = visit_count + 1, last_visited_at = ?3 WHERE id = ?1",
                params![id, clean_title, now],
            )
            .map_err(|e| e.to_string())?;
        } else {
            let id = format!("hist-{}", &Uuid::new_v4().to_string()[..8]);
            conn.execute(
                "INSERT INTO browser_history (id, url, title, visit_count, last_visited_at) VALUES (?1, ?2, ?3, 1, ?4)",
                params![id, clean_url, clean_title, now],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn list_browser_history(
        &self,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<BrowserHistoryEntry>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let lim = (limit.clamp(1, 200)) as i64;
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            let like = format!("%{}%", q.to_lowercase());
            let mut stmt = conn
                .prepare(
                    "SELECT id, url, title, visit_count, last_visited_at
                     FROM browser_history
                     WHERE lower(url) LIKE ?1 OR lower(title) LIKE ?1
                     ORDER BY visit_count DESC, last_visited_at DESC
                     LIMIT ?2",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![like, lim], |r| {
                    Ok(BrowserHistoryEntry {
                        id: r.get(0)?,
                        url: r.get(1)?,
                        title: r.get(2)?,
                        visit_count: r.get(3)?,
                        last_visited_at: r.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, url, title, visit_count, last_visited_at
                     FROM browser_history
                     ORDER BY last_visited_at DESC
                     LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![lim], |r| {
                    Ok(BrowserHistoryEntry {
                        id: r.get(0)?,
                        url: r.get(1)?,
                        title: r.get(2)?,
                        visit_count: r.get(3)?,
                        last_visited_at: r.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        }
    }

    pub fn clear_browser_history(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM browser_history", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_scrape_recipes(&self) -> Result<Vec<ScrapeRecipe>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, domain_pattern, selector, extract_mode, notes, created_at
                 FROM scrape_recipes
                 ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ScrapeRecipe {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    domain_pattern: r.get(2)?,
                    selector: r.get(3)?,
                    extract_mode: r.get(4)?,
                    notes: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_scrape_recipe(
        &self,
        input: UpsertScrapeRecipeInput,
    ) -> Result<ScrapeRecipe, String> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("rcp-{}", &Uuid::new_v4().to_string()[..8]));
        let now = Utc::now().to_rfc3339();
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("Recipe name cannot be empty".to_string());
        }
        let domain_pattern = input.domain_pattern.unwrap_or_default().trim().to_string();
        let selector = input.selector.trim().to_string();
        let extract_mode = input
            .extract_mode
            .unwrap_or_else(|| "auto".to_string())
            .trim()
            .to_string();
        let notes = input.notes.unwrap_or_default();

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO scrape_recipes (id, name, domain_pattern, selector, extract_mode, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   domain_pattern = excluded.domain_pattern,
                   selector = excluded.selector,
                   extract_mode = excluded.extract_mode,
                   notes = excluded.notes",
                params![id, name, domain_pattern, selector, extract_mode, notes, now],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_scrape_recipes()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| "Scrape recipe missing after save".to_string())
    }

    pub fn delete_scrape_recipe(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM scrape_recipes WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_scrape_snapshot(
        &self,
        url: &str,
        domain: &str,
        title: &str,
        recipe_name: &str,
        word_count: i64,
        links_count: i64,
        images_count: i64,
        tables_count: i64,
        items_count: i64,
        summary_json: &str,
        payload_json: &str,
        diff_json: &str,
    ) -> Result<ScrapeSnapshot, String> {
        let id = format!("snap-{}", &Uuid::new_v4().to_string()[..10]);
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO scrape_snapshots
                 (id, url, domain, title, recipe_name, word_count, links_count, images_count, tables_count, items_count, summary_json, payload_json, diff_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    id,
                    url,
                    domain,
                    title,
                    recipe_name,
                    word_count,
                    links_count,
                    images_count,
                    tables_count,
                    items_count,
                    summary_json,
                    payload_json,
                    diff_json,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_scrape_snapshot(&id)?
            .ok_or_else(|| "Scrape snapshot missing after save".to_string())
    }

    pub fn get_scrape_snapshot(&self, id: &str) -> Result<Option<ScrapeSnapshot>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, url, domain, title, recipe_name, word_count, links_count, images_count, tables_count, items_count, summary_json, payload_json, diff_json, created_at
             FROM scrape_snapshots WHERE id = ?1",
            params![id],
            map_scrape_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn get_latest_scrape_for_url(&self, url: &str) -> Result<Option<ScrapeSnapshot>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, url, domain, title, recipe_name, word_count, links_count, images_count, tables_count, items_count, summary_json, payload_json, diff_json, created_at
             FROM scrape_snapshots
             WHERE url = ?1
             ORDER BY created_at DESC
             LIMIT 1",
            params![url],
            map_scrape_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn list_scrape_snapshots(&self, limit: usize) -> Result<Vec<ScrapeSnapshot>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, url, domain, title, recipe_name, word_count, links_count, images_count, tables_count, items_count, summary_json, payload_json, diff_json, created_at
                 FROM scrape_snapshots
                 ORDER BY created_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 100) as i64], map_scrape_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn delete_scrape_snapshot(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM scrape_snapshots WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn map_scrape_row(r: &rusqlite::Row<'_>) -> Result<ScrapeSnapshot, rusqlite::Error> {
    Ok(ScrapeSnapshot {
        id: r.get(0)?,
        url: r.get(1)?,
        domain: r.get(2)?,
        title: r.get(3)?,
        recipe_name: r.get(4)?,
        word_count: r.get(5)?,
        links_count: r.get(6)?,
        images_count: r.get(7)?,
        tables_count: r.get(8)?,
        items_count: r.get(9)?,
        summary_json: r.get(10)?,
        payload_json: r.get(11)?,
        diff_json: r.get(12)?,
        created_at: r.get(13)?,
    })
}
