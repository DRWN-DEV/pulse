use crate::db::Database;
use crate::models::{
    CreateGoalInput, CreateTaskInput, FocusSession, Goal, Subtask, Tag, Task, UpdateGoalInput,
    UpdateTaskInput,
};
use chrono::{Datelike, Duration, Local, NaiveDate, Utc, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const TAG_PALETTE: &[&str] = &[
    "#6366F1", "#10B981", "#F59E0B", "#F43F5E", "#06B6D4", "#8B5CF6", "#EC4899", "#14B8A6",
];

fn color_for_tag(name: &str) -> &'static str {
    let hash: usize = name.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    TAG_PALETTE[hash % TAG_PALETTE.len()]
}

pub fn load_subtasks(conn: &Connection, task_id: &str) -> Result<Vec<Subtask>, String> {
    let mut stmt = conn
        .prepare("SELECT id, task_id, title, is_done, sort_order FROM subtasks WHERE task_id = ?1 ORDER BY sort_order ASC, id ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![task_id], |r| {
            Ok(Subtask {
                id: r.get(0)?,
                task_id: r.get(1)?,
                title: r.get(2)?,
                is_done: r.get::<_, i64>(3)? != 0,
                sort_order: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn load_tags_for_task(conn: &Connection, task_id: &str) -> Result<Vec<Tag>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.name, t.color FROM tags t
             INNER JOIN task_tags tt ON tt.tag_id = t.id
             WHERE tt.task_id = ?1
             ORDER BY t.name ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![task_id], |r| {
            Ok(Tag {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn map_task_row(conn: &Connection, r: &rusqlite::Row<'_>) -> Result<Task, rusqlite::Error> {
    let id: String = r.get(0)?;
    let subtasks = load_subtasks(conn, &id).unwrap_or_default();
    let tags = load_tags_for_task(conn, &id).unwrap_or_default();
    Ok(Task {
        id,
        title: r.get(1)?,
        notes_md: r.get(2)?,
        status: r.get(3)?,
        horizon: r.get(4)?,
        priority: r.get(5)?,
        due_date: r.get(6)?,
        scheduled_date: r.get(7)?,
        time_block_start: r.get(8)?,
        time_block_end: r.get(9)?,
        effort_mins: r.get(10)?,
        actual_mins: r.get(11)?,
        recurrence_rule: r.get(12)?,
        goal_id: r.get(13)?,
        social_account_id: r.get(14)?,
        sort_order: r.get(15)?,
        completed_at: r.get(16)?,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
        subtasks,
        tags,
    })
}

fn sync_task_tags(conn: &Connection, task_id: &str, tag_names: &[String]) -> Result<(), String> {
    conn.execute("DELETE FROM task_tags WHERE task_id = ?1", params![task_id])
        .map_err(|e| e.to_string())?;
    for raw in tag_names {
        let name = raw.trim().trim_start_matches('#').to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let existing_id: Option<String> = conn
            .query_row("SELECT id FROM tags WHERE name = ?1", params![name], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        let tag_id = match existing_id {
            Some(id) => id,
            None => {
                let id = format!("tag-{}", Uuid::new_v4());
                conn.execute(
                    "INSERT INTO tags (id, name, color) VALUES (?1, ?2, ?3)",
                    params![id, name, color_for_tag(&name)],
                )
                .map_err(|e| e.to_string())?;
                id
            }
        };
        conn.execute(
            "INSERT OR IGNORE INTO task_tags (task_id, tag_id) VALUES (?1, ?2)",
            params![task_id, tag_id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Database {
    pub fn list_tasks(&self) -> Result<Vec<Task>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, notes_md, status, horizon, priority, due_date, scheduled_date,
                        time_block_start, time_block_end, effort_mins, actual_mins, recurrence_rule,
                        goal_id, social_account_id, sort_order, completed_at, created_at, updated_at
                 FROM tasks
                 ORDER BY CASE WHEN status = 'done' THEN 1 ELSE 0 END ASC,
                          priority DESC, sort_order ASC, created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| map_task_row(&conn, r))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_task(&self, id: &str) -> Result<Option<Task>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, title, notes_md, status, horizon, priority, due_date, scheduled_date,
                    time_block_start, time_block_end, effort_mins, actual_mins, recurrence_rule,
                    goal_id, social_account_id, sort_order, completed_at, created_at, updated_at
             FROM tasks WHERE id = ?1",
            params![id],
            |r| map_task_row(&conn, r),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn create_task(&self, input: CreateTaskInput) -> Result<Task, String> {
        let id = format!("task-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let norm_sched = input
            .scheduled_date
            .as_deref()
            .and_then(|s| crate::nlp::normalize_iso_date(s).or_else(|| {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            }));
        let norm_due = input
            .due_date
            .as_deref()
            .and_then(|s| crate::nlp::normalize_iso_date(s).or_else(|| {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            }));
        let scheduled_date = norm_sched.clone().or_else(|| norm_due.clone());
        let due_date = norm_due.or(norm_sched);
        let time_block_start = input
            .time_block_start
            .as_deref()
            .and_then(crate::nlp::normalize_hhmm);
        let time_block_end = input
            .time_block_end
            .as_deref()
            .and_then(crate::nlp::normalize_hhmm)
            .or_else(|| {
                time_block_start
                    .as_deref()
                    .and_then(|s| crate::nlp::add_mins_to_hhmm(s, input.effort_mins.unwrap_or(30)))
            });
        let horizon = input.horizon.unwrap_or_else(|| {
            scheduled_date
                .as_deref()
                .map(crate::nlp::horizon_for_iso_date)
                .unwrap_or_else(|| "inbox".to_string())
        });
        let status = input.status.unwrap_or_else(|| {
            if horizon == "inbox" {
                "inbox".to_string()
            } else {
                "todo".to_string()
            }
        });
        let priority = input.priority.unwrap_or(0).clamp(0, 3);
        let notes_md = input.notes_md.unwrap_or_default();

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let max_order: i64 = conn
                .query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM tasks", [], |r| r.get(0))
                .unwrap_or(0);
            conn.execute(
                "INSERT INTO tasks (id, title, notes_md, status, horizon, priority, due_date, scheduled_date,
                                    time_block_start, time_block_end, effort_mins, actual_mins, recurrence_rule,
                                    goal_id, social_account_id, sort_order, completed_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12, ?13, ?14, ?15, NULL, ?16, ?16)",
                params![
                    id,
                    input.title.trim(),
                    notes_md,
                    status,
                    horizon,
                    priority,
                    due_date,
                    scheduled_date,
                    time_block_start,
                    time_block_end,
                    input.effort_mins,
                    input.recurrence_rule,
                    input.goal_id,
                    input.social_account_id,
                    max_order,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

            if let Some(tag_names) = input.tag_names {
                sync_task_tags(&conn, &id, &tag_names)?;
            }
        }

        self.get_task(&id)?
            .ok_or_else(|| "Task not found after creation".to_string())
    }

    pub fn update_task(&self, input: UpdateTaskInput) -> Result<Task, String> {
        let existing = self
            .get_task(&input.id)?
            .ok_or_else(|| format!("Task not found: {}", input.id))?;
        let now = Utc::now().to_rfc3339();

        let title = input.title.unwrap_or(existing.title);
        let notes_md = input.notes_md.unwrap_or(existing.notes_md);
        let status = input.status.unwrap_or(existing.status.clone());
        let priority = input.priority.unwrap_or(existing.priority).clamp(0, 3);

        let sched_updated = input.scheduled_date.is_some();
        let due_updated = input.due_date.is_some();
        let mut scheduled_date = match input.scheduled_date {
            Some(Some(ref s)) => crate::nlp::normalize_iso_date(s).or_else(|| {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            }),
            Some(None) => None,
            None => existing.scheduled_date.clone(),
        };
        let mut due_date = match input.due_date {
            Some(Some(ref s)) => crate::nlp::normalize_iso_date(s).or_else(|| {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            }),
            Some(None) => None,
            None => existing.due_date.clone(),
        };
        if sched_updated && !due_updated && (existing.due_date.is_none() || existing.due_date == existing.scheduled_date) {
            due_date = scheduled_date.clone();
        } else if due_updated && !sched_updated && (existing.scheduled_date.is_none() || existing.scheduled_date == existing.due_date) {
            scheduled_date = due_date.clone();
        }

        let horizon = input.horizon.unwrap_or_else(|| {
            if sched_updated || due_updated {
                if let Some(d) = scheduled_date.as_ref().or(due_date.as_ref()) {
                    return crate::nlp::horizon_for_iso_date(d);
                }
            }
            existing.horizon
        });

        let time_block_start = match input.time_block_start {
            Some(Some(ref s)) => crate::nlp::normalize_hhmm(s),
            Some(None) => None,
            None => existing.time_block_start.as_deref().and_then(crate::nlp::normalize_hhmm).or(existing.time_block_start),
        };
        let time_block_end = match input.time_block_end {
            Some(Some(ref s)) => crate::nlp::normalize_hhmm(s),
            Some(None) => None,
            None => existing.time_block_end.as_deref().and_then(crate::nlp::normalize_hhmm).or(existing.time_block_end),
        };
        let effort_mins = input.effort_mins.unwrap_or(existing.effort_mins);
        let actual_mins = input.actual_mins.unwrap_or(existing.actual_mins);
        let recurrence_rule = input.recurrence_rule.unwrap_or(existing.recurrence_rule);
        let goal_id = input.goal_id.unwrap_or(existing.goal_id);
        let social_account_id = input.social_account_id.unwrap_or(existing.social_account_id);
        let sort_order = input.sort_order.unwrap_or(existing.sort_order);

        let newly_completed = status == "done" && existing.status != "done";
        let completed_at = if status == "done" {
            existing.completed_at.or_else(|| Some(now.clone()))
        } else {
            None
        };

        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE tasks SET
                    title = ?2, notes_md = ?3, status = ?4, horizon = ?5, priority = ?6,
                    due_date = ?7, scheduled_date = ?8, time_block_start = ?9, time_block_end = ?10,
                    effort_mins = ?11, actual_mins = ?12, recurrence_rule = ?13, goal_id = ?14,
                    social_account_id = ?15, sort_order = ?16, completed_at = ?17, updated_at = ?18
                 WHERE id = ?1",
                params![
                    input.id,
                    title,
                    notes_md,
                    status,
                    horizon,
                    priority,
                    due_date,
                    scheduled_date,
                    time_block_start,
                    time_block_end,
                    effort_mins,
                    actual_mins,
                    recurrence_rule,
                    goal_id,
                    social_account_id,
                    sort_order,
                    completed_at,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

            if let Some(tag_names) = input.tag_names {
                sync_task_tags(&conn, &input.id, &tag_names)?;
            }
        }

        // If completing a recurring task, automatically generate the next scheduled occurrence.
        if newly_completed {
            if let Some(ref rule) = recurrence_rule {
                let base_date = scheduled_date
                    .as_deref()
                    .or(due_date.as_deref())
                    .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                    .unwrap_or_else(|| Local::now().date_naive());
                if let Some(next_date) = compute_next_recurrence(base_date, rule) {
                    let next_str = next_date.format("%Y-%m-%d").to_string();
                    let today = Local::now().date_naive();
                    let next_horizon = if (next_date - today).num_days() <= 0 {
                        "today"
                    } else if (next_date - today).num_days() <= 7 {
                        "week"
                    } else {
                        "month"
                    };
                    let tag_names: Vec<String> = existing.tags.iter().map(|t| t.name.clone()).collect();
                    let _ = self.create_task(CreateTaskInput {
                        title: title.clone(),
                        notes_md: Some(notes_md.clone()),
                        status: Some("todo".to_string()),
                        horizon: Some(next_horizon.to_string()),
                        priority: Some(priority),
                        due_date: Some(next_str.clone()),
                        scheduled_date: Some(next_str),
                        time_block_start,
                        time_block_end,
                        effort_mins,
                        recurrence_rule: Some(rule.clone()),
                        goal_id,
                        social_account_id,
                        tag_names: Some(tag_names),
                    });
                }
            }
        }

        self.get_task(&input.id)?
            .ok_or_else(|| "Task disappeared after update".to_string())
    }

    pub fn delete_task(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_subtask(&self, task_id: &str, title: &str) -> Result<Subtask, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let id = format!("sub-{}", Uuid::new_v4());
        let order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM subtasks WHERE task_id = ?1",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        conn.execute(
            "INSERT INTO subtasks (id, task_id, title, is_done, sort_order) VALUES (?1, ?2, ?3, 0, ?4)",
            params![id, task_id, title.trim(), order],
        )
        .map_err(|e| e.to_string())?;
        Ok(Subtask {
            id,
            task_id: task_id.to_string(),
            title: title.trim().to_string(),
            is_done: false,
            sort_order: order,
        })
    }

    pub fn toggle_subtask(&self, id: &str, is_done: bool) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE subtasks SET is_done = ?2 WHERE id = ?1",
            params![id, if is_done { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_subtask(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM subtasks WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_tags(&self) -> Result<Vec<Tag>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, color FROM tags ORDER BY name ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Tag {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    color: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn rollover_tasks(&self, task_ids: &[String], target: &str) -> Result<usize, String> {
        let today = Local::now().date_naive();
        let (new_horizon, new_date) = match target {
            "today" => ("today", Some(today.format("%Y-%m-%d").to_string())),
            "tomorrow" => ("week", Some((today + Duration::days(1)).format("%Y-%m-%d").to_string())),
            "week" => ("week", Some((today + Duration::days(2)).format("%Y-%m-%d").to_string())),
            _ => ("backlog", None),
        };
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut count = 0usize;
        for id in task_ids {
            let changed = conn
                .execute(
                    "UPDATE tasks SET horizon = ?2, scheduled_date = ?3, status = CASE WHEN status = 'inbox' THEN 'todo' ELSE status END, updated_at = ?4 WHERE id = ?1 AND status != 'done'",
                    params![id, new_horizon, new_date, now],
                )
                .map_err(|e| e.to_string())?;
            count += changed;
        }
        Ok(count)
    }

    pub fn search_tasks_fts(&self, query: &str, limit: usize) -> Result<Vec<Task>, String> {
        let sanitized = sanitize_fts_query(query);
        if sanitized.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.title, t.notes_md, t.status, t.horizon, t.priority, t.due_date, t.scheduled_date,
                        t.time_block_start, t.time_block_end, t.effort_mins, t.actual_mins, t.recurrence_rule,
                        t.goal_id, t.social_account_id, t.sort_order, t.completed_at, t.created_at, t.updated_at
                 FROM tasks t
                 INNER JOIN tasks_fts f ON f.task_id = t.id
                 WHERE tasks_fts MATCH ?1
                 ORDER BY rank
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![sanitized, limit as i64], |r| map_task_row(&conn, r))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn log_focus_session(
        &self,
        task_id: Option<String>,
        duration_mins: i64,
        mode: &str,
        completed: bool,
    ) -> Result<FocusSession, String> {
        let id = format!("focus-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO focus_sessions (id, task_id, started_at, ended_at, duration_mins, mode, completed)
             VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6)",
            params![id, task_id, now, duration_mins, mode, if completed { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;

        if let Some(ref tid) = task_id {
            if duration_mins > 0 {
                conn.execute(
                    "UPDATE tasks SET actual_mins = actual_mins + ?2, updated_at = ?3 WHERE id = ?1",
                    params![tid, duration_mins, now],
                )
                .ok();
            }
        }

        Ok(FocusSession {
            id,
            task_id,
            started_at: now.clone(),
            ended_at: Some(now),
            duration_mins,
            mode: mode.to_string(),
            completed,
        })
    }

    // ---- Goals (OKRs) ----
    pub fn list_goals(&self) -> Result<Vec<Goal>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT g.id, g.title, g.description, g.horizon, g.period_label, g.color,
                        g.target_value, g.current_value, g.unit, g.status, g.created_at, g.updated_at,
                        (SELECT COUNT(*) FROM tasks t WHERE t.goal_id = g.id) AS linked_count,
                        (SELECT COUNT(*) FROM tasks t WHERE t.goal_id = g.id AND t.status = 'done') AS done_count
                 FROM goals g
                 ORDER BY CASE WHEN g.status = 'active' THEN 0 ELSE 1 END, g.created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let target: f64 = r.get(6)?;
                let current: f64 = r.get(7)?;
                let linked: i64 = r.get(12)?;
                let done: i64 = r.get(13)?;
                let manual_pct = if target > 0.0 {
                    (current / target * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                let task_pct = if linked > 0 {
                    (done as f64 / linked as f64 * 100.0).clamp(0.0, 100.0)
                } else {
                    manual_pct
                };
                let progress_pct = if linked > 0 && current == 0.0 {
                    task_pct
                } else if linked > 0 {
                    ((manual_pct + task_pct) / 2.0).clamp(0.0, 100.0)
                } else {
                    manual_pct
                };
                Ok(Goal {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                    horizon: r.get(3)?,
                    period_label: r.get(4)?,
                    color: r.get(5)?,
                    target_value: target,
                    current_value: current,
                    unit: r.get(8)?,
                    status: r.get(9)?,
                    linked_task_count: linked,
                    completed_task_count: done,
                    progress_pct: (progress_pct * 10.0).round() / 10.0,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_goal(&self, input: CreateGoalInput) -> Result<Goal, String> {
        let id = format!("goal-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO goals (id, title, description, horizon, period_label, color, target_value, current_value, unit, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'active', ?10, ?10)",
                params![
                    id,
                    input.title.trim(),
                    input.description.unwrap_or_default(),
                    input.horizon,
                    input.period_label,
                    input.color.unwrap_or_else(|| "#6366F1".to_string()),
                    input.target_value.unwrap_or(100.0),
                    input.current_value.unwrap_or(0.0),
                    input.unit.unwrap_or_else(|| "%".to_string()),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_goals()?
            .into_iter()
            .find(|g| g.id == id)
            .ok_or_else(|| "Goal missing after creation".to_string())
    }

    pub fn update_goal(&self, input: UpdateGoalInput) -> Result<Goal, String> {
        let existing = self
            .list_goals()?
            .into_iter()
            .find(|g| g.id == input.id)
            .ok_or_else(|| format!("Goal not found: {}", input.id))?;
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE goals SET title = ?2, description = ?3, horizon = ?4, period_label = ?5,
                                  color = ?6, target_value = ?7, current_value = ?8, unit = ?9,
                                  status = ?10, updated_at = ?11
                 WHERE id = ?1",
                params![
                    input.id,
                    input.title.unwrap_or(existing.title),
                    input.description.unwrap_or(existing.description),
                    input.horizon.unwrap_or(existing.horizon),
                    input.period_label.unwrap_or(existing.period_label),
                    input.color.unwrap_or(existing.color),
                    input.target_value.unwrap_or(existing.target_value),
                    input.current_value.unwrap_or(existing.current_value),
                    input.unit.unwrap_or(existing.unit),
                    input.status.unwrap_or(existing.status),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_goals()?
            .into_iter()
            .find(|g| g.id == input.id)
            .ok_or_else(|| "Goal missing after update".to_string())
    }

    pub fn delete_goal(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM goals WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn sanitize_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .filter_map(|tok| {
            let cleaned: String = tok
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{cleaned}\"*"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn compute_next_recurrence(base: NaiveDate, rule: &str) -> Option<NaiveDate> {
    match rule.to_ascii_lowercase().as_str() {
        "daily" => Some(base + Duration::days(1)),
        "weekdays" => {
            let mut next = base + Duration::days(1);
            while matches!(next.weekday(), Weekday::Sat | Weekday::Sun) {
                next += Duration::days(1);
            }
            Some(next)
        }
        "weekly" => Some(base + Duration::days(7)),
        "monthly" => Some(base + Duration::days(30)),
        _ => None,
    }
}
