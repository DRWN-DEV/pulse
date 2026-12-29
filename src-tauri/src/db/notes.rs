use crate::db::tasks::sanitize_fts_query;
use crate::db::Database;
use crate::models::{CreateNoteInput, Note, UpdateNoteInput};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

impl Database {
    pub fn list_notes(&self) -> Result<Vec<Note>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, content_md, task_id, social_account_id, pinned, created_at, updated_at
                 FROM notes
                 ORDER BY pinned DESC, updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Note {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    content_md: r.get(2)?,
                    task_id: r.get(3)?,
                    social_account_id: r.get(4)?,
                    pinned: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_note(&self, id: &str) -> Result<Option<Note>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, title, content_md, task_id, social_account_id, pinned, created_at, updated_at FROM notes WHERE id = ?1",
            params![id],
            |r| {
                Ok(Note {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    content_md: r.get(2)?,
                    task_id: r.get(3)?,
                    social_account_id: r.get(4)?,
                    pinned: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn create_note(&self, input: CreateNoteInput) -> Result<Note, String> {
        let id = format!("note-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO notes (id, title, content_md, task_id, social_account_id, pinned, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![
                    id,
                    input.title.trim(),
                    input.content_md.unwrap_or_default(),
                    input.task_id,
                    input.social_account_id,
                    if input.pinned.unwrap_or(false) { 1 } else { 0 },
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_note(&id)?
            .ok_or_else(|| "Note missing after creation".to_string())
    }

    pub fn update_note(&self, input: UpdateNoteInput) -> Result<Note, String> {
        let existing = self
            .get_note(&input.id)?
            .ok_or_else(|| format!("Note not found: {}", input.id))?;
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE notes SET title = ?2, content_md = ?3, task_id = ?4, social_account_id = ?5, pinned = ?6, updated_at = ?7
                 WHERE id = ?1",
                params![
                    input.id,
                    input.title.unwrap_or(existing.title),
                    input.content_md.unwrap_or(existing.content_md),
                    input.task_id.unwrap_or(existing.task_id),
                    input.social_account_id.unwrap_or(existing.social_account_id),
                    if input.pinned.unwrap_or(existing.pinned) { 1 } else { 0 },
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_note(&input.id)?
            .ok_or_else(|| "Note missing after update".to_string())
    }

    pub fn delete_note(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM notes WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn search_notes_fts(&self, query: &str, limit: usize) -> Result<Vec<Note>, String> {
        let sanitized = sanitize_fts_query(query);
        if sanitized.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT n.id, n.title, n.content_md, n.task_id, n.social_account_id, n.pinned, n.created_at, n.updated_at
                 FROM notes n
                 INNER JOIN notes_fts f ON f.note_id = n.id
                 WHERE notes_fts MATCH ?1
                 ORDER BY rank
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![sanitized, limit as i64], |r| {
                Ok(Note {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    content_md: r.get(2)?,
                    task_id: r.get(3)?,
                    social_account_id: r.get(4)?,
                    pinned: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }
}
