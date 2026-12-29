use crate::db::Database;
use crate::models::{CreateHabitInput, Habit};
use chrono::{Duration, Local, NaiveDate, Utc};
use rusqlite::params;
use std::collections::HashSet;
use uuid::Uuid;

impl Database {
    pub fn list_habits(&self) -> Result<Vec<Habit>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let today = Local::now().date_naive();
        let today_str = today.format("%Y-%m-%d").to_string();
        let cutoff = (today - Duration::days(112)).format("%Y-%m-%d").to_string();

        let mut stmt = conn
            .prepare("SELECT id, title, icon, color, frequency, target_per_week, created_at FROM habits ORDER BY created_at ASC")
            .map_err(|e| e.to_string())?;

        let raw_habits: Vec<(String, String, String, String, String, i64, String)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut out = Vec::with_capacity(raw_habits.len());
        for (id, title, icon, color, frequency, target_per_week, created_at) in raw_habits {
            let mut log_stmt = conn
                .prepare("SELECT log_date FROM habit_logs WHERE habit_id = ?1 ORDER BY log_date ASC")
                .map_err(|e| e.to_string())?;
            let all_dates: Vec<String> = log_stmt
                .query_map(params![id], |r| r.get(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            let date_set: HashSet<String> = all_dates.iter().cloned().collect();
            let completed_today = date_set.contains(&today_str);

            // Compute current streak (counting from today or yesterday if today not yet done)
            let mut cur_streak = 0i64;
            let mut cursor = if completed_today {
                today
            } else {
                today - Duration::days(1)
            };
            while date_set.contains(&cursor.format("%Y-%m-%d").to_string()) {
                cur_streak += 1;
                cursor -= Duration::days(1);
            }

            // Compute best streak across all logged dates
            let mut best_streak = 0i64;
            let mut run = 0i64;
            let mut prev: Option<NaiveDate> = None;
            for ds in &all_dates {
                if let Ok(d) = NaiveDate::parse_from_str(ds, "%Y-%m-%d") {
                    if let Some(p) = prev {
                        if (d - p).num_days() == 1 {
                            run += 1;
                        } else {
                            run = 1;
                        }
                    } else {
                        run = 1;
                    }
                    if run > best_streak {
                        best_streak = run;
                    }
                    prev = Some(d);
                }
            }

            let recent_dates = all_dates
                .into_iter()
                .filter(|d| d >= &cutoff)
                .collect::<Vec<_>>();

            out.push(Habit {
                id,
                title,
                icon,
                color,
                frequency,
                target_per_week,
                current_streak: cur_streak,
                best_streak,
                completed_today,
                recent_dates,
                created_at,
            });
        }
        Ok(out)
    }

    pub fn create_habit(&self, input: CreateHabitInput) -> Result<Habit, String> {
        let id = format!("habit-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO habits (id, title, icon, color, frequency, target_per_week, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    input.title.trim(),
                    input.icon.unwrap_or_else(|| "flame".to_string()),
                    input.color.unwrap_or_else(|| "#10B981".to_string()),
                    input.frequency.unwrap_or_else(|| "daily".to_string()),
                    input.target_per_week.unwrap_or(7),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_habits()?
            .into_iter()
            .find(|h| h.id == id)
            .ok_or_else(|| "Habit missing after creation".to_string())
    }

    pub fn toggle_habit_date(&self, habit_id: &str, date: Option<String>) -> Result<Habit, String> {
        let log_date = date.unwrap_or_else(|| Local::now().date_naive().format("%Y-%m-%d").to_string());
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM habit_logs WHERE habit_id = ?1 AND log_date = ?2",
                    params![habit_id, log_date],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists > 0 {
                conn.execute(
                    "DELETE FROM habit_logs WHERE habit_id = ?1 AND log_date = ?2",
                    params![habit_id, log_date],
                )
                .map_err(|e| e.to_string())?;
            } else {
                conn.execute(
                    "INSERT INTO habit_logs (habit_id, log_date, count) VALUES (?1, ?2, 1)",
                    params![habit_id, log_date],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        self.list_habits()?
            .into_iter()
            .find(|h| h.id == habit_id)
            .ok_or_else(|| format!("Habit not found: {habit_id}"))
    }

    pub fn delete_habit(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM habits WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
