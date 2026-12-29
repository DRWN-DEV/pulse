use crate::models::ParsedQuickCapture;
use chrono::{Datelike, Duration, Local, NaiveDate, Weekday};

/// Parse natural language quick-capture strings into structured task attributes.
/// Example: "Upload TikTok reel tomorrow 5pm #content !high 30m every week"
pub fn parse_quick_capture(input: &str) -> ParsedQuickCapture {
    let today = Local::now().date_naive();
    parse_quick_capture_with_date(input, today)
}

pub fn parse_quick_capture_with_date(input: &str, today: NaiveDate) -> ParsedQuickCapture {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    let mut kept: Vec<String> = Vec::with_capacity(tokens.len());
    let mut tags: Vec<String> = Vec::new();
    let mut priority: i64 = 0;
    let mut date: Option<NaiveDate> = None;
    let mut time_start: Option<String> = None;
    let mut time_end: Option<String> = None;
    let mut effort_mins: Option<i64> = None;
    let mut recurrence: Option<String> = None;
    let mut explicit_horizon: Option<String> = None;

    let mut i = 0;
    while i < tokens.len() {
        let raw = tokens[i];
        let lower = raw.to_ascii_lowercase();

        // Multi-word recurrence: "every day", "every week", "every month", "every weekday"
        if lower == "every" && i + 1 < tokens.len() {
            let next = tokens[i + 1].to_ascii_lowercase();
            let matched = match next.as_str() {
                "day" | "morning" | "evening" => Some("daily"),
                "weekday" | "weekdays" | "workday" => Some("weekdays"),
                "week" => Some("weekly"),
                "month" => Some("monthly"),
                _ => None,
            };
            if let Some(rule) = matched {
                recurrence = Some(rule.to_string());
                i += 2;
                continue;
            }
        }

        // Multi-word relative dates: "this wednesday", "next week", "next month", "next monday", "in 3 days"
        if lower == "this" && i + 1 < tokens.len() {
            let next_lower = tokens[i + 1].to_ascii_lowercase();
            let next_clean = trim_edge_punct(&next_lower);
            if let Some(wd) = parse_weekday(next_clean) {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(next_weekday(today, wd, false));
                i += 2;
                continue;
            }
        }

        if lower == "next" && i + 1 < tokens.len() {
            let next = trim_edge_punct(&tokens[i + 1].to_ascii_lowercase()).to_string();
            if next == "week" {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(today + Duration::days(7));
                explicit_horizon = Some("week".to_string());
                i += 2;
                continue;
            } else if next == "month" {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(today + Duration::days(30));
                explicit_horizon = Some("month".to_string());
                i += 2;
                continue;
            } else if let Some(wd) = parse_weekday(&next) {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(next_weekday(today, wd, true));
                i += 2;
                continue;
            }
        }

        if lower == "in" && i + 2 < tokens.len() {
            if let Ok(n) = tokens[i + 1].parse::<i64>() {
                let unit = tokens[i + 2].to_ascii_lowercase();
                if unit == "day" || unit == "days" || unit == "d" {
                    date = Some(today + Duration::days(n));
                    i += 3;
                    continue;
                } else if unit == "week" || unit == "weeks" || unit == "w" {
                    date = Some(today + Duration::days(n * 7));
                    i += 3;
                    continue;
                }
            }
        }

        // Single-word recurrence
        if matches!(
            lower.as_str(),
            "daily" | "weekdays" | "weekly" | "monthly"
        ) {
            recurrence = Some(lower);
            i += 1;
            continue;
        }

        // Explicit horizon @today / @week / @month / @backlog / @inbox
        if let Some(h) = lower.strip_prefix('@') {
            if matches!(h, "inbox" | "today" | "week" | "month" | "backlog") {
                explicit_horizon = Some(h.to_string());
                if h == "today" && date.is_none() {
                    date = Some(today);
                }
                i += 1;
                continue;
            }
        }

        // Tags (#content)
        if let Some(tag) = raw.strip_prefix('#') {
            let cleaned: String = tag
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !cleaned.is_empty() {
                let tag_lower = cleaned.to_ascii_lowercase();
                if !tags.contains(&tag_lower) {
                    tags.push(tag_lower);
                }
                i += 1;
                continue;
            }
        }

        // Priority markers
        match lower.as_str() {
            "!high" | "!urgent" | "!p1" | "!!!" => {
                priority = 3;
                i += 1;
                continue;
            }
            "!med" | "!medium" | "!p2" | "!!" => {
                priority = 2;
                i += 1;
                continue;
            }
            "!low" | "!p3" | "!" => {
                priority = 1;
                i += 1;
                continue;
            }
            _ => {}
        }

        // Relative date keywords
        let clean_lower = trim_edge_punct(&lower);
        match clean_lower {
            "today" | "tod" => {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(today);
                i += 1;
                continue;
            }
            "tomorrow" | "tmr" | "tom" => {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(today + Duration::days(1));
                i += 1;
                continue;
            }
            _ => {}
        }

        // Weekday keyword (mon..sun)
        if let Some(wd) = parse_weekday(clean_lower) {
            strip_trailing_prep(&mut kept, &["on", "for"]);
            date = Some(next_weekday(today, wd, false));
            i += 1;
            continue;
        }

        // Natural month + day: "january 8", "jan 8th", "jan 8 2027", "dec 31"
        if let Some(month_num) = parse_month(clean_lower) {
            if i + 1 < tokens.len() {
                if let Some(day_num) = parse_day_of_month(tokens[i + 1]) {
                    let mut consumed = 2;
                    let explicit_year = if i + 2 < tokens.len() {
                        tokens[i + 2]
                            .trim_matches(|c: char| !c.is_ascii_digit())
                            .parse::<i32>()
                            .ok()
                            .filter(|y| (2024..=2100).contains(y))
                    } else {
                        None
                    };
                    let target_year = if let Some(y) = explicit_year {
                        consumed = 3;
                        y
                    } else {
                        let cand = NaiveDate::from_ymd_opt(today.year(), month_num, day_num);
                        if cand.map(|d| d < today).unwrap_or(false) {
                            today.year() + 1
                        } else {
                            today.year()
                        }
                    };
                    if let Some(parsed) = NaiveDate::from_ymd_opt(target_year, month_num, day_num) {
                        strip_trailing_prep(&mut kept, &["on", "for"]);
                        date = Some(parsed);
                        i += consumed;
                        continue;
                    }
                }
            }
        }

        // ISO Date YYYY-MM-DD
        let clean_raw = trim_edge_punct(raw);
        if clean_raw.len() == 10 {
            if let Ok(parsed) = NaiveDate::parse_from_str(clean_raw, "%Y-%m-%d") {
                strip_trailing_prep(&mut kept, &["on", "for"]);
                date = Some(parsed);
                i += 1;
                continue;
            }
        }

        // Time range like 9am-10:30am or 14:00-15:30
        if let Some((s, e)) = parse_time_range(clean_lower) {
            strip_trailing_prep(&mut kept, &["at", "from"]);
            time_start = Some(s);
            time_end = Some(e);
            i += 1;
            continue;
        }

        // Space-separated time with AM/PM like "3:00 pm", "3 pm", "11:30 am"
        if i + 1 < tokens.len() {
            let next_lower = tokens[i + 1].to_ascii_lowercase();
            let next_clean = trim_edge_punct(&next_lower);
            if next_clean == "am" || next_clean == "pm" {
                let combined = format!("{clean_lower}{next_clean}");
                if let Some(t) = parse_single_time(&combined) {
                    strip_trailing_prep(&mut kept, &["at"]);
                    time_start = Some(t);
                    i += 2;
                    continue;
                }
            }
        }

        // Single time like 5pm, 5:30pm, 17:00
        if let Some(t) = parse_single_time(clean_lower) {
            strip_trailing_prep(&mut kept, &["at"]);
            time_start = Some(t);
            i += 1;
            continue;
        }

        // Effort estimate like 15m, 45min, 1h, 1.5h, 2hrs
        if let Some(mins) = parse_effort(&lower) {
            effort_mins = Some(mins);
            i += 1;
            continue;
        }

        kept.push(raw.to_string());
        i += 1;
    }

    // If a time_start was provided without a date, assume today.
    if time_start.is_some() && date.is_none() {
        date = Some(today);
    }

    // Compute default time_block_end if time_start is set without time_end.
    if let (Some(start), None) = (&time_start, &time_end) {
        let dur = effort_mins.unwrap_or(30);
        time_end = add_mins_to_hhmm(start, dur);
    }

    let horizon = if let Some(h) = explicit_horizon {
        h
    } else if let Some(d) = date {
        let diff = (d - today).num_days();
        if diff <= 0 {
            "today".to_string()
        } else if diff <= 7 {
            "week".to_string()
        } else if diff <= 31 {
            "month".to_string()
        } else {
            "backlog".to_string()
        }
    } else {
        "inbox".to_string()
    };

    let date_str = date.map(|d| d.format("%Y-%m-%d").to_string());
    let title = if kept.is_empty() {
        input.trim().to_string()
    } else {
        kept.join(" ")
    };

    ParsedQuickCapture {
        title,
        priority,
        due_date: date_str.clone(),
        scheduled_date: date_str,
        time_block_start: time_start,
        time_block_end: time_end,
        effort_mins,
        recurrence_rule: recurrence,
        horizon,
        tags,
    }
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    match s {
        "mon" | "monday" => Some(Weekday::Mon),
        "tue" | "tues" | "tuesday" => Some(Weekday::Tue),
        "wed" | "weds" | "wednesday" => Some(Weekday::Wed),
        "thu" | "thur" | "thurs" | "thursday" => Some(Weekday::Thu),
        "fri" | "friday" => Some(Weekday::Fri),
        "sat" | "saturday" => Some(Weekday::Sat),
        "sun" | "sunday" => Some(Weekday::Sun),
        _ => None,
    }
}

fn parse_month(s: &str) -> Option<u32> {
    match s.trim_matches(|c: char| !c.is_ascii_alphabetic()) {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

fn parse_day_of_month(s: &str) -> Option<u32> {
    let clean = s
        .to_ascii_lowercase()
        .trim_end_matches(',')
        .trim_end_matches("st")
        .trim_end_matches("nd")
        .trim_end_matches("rd")
        .trim_end_matches("th")
        .to_string();
    let d: u32 = clean.parse().ok()?;
    if (1..=31).contains(&d) {
        Some(d)
    } else {
        None
    }
}

fn next_weekday(from: NaiveDate, target: Weekday, force_next_week: bool) -> NaiveDate {
    let current = from.weekday().num_days_from_monday() as i64;
    let desired = target.num_days_from_monday() as i64;
    let mut delta = desired - current;
    if delta <= 0 {
        delta += 7;
    }
    if force_next_week && delta < 7 {
        delta += 7;
    }
    from + Duration::days(delta)
}

fn parse_time_range(s: &str) -> Option<(String, String)> {
    let (a, b) = s.split_once('-')?;
    let sa = parse_single_time(a)?;
    let sb = parse_single_time(b)?;
    Some((sa, sb))
}

fn parse_single_time(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_suffix("am") {
        let (h, m) = parse_hm(rest)?;
        if !(1..=12).contains(&h) || m > 59 {
            return None;
        }
        let h24 = if h == 12 { 0 } else { h };
        return Some(format!("{:02}:{:02}", h24, m));
    }
    if let Some(rest) = s.strip_suffix("pm") {
        let (h, m) = parse_hm(rest)?;
        if !(1..=12).contains(&h) || m > 59 {
            return None;
        }
        let h24 = if h == 12 { 12 } else { h + 12 };
        return Some(format!("{:02}:{:02}", h24, m));
    }
    if s.contains(':') {
        let (h, m) = parse_hm(s)?;
        if h <= 23 && m <= 59 {
            return Some(format!("{:02}:{:02}", h, m));
        }
    }
    None
}

fn parse_hm(s: &str) -> Option<(u32, u32)> {
    if let Some((hs, ms)) = s.split_once(':') {
        Some((hs.parse().ok()?, ms.parse().ok()?))
    } else {
        Some((s.parse().ok()?, 0))
    }
}

fn parse_effort(s: &str) -> Option<i64> {
    for suffix in ["mins", "min", "m"] {
        if let Some(num) = s.strip_suffix(suffix) {
            if let Ok(v) = num.parse::<i64>() {
                if (1..=600).contains(&v) {
                    return Some(v);
                }
            }
        }
    }
    for suffix in ["hours", "hour", "hrs", "hr", "h"] {
        if let Some(num) = s.strip_suffix(suffix) {
            if let Ok(v) = num.parse::<f64>() {
                if v > 0.0 && v <= 16.0 {
                    return Some((v * 60.0).round() as i64);
                }
            }
        }
    }
    None
}

pub fn add_mins_to_hhmm(hhmm: &str, mins: i64) -> Option<String> {
    let norm = normalize_hhmm(hhmm)?;
    let (hs, ms) = norm.split_once(':')?;
    let total = hs.parse::<i64>().ok()? * 60 + ms.parse::<i64>().ok()? + mins;
    let clamped = total.clamp(0, 23 * 60 + 59);
    Some(format!("{:02}:{:02}", clamped / 60, clamped % 60))
}

/// Normalize any time string ("15:00", "15:00:00.000Z", "3:00 pm", "3pm", "2026-12-30T15:00:00Z")
/// into strict 24-hour "HH:MM" so Calendar, Week, Today, TaskDetailDrawer, and OS reminder checks
/// are 100% consistent across every code path.
pub fn normalize_hhmm(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Extract time component if a full ISO datetime like "2026-12-30T15:00:00.000Z" was passed
    let time_part = if let Some((_, after_t)) = trimmed.split_once('T') {
        after_t
    } else if trimmed.len() >= 16
        && trimmed.as_bytes().get(4) == Some(&b'-')
        && trimmed.as_bytes().get(7) == Some(&b'-')
        && trimmed.as_bytes().get(10) == Some(&b' ')
    {
        trimmed.get(11..).unwrap_or(trimmed)
    } else {
        trimmed
    };

    let lower = time_part.trim().to_ascii_lowercase();
    // Handle AM/PM with or without spaces (e.g. "3:00 pm", "3 pm", "3:30pm")
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.ends_with("am") || compact.ends_with("pm") {
        if let Some(parsed) = parse_single_time(trim_edge_punct(&compact)) {
            return Some(parsed);
        }
    }

    // Handle "HH:MM", "H:MM", "HH:MM:SS", "HH:MM:SS.000Z", "HH:MM+08:00"
    let stripped = lower
        .trim_end_matches('z')
        .split(['+', '-'])
        .next()
        .unwrap_or(&lower);
    let mut parts = stripped.split(':');
    let h_str = parts.next()?.trim();
    let m_str = parts.next()?.trim();
    let m_digits: String = m_str.chars().take_while(|c| c.is_ascii_digit()).collect();
    let h: u32 = h_str.parse().ok()?;
    let m: u32 = m_digits.parse().ok()?;
    if h <= 23 && m <= 59 {
        return Some(format!("{:02}:{:02}", h, m));
    }
    None
}

/// Normalize any date string ("2026-12-30", "2026-12:29", "2026/1/8", "2026-12-30T15:00:00Z",
/// "wednesday", "tomorrow", "january 8") into canonical "YYYY-MM-DD".
pub fn normalize_iso_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let head = trimmed.get(..10).unwrap_or(trimmed);
    if let Ok(d) = NaiveDate::parse_from_str(head, "%Y-%m-%d") {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    // Recover malformed separators or unpadded digits like "2026-12:29", "2026/12/29", "2026-1-8"
    let date_prefix = trimmed.split(['T', ' ']).next().unwrap_or(trimmed);
    let parts: Vec<&str> = date_prefix
        .split(['-', ':', '/', '.'])
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() == 3 && parts[0].len() == 4 {
        if let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u32>(),
        ) {
            if let Some(valid) = NaiveDate::from_ymd_opt(y, m, d) {
                return Some(valid.format("%Y-%m-%d").to_string());
            }
        }
    }
    parse_quick_capture(trimmed).scheduled_date
}

/// Canonical horizon mapping for an ISO calendar date relative to today.
pub fn horizon_for_iso_date(iso: &str) -> String {
    let today = Local::now().date_naive();
    if let Ok(d) = NaiveDate::parse_from_str(iso, "%Y-%m-%d") {
        let diff = (d - today).num_days();
        if diff <= 0 {
            return "today".to_string();
        } else if diff <= 7 {
            return "week".to_string();
        }
    }
    "month".to_string()
}

fn trim_edge_punct(s: &str) -> &str {
    s.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | '!' | '?' | '(' | ')'))
}

fn strip_trailing_prep(kept: &mut Vec<String>, preps: &[&str]) {
    if kept.len() >= 2 {
        if let Some(last) = kept.last() {
            let l = last.to_ascii_lowercase();
            if preps.contains(&l.as_str()) {
                kept.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rich_social_task() {
        let base = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let res = parse_quick_capture_with_date(
            "Upload TikTok reel tomorrow 5pm #content #creator !high 45m every week",
            base,
        );
        assert_eq!(res.title, "Upload TikTok reel");
        assert_eq!(res.priority, 3);
        assert_eq!(res.due_date.as_deref(), Some("2026-12-28"));
        assert_eq!(res.time_block_start.as_deref(), Some("17:00"));
        assert_eq!(res.time_block_end.as_deref(), Some("17:45"));
        assert_eq!(res.effort_mins, Some(45));
        assert_eq!(res.recurrence_rule.as_deref(), Some("weekly"));
        assert_eq!(res.tags, vec!["content", "creator"]);
        assert_eq!(res.horizon, "week");
    }

    #[test]
    fn parses_time_range_today() {
        let base = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let res = parse_quick_capture_with_date("Deep work sprint today 9am-11:30am !p2", base);
        assert_eq!(res.title, "Deep work sprint");
        assert_eq!(res.priority, 2);
        assert_eq!(res.horizon, "today");
        assert_eq!(res.time_block_start.as_deref(), Some("09:00"));
        assert_eq!(res.time_block_end.as_deref(), Some("11:30"));
    }

    #[test]
    fn parses_month_day_next_year() {
        let base = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let res = parse_quick_capture_with_date(
            "Launch review january 8 9am-10:30am #launch !high",
            base,
        );
        assert_eq!(res.title, "Launch review");
        assert_eq!(res.scheduled_date.as_deref(), Some("2027-01-08"));
        assert_eq!(res.time_block_start.as_deref(), Some("09:00"));
        assert_eq!(res.time_block_end.as_deref(), Some("10:30"));
        assert_eq!(res.horizon, "month");
    }

    #[test]
    fn parses_spaced_ampm_and_weekday_reminder() {
        let base = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(); // Monday
        let res = parse_quick_capture_with_date(
            "Wash my new car on wednesday at 3:00 pm",
            base,
        );
        assert_eq!(res.title, "Wash my new car");
        assert_eq!(res.scheduled_date.as_deref(), Some("2026-12-30"));
        assert_eq!(res.due_date.as_deref(), Some("2026-12-30"));
        assert_eq!(res.time_block_start.as_deref(), Some("15:00"));
        assert_eq!(res.time_block_end.as_deref(), Some("15:30"));
        assert_eq!(res.horizon, "week");
    }

    #[test]
    fn normalizes_iso_and_12h_times() {
        assert_eq!(normalize_hhmm("15:00:00.000Z").as_deref(), Some("15:00"));
        assert_eq!(normalize_hhmm("2026-12-30T15:00:00Z").as_deref(), Some("15:00"));
        assert_eq!(normalize_hhmm("3:00 pm").as_deref(), Some("15:00"));
        assert_eq!(normalize_hhmm("3pm").as_deref(), Some("15:00"));
        assert_eq!(normalize_hhmm("12:15 am").as_deref(), Some("00:15"));
        assert_eq!(normalize_hhmm("09:05:30+08:00").as_deref(), Some("09:05"));
    }

    #[test]
    fn normalizes_malformed_date_separators() {
        assert_eq!(normalize_iso_date("2026-12:29").as_deref(), Some("2026-12-29"));
        assert_eq!(normalize_iso_date("2026/1/8").as_deref(), Some("2026-01-08"));
        assert_eq!(normalize_iso_date("2026.12.30T15:00:00Z").as_deref(), Some("2026-12-30"));
    }

    #[test]
    fn normalize_iso_date_and_time_handle_multibyte_unicode_safely() {
        // Multi-byte UTF-8 strings where byte index 10 or 11 lands mid-codepoint must never panic
        assert_eq!(normalize_iso_date("明天下午三点开会提醒"), None);
        assert_eq!(normalize_iso_date("mañana por la tarde"), None);
        assert_eq!(normalize_hhmm("明天下午三点半测试时间"), None);
    }
}
