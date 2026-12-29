use crate::db::Database;
use crate::models::{
    AnalyticsSummary, DailyVelocityPoint, HeatmapPoint, HorizonStat, TagBreakdownPoint,
};
use chrono::{Duration, Local};
use rusqlite::params;
use std::collections::HashMap;

impl Database {
    pub fn get_analytics(&self) -> Result<AnalyticsSummary, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let today = Local::now().date_naive();
        let today_str = today.format("%Y-%m-%d").to_string();
        let week_ago_str = (today - Duration::days(6)).format("%Y-%m-%d").to_string();
        let month_ago_str = (today - Duration::days(29)).format("%Y-%m-%d").to_string();

        let completed_today: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE status = 'done' AND substr(completed_at, 1, 10) = ?1",
                params![today_str],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let completed_this_week: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE status = 'done' AND substr(completed_at, 1, 10) >= ?1",
                params![week_ago_str],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let completed_this_month: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE status = 'done' AND substr(completed_at, 1, 10) >= ?1",
                params![month_ago_str],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let overdue_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE status != 'done' AND status != 'archived' AND due_date IS NOT NULL AND due_date < ?1",
                params![today_str],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let focus_mins_today: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(duration_mins), 0) FROM focus_sessions WHERE substr(started_at, 1, 10) = ?1",
                params![today_str],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let focus_mins_week: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(duration_mins), 0) FROM focus_sessions WHERE substr(started_at, 1, 10) >= ?1",
                params![week_ago_str],
                |r| r.get(0),
            )
            .unwrap_or(0);

        // Completion by horizon
        let horizons = ["inbox", "today", "week", "month", "backlog"];
        let mut completion_by_horizon = Vec::with_capacity(horizons.len());
        for h in horizons {
            let total: i64 = conn
                .query_row("SELECT COUNT(*) FROM tasks WHERE horizon = ?1", params![h], |r| r.get(0))
                .unwrap_or(0);
            let completed: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM tasks WHERE horizon = ?1 AND status = 'done'",
                    params![h],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            completion_by_horizon.push(HorizonStat {
                horizon: h.to_string(),
                total,
                completed,
            });
        }

        // 14-day daily velocity
        let mut daily_velocity = Vec::with_capacity(14);
        for offset in (0..14).rev() {
            let d = (today - Duration::days(offset)).format("%Y-%m-%d").to_string();
            let completed: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM tasks WHERE status = 'done' AND substr(completed_at, 1, 10) = ?1",
                    params![d],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let focus_mins: i64 = conn
                .query_row(
                    "SELECT COALESCE(SUM(duration_mins), 0) FROM focus_sessions WHERE substr(started_at, 1, 10) = ?1",
                    params![d],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            daily_velocity.push(DailyVelocityPoint {
                date: d,
                completed,
                focus_mins,
            });
        }

        // Tag breakdown
        let mut tag_stmt = conn
            .prepare(
                "SELECT t.name, t.color, COUNT(tt.task_id) AS cnt
                 FROM tags t
                 LEFT JOIN task_tags tt ON tt.tag_id = t.id
                 GROUP BY t.id
                 ORDER BY cnt DESC, t.name ASC
                 LIMIT 8",
            )
            .map_err(|e| e.to_string())?;
        let tag_breakdown = tag_stmt
            .query_map([], |r| {
                Ok(TagBreakdownPoint {
                    tag: r.get(0)?,
                    color: r.get(1)?,
                    count: r.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        // 16-week (112 days) habit heatmap
        let cutoff = (today - Duration::days(111)).format("%Y-%m-%d").to_string();
        let mut hm_stmt = conn
            .prepare(
                "SELECT log_date, COUNT(*) FROM habit_logs WHERE log_date >= ?1 GROUP BY log_date",
            )
            .map_err(|e| e.to_string())?;
        let mut counts_map: HashMap<String, i64> = HashMap::new();
        let hm_rows = hm_stmt
            .query_map(params![cutoff], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in hm_rows.flatten() {
            counts_map.insert(row.0, row.1);
        }
        let mut habit_heatmap = Vec::with_capacity(112);
        for offset in (0..112).rev() {
            let d = (today - Duration::days(offset)).format("%Y-%m-%d").to_string();
            let count = *counts_map.get(&d).unwrap_or(&0);
            habit_heatmap.push(HeatmapPoint { date: d, count });
        }

        Ok(AnalyticsSummary {
            completed_today,
            completed_this_week,
            completed_this_month,
            overdue_count,
            focus_mins_today,
            focus_mins_week,
            completion_by_horizon,
            daily_velocity,
            tag_breakdown,
            habit_heatmap,
        })
    }
}
