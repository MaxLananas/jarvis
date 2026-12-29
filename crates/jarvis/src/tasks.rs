//! Tasks, projects and time. Dates are stored as UTC milliseconds and interpreted in
//! America/Guadeloupe, the owner's timezone, for "today", due dates and reviews.

use crate::store::{log_activity, new_id, now};
use chrono::{
    Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc, Weekday,
};
use chrono_tz::America::Guadeloupe;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub fn local_now() -> chrono::DateTime<chrono_tz::Tz> {
    Utc::now().with_timezone(&Guadeloupe)
}

pub fn local_today() -> NaiveDate {
    local_now().date_naive()
}

fn local_to_ms(date: NaiveDate, time: NaiveTime) -> i64 {
    match Guadeloupe.from_local_datetime(&NaiveDateTime::new(date, time)) {
        LocalResult::Single(dt) => dt.timestamp_millis(),
        LocalResult::Ambiguous(dt, _) => dt.timestamp_millis(),
        LocalResult::None => Utc
            .from_utc_datetime(&NaiveDateTime::new(date, time))
            .timestamp_millis(),
    }
}

/// Start and end of a local day, as UTC milliseconds.
pub fn day_bounds(date: NaiveDate) -> (i64, i64) {
    let start = local_to_ms(date, NaiveTime::from_hms_opt(0, 0, 0).unwrap());
    let next = date.succ_opt().unwrap_or(date);
    let end = local_to_ms(next, NaiveTime::from_hms_opt(0, 0, 0).unwrap());
    (start, end)
}

pub fn end_of_day(date: NaiveDate) -> i64 {
    day_bounds(date).1 - 1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub project_id: Option<String>,
    pub parent_id: Option<String>,
    pub title: String,
    pub notes: String,
    pub status: String,
    pub priority: i64,
    pub due_at: Option<i64>,
    pub estimate_minutes: Option<i64>,
    pub spent_minutes: i64,
    pub tags: Vec<String>,
    pub recurrence: Option<String>,
    pub eisenhower: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub completed_at: Option<i64>,
    pub sort: i64,
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    let tags_raw: String = row.get(9)?;
    let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
    Ok(Task {
        id: row.get(0)?,
        project_id: row.get(1)?,
        parent_id: row.get(2)?,
        title: row.get(3)?,
        notes: row.get(4)?,
        status: row.get(5)?,
        priority: row.get(6)?,
        due_at: row.get(7)?,
        estimate_minutes: row.get(8)?,
        tags,
        spent_minutes: row.get(10)?,
        recurrence: row.get(11)?,
        eisenhower: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        completed_at: row.get(15)?,
        sort: row.get(16)?,
    })
}

pub fn row_to_task_public(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    row_to_task(row)
}

const TASK_COLUMNS: &str = "id, project_id, parent_id, title, notes, status, priority, due_at, estimate_minutes, tags, spent_minutes, recurrence, eisenhower, created_at, updated_at, completed_at, sort";

pub fn get_task(conn: &Connection, id: &str) -> Result<Task, String> {
    conn.query_row(
        &format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id=?1"),
        params![id],
        row_to_task,
    )
    .map_err(|_| format!("task not found: {id}"))
}

pub fn list_tasks(
    conn: &Connection,
    include_done: bool,
    project_id: Option<&str>,
    tag: Option<&str>,
    parent_id: Option<&str>,
) -> Vec<Task> {
    let mut sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE 1=1");
    let mut args: Vec<String> = Vec::new();
    if !include_done {
        sql.push_str(" AND status NOT IN ('done','cancelled')");
    }
    if let Some(pid) = project_id {
        sql.push_str(&format!(" AND project_id = ?{}", args.len() + 1));
        args.push(pid.to_string());
    }
    if let Some(parent) = parent_id {
        // Subtasks only when asked for: the list stays flat by default.
        if parent != "none" {
            sql.push_str(&format!(" AND parent_id = ?{}", args.len() + 1));
            args.push(parent.to_string());
        }
    } else {
        sql.push_str(" AND parent_id IS NULL");
    }
    sql.push_str(" ORDER BY CASE status WHEN 'doing' THEN 0 ELSE 1 END, priority DESC, COALESCE(due_at, 9223372036854775807) ASC, sort ASC, created_at DESC");
    let mut stmt = match conn.prepare(&sql) {
        Ok(stmt) => stmt,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), row_to_task);
    let mut tasks: Vec<Task> = match rows {
        Ok(rows) => rows.flatten().collect(),
        Err(_) => return Vec::new(),
    };
    if let Some(wanted) = tag {
        let wanted = wanted.to_lowercase();
        tasks.retain(|task| task.tags.iter().any(|t| t == &wanted));
    }
    tasks
}

pub fn create_task(
    conn: &Connection,
    title: &str,
    project_id: Option<&str>,
    priority: i64,
    due_at: Option<i64>,
    tags: &[String],
    estimate_minutes: Option<i64>,
    recurrence: Option<&str>,
    notes: &str,
    parent_id: Option<&str>,
) -> Result<Task, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("a task needs a title".into());
    }
    if title.chars().count() > 300 {
        return Err("task title is too long (300 characters at most)".into());
    }
    let id = new_id("t");
    let stamp = now();
    let tags = dedupe_tags(tags);
    conn.execute(
        "INSERT INTO tasks(id, project_id, parent_id, title, notes, status, priority, due_at, estimate_minutes, spent_minutes, tags, recurrence, eisenhower, created_at, updated_at, completed_at, sort)
         VALUES(?1,?2,?3,?4,?5,'todo',?6,?7,?8,0,?9,?10,NULL,?11,?11,NULL,0)",
        params![
            id,
            project_id,
            parent_id,
            title,
            notes,
            priority.clamp(0, 4),
            due_at,
            estimate_minutes.map(|m| m.clamp(1, 100_000)),
            serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into()),
            recurrence,
            stamp
        ],
    )
    .map_err(|e| format!("cannot save task: {e}"))?;
    let task = get_task(conn, &id)?;
    log_activity(
        conn,
        "task.created",
        "owner",
        &format!("Task created: {}", task.title),
        &format!("due={:?} priority={}", task.due_at, task.priority),
        "low",
        "ok",
        None,
    );
    Ok(task)
}

/// Quick add: one line of natural language becomes a titled task with a due date, a priority,
/// tags and an estimate. Unknown words stay in the title untouched.
pub fn quick_add(conn: &Connection, text: &str, project_id: Option<&str>) -> Result<Task, String> {
    let parsed = parse_quick_add(text, local_today());
    create_task(
        conn,
        &parsed.title,
        project_id,
        parsed.priority,
        parsed.due_at,
        &parsed.tags,
        parsed.estimate_minutes,
        parsed.recurrence.as_deref(),
        "",
        None,
    )
}

#[derive(Clone, Debug, Default)]
pub struct QuickAdd {
    pub title: String,
    pub due_at: Option<i64>,
    pub priority: i64,
    pub tags: Vec<String>,
    pub estimate_minutes: Option<i64>,
    pub recurrence: Option<String>,
}

pub fn parse_quick_add(text: &str, today: NaiveDate) -> QuickAdd {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let mut out = QuickAdd::default();
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut consumed = vec![false; words.len()];

    // Explicit tags and priorities first: they are always attached to their own token.
    for (index, word) in words.iter().enumerate() {
        let raw = word
            .trim_matches(['(', '['])
            .trim_matches([',', '.', ')', ']']);
        if let Some(tag) = raw.strip_prefix('#') {
            if !tag.is_empty()
                && tag
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            {
                out.tags.push(tag.to_lowercase());
                consumed[index] = true;
                continue;
            }
        }
        let low = raw.to_lowercase();
        match low.as_str() {
            "!urgent" | "p0" | "!!!u" => {
                out.priority = 4;
                consumed[index] = true;
            }
            "!high" | "p1" | "!!!" | "!important" => {
                out.priority = 3;
                consumed[index] = true;
            }
            "!medium" | "p2" | "!!" => {
                out.priority = 2;
                consumed[index] = true;
            }
            "!low" | "p3" => {
                out.priority = 1;
                consumed[index] = true;
            }
            "every" if index + 1 < words.len() => match lower[index + 1].as_str() {
                "day" => {
                    out.recurrence = Some("daily".into());
                    consumed[index] = true;
                    consumed[index + 1] = true;
                }
                "week" => {
                    out.recurrence = Some("weekly".into());
                    consumed[index] = true;
                    consumed[index + 1] = true;
                }
                "month" => {
                    out.recurrence = Some("monthly".into());
                    consumed[index] = true;
                    consumed[index + 1] = true;
                }
                _ => {}
            },
            _ => {}
        }
        if let Some(minutes) = parse_estimate(&low) {
            if out.estimate_minutes.is_none() {
                out.estimate_minutes = Some(minutes);
                consumed[index] = true;
            }
        }
    }

    // Due date phrases. Look at adjacent tokens so "next monday" and "in 3 days" consume both.
    let mut time_of_day: Option<NaiveTime> = None;
    let mut date: Option<NaiveDate> = None;
    let mut index = 0;
    while index < lower.len() {
        if consumed[index] {
            index += 1;
            continue;
        }
        let word = lower[index]
            .trim_matches(['(', '['])
            .trim_matches([',', '.', ')', ']']);
        let next = if index + 1 < lower.len() {
            Some(lower[index + 1].as_str())
        } else {
            None
        };
        // "at 14:30" / "at 2pm"
        if word == "at" {
            if let Some(next_word) = next {
                if let Some(time) = parse_clock(next_word) {
                    time_of_day = Some(time);
                    consumed[index] = true;
                    consumed[index + 1] = true;
                    index += 2;
                    continue;
                }
            }
        }
        match word {
            "today" => {
                date = Some(today);
                consumed[index] = true;
            }
            "tonight" => {
                date = Some(today);
                time_of_day = Some(NaiveTime::from_hms_opt(21, 0, 0).unwrap());
                consumed[index] = true;
            }
            "tomorrow" | "tmr" | "tmrw" => {
                date = Some(today + Duration::days(1));
                consumed[index] = true;
            }
            "next" if next == Some("week") => {
                date = Some(today + Duration::days(7));
                consumed[index] = true;
                consumed[index + 1] = true;
            }
            "next" if next == Some("month") => {
                date = Some(today + Duration::days(30));
                consumed[index] = true;
                consumed[index + 1] = true;
            }
            "next" | "on" => {
                if let Some(next_word) = next {
                    if let Some(weekday) = parse_weekday(next_word) {
                        let mut days = (weekday.num_days_from_monday() + 7
                            - today.weekday().num_days_from_monday())
                            % 7;
                        // "next friday" said on a Friday means the Friday of next week; on any other
                        // day "next monday" is the upcoming Monday.
                        if days == 0 {
                            days += 7;
                        }
                        date = Some(today + Duration::days(days as i64));
                        consumed[index] = true;
                        consumed[index + 1] = true;
                        index += 2;
                        continue;
                    }
                }
            }
            "in" => {
                if let Some(next_word) = next {
                    let digits: String = next_word
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if let Ok(count) = digits.parse::<i64>() {
                        let unit = &next_word[digits.len()..];
                        let days = if unit.starts_with("day") {
                            count
                        } else if unit.starts_with("week") {
                            count * 7
                        } else if unit.starts_with("month") {
                            count * 30
                        } else {
                            0
                        };
                        if days > 0 {
                            date = Some(today + Duration::days(days));
                            consumed[index] = true;
                            consumed[index + 1] = true;
                            index += 2;
                            continue;
                        }
                    }
                }
            }
            _ => {}
        }
        if date.is_none() {
            if let Some(parsed_date) = NaiveDate::parse_from_str(word, "%Y-%m-%d").ok() {
                date = Some(parsed_date);
                consumed[index] = true;
            } else if let Some(weekday) = parse_weekday(word) {
                let days = (weekday.num_days_from_monday() + 7
                    - today.weekday().num_days_from_monday())
                    % 7;
                let days = if days == 0 { 7 } else { days };
                date = Some(today + Duration::days(days as i64));
                consumed[index] = true;
            } else if let Some(time) = parse_clock(word) {
                time_of_day = Some(time);
                consumed[index] = true;
            }
        }
        index += 1;
    }

    // Remaining words form the title.
    words = words
        .iter()
        .enumerate()
        .filter(|(i, _)| !consumed[*i])
        .map(|(_, word)| *word)
        .collect();
    let title = words.join(" ").trim().to_string();
    out.title = if title.is_empty() {
        text.trim().to_string()
    } else {
        title
    };
    if let Some(day) = date {
        let time = time_of_day.unwrap_or_else(|| NaiveTime::from_hms_opt(18, 0, 0).unwrap());
        out.due_at = Some(local_to_ms(day, time));
    } else if let Some(time) = time_of_day {
        // A time without a day means today, unless that moment already passed.
        let mut day = today;
        let candidate = local_to_ms(day, time);
        if candidate < now() {
            day += Duration::days(1);
        }
        out.due_at = Some(local_to_ms(day, time));
    }
    out
}

fn parse_weekday(word: &str) -> Option<Weekday> {
    match word.trim_end_matches(',') {
        "monday" | "mon" => Some(Weekday::Mon),
        "tuesday" | "tue" | "tues" => Some(Weekday::Tue),
        "wednesday" | "wed" => Some(Weekday::Wed),
        "thursday" | "thu" | "thur" | "thurs" => Some(Weekday::Thu),
        "friday" | "fri" => Some(Weekday::Fri),
        "saturday" | "sat" => Some(Weekday::Sat),
        "sunday" | "sun" => Some(Weekday::Sun),
        _ => None,
    }
}

fn parse_clock(word: &str) -> Option<NaiveTime> {
    let cleaned = word.trim_end_matches(',');
    if let Some((h, m)) = cleaned.split_once(':') {
        let hour: u32 = h.parse().ok()?;
        let minute: u32 = m.parse().ok()?;
        if hour < 24 && minute < 60 {
            return NaiveTime::from_hms_opt(hour, minute, 0);
        }
        return None;
    }
    let (digits, pm) = if let Some(d) = cleaned.strip_suffix("pm") {
        (d, Some(true))
    } else if let Some(d) = cleaned.strip_suffix("am") {
        (d, Some(false))
    } else if let Some(d) = cleaned.strip_suffix('h') {
        (d, None)
    } else {
        return None;
    };
    let mut hour: u32 = digits.parse().ok()?;
    if hour > 23 {
        return None;
    }
    if let Some(is_pm) = pm {
        if hour == 12 {
            hour = if is_pm { 12 } else { 0 };
        } else if is_pm {
            hour += 12;
        }
    }
    NaiveTime::from_hms_opt(hour, 0, 0)
}

fn parse_estimate(word: &str) -> Option<i64> {
    let cleaned = word.trim_matches(|c: char| !c.is_alphanumeric());
    let (digits, unit) = split_leading_digits(cleaned)?;
    match unit {
        "m" | "min" | "mins" | "minute" | "minutes" => Some(digits.clamp(1, 600)),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some((digits * 60).clamp(1, 600)),
        _ => None,
    }
}

fn split_leading_digits(text: &str) -> Option<(i64, &str)> {
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    if split == 0 {
        return None;
    }
    let digits: i64 = text[..split].parse().ok()?;
    Some((digits, &text[split..]))
}

fn dedupe_tags(tags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for tag in tags {
        let clean = tag.trim().trim_start_matches('#').to_lowercase();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

/// Apply a partial update. Only known fields are accepted; anything else is ignored rather than
/// written into SQL.
pub fn update_task(conn: &Connection, id: &str, patch: &Value) -> Result<Task, String> {
    let mut task = get_task(conn, id)?;
    if let Some(title) = patch.get("title").and_then(Value::as_str) {
        if !title.trim().is_empty() {
            task.title = title.trim().chars().take(300).collect();
        }
    }
    if let Some(notes) = patch.get("notes").and_then(Value::as_str) {
        task.notes = notes.to_string();
    }
    if let Some(status) = patch.get("status").and_then(Value::as_str) {
        if ["todo", "doing", "done", "cancelled"].contains(&status) {
            task.status = status.to_string();
            task.completed_at = if status == "done" { Some(now()) } else { None };
        }
    }
    if let Some(priority) = patch.get("priority").and_then(Value::as_i64) {
        task.priority = priority.clamp(0, 4);
    }
    if let Some(value) = patch.get("dueAt") {
        task.due_at = match value {
            Value::Null => None,
            Value::Number(n) => n.as_i64(),
            Value::String(s) if !s.is_empty() => s.parse().ok(),
            _ => task.due_at,
        };
    }
    if let Some(value) = patch.get("estimateMinutes") {
        task.estimate_minutes = match value {
            Value::Null => None,
            Value::Number(n) => n.as_i64().map(|m| m.clamp(1, 100_000)),
            _ => task.estimate_minutes,
        };
    }
    if let Some(project) = patch.get("projectId") {
        task.project_id = match project {
            Value::Null => None,
            Value::String(s) if s.is_empty() => None,
            Value::String(s) => Some(s.clone()),
            _ => task.project_id,
        };
    }
    if let Some(tags) = patch.get("tags").and_then(Value::as_array) {
        task.tags = dedupe_tags(
            &tags
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>(),
        );
    }
    if let Some(value) = patch.get("recurrence") {
        task.recurrence = match value {
            Value::Null => None,
            Value::String(s) if s.is_empty() => None,
            Value::String(s) => Some(s.clone()),
            _ => task.recurrence,
        };
    }
    if let Some(value) = patch.get("eisenhower") {
        task.eisenhower = match value {
            Value::Null => None,
            Value::String(s) if s.is_empty() => None,
            Value::String(s) => Some(s.clone()),
            _ => task.eisenhower,
        };
    }
    if let Some(spent) = patch.get("spentMinutes").and_then(Value::as_i64) {
        task.spent_minutes = spent.max(0);
    }
    task.updated_at = now();
    conn.execute(
        "UPDATE tasks SET project_id=?2, title=?3, notes=?4, status=?5, priority=?6, due_at=?7,
         estimate_minutes=?8, spent_minutes=?9, tags=?10, recurrence=?11, eisenhower=?12, updated_at=?13, completed_at=?14 WHERE id=?1",
        params![
            id,
            task.project_id,
            task.title,
            task.notes,
            task.status,
            task.priority,
            task.due_at,
            task.estimate_minutes,
            task.spent_minutes,
            serde_json::to_string(&task.tags).unwrap_or_else(|_| "[]".into()),
            task.recurrence,
            task.eisenhower,
            task.updated_at,
            task.completed_at
        ],
    )
    .map_err(|e| format!("cannot update task: {e}"))?;
    Ok(task)
}

/// Complete a task. A repeating task comes back with its next due date; the completed instance
/// stays in the history.
pub fn complete_task(conn: &Connection, id: &str) -> Result<Task, String> {
    let mut task = get_task(conn, id)?;
    let stamp = now();
    task.status = "done".into();
    task.completed_at = Some(stamp);
    task.updated_at = stamp;
    conn.execute(
        "UPDATE tasks SET status='done', completed_at=?2, updated_at=?2 WHERE id=?1",
        params![id, stamp],
    )
    .map_err(|e| e.to_string())?;
    if let Some(rule) = task.recurrence.clone() {
        let base = task.due_at.unwrap_or(stamp);
        let next_due = match rule.as_str() {
            "daily" => base + Duration::days(1).num_milliseconds(),
            "weekly" => base + Duration::days(7).num_milliseconds(),
            "monthly" => base + Duration::days(30).num_milliseconds(),
            "weekdays" => {
                let mut next = base + Duration::days(1).num_milliseconds();
                let mut guard = 0;
                while guard < 7 {
                    let weekday = Utc
                        .timestamp_millis_opt(next)
                        .single()
                        .map(|d| d.with_timezone(&Guadeloupe).weekday());
                    if !matches!(weekday, Some(Weekday::Sat) | Some(Weekday::Sun)) {
                        break;
                    }
                    next += Duration::days(1).num_milliseconds();
                    guard += 1;
                }
                next
            }
            _ => base + Duration::days(1).num_milliseconds(),
        };
        let _ = create_task(
            conn,
            &task.title,
            task.project_id.as_deref(),
            task.priority,
            Some(next_due),
            &task.tags,
            task.estimate_minutes,
            Some(&rule),
            &task.notes,
            task.parent_id.as_deref(),
        );
    }
    Ok(get_task(conn, id)?)
}

pub fn delete_task(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM tasks WHERE parent_id=?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM tasks WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Today's plan: overdue first, then what is due today, then undated work ordered by priority.
pub fn plan_day(conn: &Connection) -> Vec<Task> {
    let today = local_today();
    let (_, end) = day_bounds(today);
    let mut tasks = list_tasks(conn, false, None, None, None);
    tasks.sort_by_key(|task| {
        let bucket = match task.due_at {
            Some(due) if due < end - 86_400_000 => 0,
            Some(due) if due < end => 1,
            Some(_) => 3,
            None => 2,
        };
        (bucket, -task.priority, task.due_at.unwrap_or(i64::MAX))
    });
    tasks.truncate(12);
    tasks
}

pub fn add_time_entry(
    conn: &Connection,
    task_id: Option<&str>,
    minutes: i64,
) -> Result<(), String> {
    let minutes = minutes.clamp(1, 24 * 60);
    let stamp = now();
    conn.execute(
        "INSERT INTO time_entries(id, task_id, started_at, ended_at, minutes, kind) VALUES(?1,?2,?3,?3,?4,'manual')",
        params![new_id("te"), task_id, stamp, minutes],
    )
    .map_err(|e| e.to_string())?;
    if let Some(task) = task_id {
        let _ = conn.execute(
            "UPDATE tasks SET spent_minutes = spent_minutes + ?2, updated_at=?3 WHERE id=?1",
            params![task, minutes, stamp],
        );
    }
    Ok(())
}

pub fn stats(conn: &Connection, days: i64) -> Value {
    let days = days.clamp(1, 90);
    let today = local_today();
    let mut completed_by_day = Vec::new();
    let mut total_completed = 0i64;
    for offset in (0..days).rev() {
        let date = today - Duration::days(offset);
        let (start, end) = day_bounds(date);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE status='done' AND completed_at >= ?1 AND completed_at < ?2",
                params![start, end],
                |row| row.get(0),
            )
            .unwrap_or(0);
        total_completed += count;
        completed_by_day.push(json!({"date": format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day()), "completed": count}));
    }
    let open: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tasks WHERE status NOT IN ('done','cancelled')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let overdue: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tasks WHERE status NOT IN ('done','cancelled') AND due_at IS NOT NULL AND due_at < ?1",
            params![now()],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let week_start = day_bounds(today - Duration::days(6)).0;
    let week_minutes: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(minutes),0) FROM time_entries WHERE started_at >= ?1",
            params![week_start],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let week_done: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tasks WHERE status='done' AND completed_at >= ?1",
            params![week_start],
            |row| row.get(0),
        )
        .unwrap_or(0);
    json!({
        "days": completed_by_day,
        "totalCompleted": total_completed,
        "weekCompleted": week_done,
        "open": open,
        "overdue": overdue,
        "weekMinutes": week_minutes,
    })
}

pub fn project_list(conn: &Connection) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT p.id, p.name, p.color, p.description, p.archived, p.created_at,
           (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.status NOT IN ('done','cancelled')),
           (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.status='done')
         FROM projects p ORDER BY p.archived ASC, p.name COLLATE NOCASE ASC",
    ) else {
        return out;
    };
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "name": row.get::<_, String>(1)?,
            "color": row.get::<_, String>(2)?,
            "description": row.get::<_, String>(3)?,
            "archived": row.get::<_, i64>(4)? != 0,
            "createdAt": row.get::<_, i64>(5)?,
            "openTasks": row.get::<_, i64>(6)?,
            "doneTasks": row.get::<_, i64>(7)?,
        }))
    });
    if let Ok(rows) = rows {
        out = rows.flatten().collect();
    }
    out
}

pub fn create_project(
    conn: &Connection,
    name: &str,
    color: &str,
    description: &str,
) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a project needs a name".into());
    }
    let id = new_id("p");
    let stamp = now();
    conn.execute(
        "INSERT INTO projects(id, name, color, description, archived, created_at, updated_at) VALUES(?1,?2,?3,?4,0,?5,?5)",
        params![id, name.chars().take(80).collect::<String>(), color, description, stamp],
    )
    .map_err(|e| e.to_string())?;
    let _ = log_activity(
        conn,
        "project.created",
        "owner",
        &format!("Project created: {name}"),
        "",
        "low",
        "ok",
        None,
    );
    project_get(conn, &id)
}

pub fn project_get(conn: &Connection, id: &str) -> Result<Value, String> {
    project_list(conn)
        .into_iter()
        .find(|project| project["id"] == id)
        .ok_or_else(|| format!("project not found: {id}"))
}

pub fn update_project(conn: &Connection, id: &str, patch: &Value) -> Result<Value, String> {
    let current = project_get(conn, id)?;
    let name = patch
        .get("name")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| current["name"].as_str().unwrap_or("").to_string());
    let color = patch
        .get("color")
        .and_then(Value::as_str)
        .unwrap_or_else(|| current["color"].as_str().unwrap_or("#5eead4"))
        .to_string();
    let description = patch
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_else(|| current["description"].as_str().unwrap_or(""))
        .to_string();
    let archived = patch
        .get("archived")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| current["archived"].as_bool().unwrap_or(false))
        as i64;
    conn.execute(
        "UPDATE projects SET name=?2, color=?3, description=?4, archived=?5, updated_at=?6 WHERE id=?1",
        params![id, name, color, description, archived, now()],
    )
    .map_err(|e| e.to_string())?;
    project_get(conn, id)
}

pub fn delete_project(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE tasks SET project_id=NULL WHERE project_id=?1",
        params![id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM projects WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// A task by a loose title match, used by the assistant when it has a name rather than an id.
pub fn find_task(conn: &Connection, needle: &str) -> Option<Task> {
    let needle = needle.trim().to_lowercase();
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TASK_COLUMNS} FROM tasks WHERE status NOT IN ('done','cancelled') ORDER BY priority DESC, created_at DESC"
        ))
        .ok()?;
    let tasks: Vec<Task> = stmt.query_map([], row_to_task).ok()?.flatten().collect();
    tasks
        .iter()
        .find(|task| task.id == needle || task.title.to_lowercase() == needle)
        .cloned()
        .or_else(|| {
            tasks
                .into_iter()
                .find(|task| task.title.to_lowercase().contains(&needle))
        })
}

pub fn memory_list(conn: &Connection, needle: Option<&str>) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare("SELECT id, kind, text, source, created_at FROM memories ORDER BY created_at DESC LIMIT 300") else {
        return out;
    };
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "id": row.get::<_, String>(0)?,
            "kind": row.get::<_, String>(1)?,
            "text": row.get::<_, String>(2)?,
            "source": row.get::<_, String>(3)?,
            "createdAt": row.get::<_, i64>(4)?,
        }))
    });
    if let Ok(rows) = rows {
        for item in rows.flatten() {
            if let Some(needle) = needle {
                let hay = item["text"].as_str().unwrap_or("").to_lowercase();
                if !hay.contains(&needle.to_lowercase()) {
                    continue;
                }
            }
            out.push(item);
        }
    }
    out
}

pub fn memory_save(conn: &Connection, text: &str, kind: &str) -> Result<Value, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("nothing to remember".into());
    }
    if text.len() > 4000 {
        return Err("memory is too long (4000 bytes at most)".into());
    }
    let id = new_id("m");
    let stamp = now();
    conn.execute(
        "INSERT INTO memories(id, kind, text, source, created_at) VALUES(?1,?2,?3,'user',?4)",
        params![id, kind, text, stamp],
    )
    .map_err(|e| e.to_string())?;
    let _ = log_activity(
        conn,
        "memory.saved",
        "owner",
        "Memory saved",
        text,
        "low",
        "ok",
        None,
    );
    Ok(json!({"id": id, "kind": kind, "text": text, "source": "user", "createdAt": stamp}))
}

pub fn memory_delete(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM memories WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Focus: start a session (pomodoro/flowtime) and stop it, recording the elapsed minutes.
pub fn focus_start(
    conn: &Connection,
    mode: &str,
    minutes: i64,
    task_id: Option<&str>,
) -> Result<Value, String> {
    let mode = if mode == "flowtime" {
        "flowtime"
    } else {
        "pomodoro"
    };
    let id = new_id("f");
    let stamp = now();
    conn.execute(
        "INSERT INTO focus_sessions(id, task_id, started_at, ended_at, mode, minutes) VALUES(?1,?2,?3,NULL,?4,?5)",
        params![id, task_id, stamp, mode, minutes.clamp(1, 180)],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({"id": id, "taskId": task_id, "startedAt": stamp, "mode": mode, "minutes": minutes}))
}

pub fn focus_stop(conn: &Connection, id: &str) -> Result<Value, String> {
    let started: i64 = conn
        .query_row(
            "SELECT started_at FROM focus_sessions WHERE id=?1 AND ended_at IS NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no running focus session with that id".to_string())?;
    let stamp = now();
    let elapsed = ((stamp - started) / 60_000).max(0) as i64;
    conn.execute(
        "UPDATE focus_sessions SET ended_at=?2 WHERE id=?1",
        params![id, stamp],
    )
    .map_err(|e| e.to_string())?;
    if elapsed > 0 {
        let task: Option<String> = conn
            .query_row(
                "SELECT task_id FROM focus_sessions WHERE id=?1",
                params![id],
                |row| row.get(0),
            )
            .ok()
            .flatten();
        let _ = add_time_entry(conn, task.as_deref(), elapsed.min(720));
    }
    Ok(json!({"id": id, "minutes": elapsed}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    fn memory_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::store::TEST_SCHEMA).unwrap();
        conn
    }

    #[test]
    fn quick_add_reads_dates_priorities_tags_and_estimates() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(); // a Friday
        let parsed = parse_quick_add("Finish Rust project tomorrow !high #dev 45m", today);
        assert_eq!(parsed.title, "Finish Rust project");
        assert_eq!(parsed.priority, 3);
        assert_eq!(parsed.tags, vec!["dev".to_string()]);
        assert_eq!(parsed.estimate_minutes, Some(45));
        let due = Utc
            .timestamp_millis_opt(parsed.due_at.unwrap())
            .unwrap()
            .with_timezone(&Guadeloupe);
        assert_eq!(
            due.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 26).unwrap()
        );
        assert_eq!(due.hour(), 18);
    }

    #[test]
    fn quick_add_reads_next_weekday_and_clock() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap(); // Friday
        let parsed = parse_quick_add("Call the school next monday at 09:30", today);
        assert_eq!(parsed.title, "Call the school");
        let due = Utc
            .timestamp_millis_opt(parsed.due_at.unwrap())
            .unwrap()
            .with_timezone(&Guadeloupe);
        assert_eq!(
            due.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()
        );
        assert_eq!(due.hour(), 9);
        assert_eq!(due.minute(), 30);
    }

    #[test]
    fn tasks_survive_reopen_and_recurrence_creates_the_next_one() {
        let dir = std::env::temp_dir().join(format!("jarvis-tasks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("db.sqlite");
        let due = Some(local_to_ms(
            local_today(),
            NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
        ));
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(crate::store::TEST_SCHEMA).unwrap();
            let task = create_task(
                &conn,
                "Daily review",
                None,
                2,
                due,
                &["habit".into()],
                Some(15),
                Some("daily"),
                "",
                None,
            )
            .unwrap();
            assert_eq!(task.title, "Daily review");
            complete_task(&conn, &task.id).unwrap();
        }
        let conn = Connection::open(&db_path).unwrap();
        let open = list_tasks(&conn, false, None, None, None);
        assert_eq!(open.len(), 1, "the next occurrence must be open");
        assert_eq!(open[0].title, "Daily review");
        assert!(open[0].due_at.unwrap() > due.unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_ignores_unknown_fields_and_clamps_priority() {
        let conn = memory_db();
        let task = create_task(
            &conn,
            "Write notes",
            None,
            9,
            None,
            &[],
            None,
            None,
            "",
            None,
        )
        .unwrap();
        assert_eq!(task.priority, 4);
        let updated = update_task(
            &conn,
            &task.id,
            &json!({"title": "Write better notes", "priority": -3, "drop table": true}),
        )
        .unwrap();
        assert_eq!(updated.title, "Write better notes");
        assert_eq!(updated.priority, 0);
    }

    #[test]
    fn a_done_task_is_kept_out_of_the_open_list() {
        let conn = memory_db();
        let task = create_task(&conn, "One", None, 0, None, &[], None, None, "", None).unwrap();
        complete_task(&conn, &task.id).unwrap();
        assert!(list_tasks(&conn, false, None, None, None).is_empty());
        assert_eq!(list_tasks(&conn, true, None, None, None).len(), 1);
    }
}
