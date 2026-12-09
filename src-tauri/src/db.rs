//! Local SQLite storage: saved servers, task history and settings.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type DbResult<T> = Result<T, String>;

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

pub const SETTING_KEYS: &[&str] = &[
    "theme",
    "locale",
    "dnsResolver",
    "customResolvers",
    "portscanConcurrency",
    "lanscanConcurrency",
    "retentionDays",
    "retentionMax",
    "acceptedTerms",
    "ipFlags",
    "autoUpdate",
];

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS servers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER,
    grp TEXT NOT NULL DEFAULT '',
    tags TEXT NOT NULL DEFAULT '[]',
    notes TEXT NOT NULL DEFAULT '',
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    params TEXT NOT NULL,
    status TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    duration_ms INTEGER,
    result TEXT
);
CREATE INDEX IF NOT EXISTS tasks_started_at ON tasks(started_at DESC);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
    pub group: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRow {
    pub id: String,
    pub kind: String,
    pub target: String,
    pub params: Value,
    pub status: String,
    pub started_at: i64,
    pub duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

pub fn open(path: &Path) -> DbResult<Connection> {
    let conn = Connection::open(path).map_err(err)?;
    init(&conn)?;
    Ok(conn)
}

pub fn init(conn: &Connection) -> DbResult<()> {
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .map_err(err)?;
    conn.execute_batch(SCHEMA).map_err(err)?;
    // Tasks still marked running were interrupted when the app last closed.
    conn.execute("UPDATE tasks SET status = 'cancelled' WHERE status = 'running'", [])
        .map_err(err)?;
    Ok(())
}

fn validate_server(s: &Server) -> DbResult<()> {
    if s.name.trim().is_empty() {
        return Err("name is required".into());
    }
    if s.host.trim().is_empty() {
        return Err("host is required".into());
    }
    if s.port == Some(0) {
        return Err("port must be 1-65535".into());
    }
    Ok(())
}

fn row_to_server(row: &rusqlite::Row<'_>) -> rusqlite::Result<Server> {
    let tags: String = row.get(5)?;
    Ok(Server {
        id: row.get(0)?,
        name: row.get(1)?,
        host: row.get(2)?,
        port: row.get(3)?,
        group: row.get(4)?,
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        notes: row.get(6)?,
        sort_order: row.get(7)?,
    })
}

pub fn servers_list(conn: &Connection) -> DbResult<Vec<Server>> {
    let mut stmt = conn
        .prepare("SELECT id, name, host, port, grp, tags, notes, sort_order FROM servers ORDER BY sort_order, name")
        .map_err(err)?;
    let rows = stmt.query_map([], row_to_server).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

pub fn server_save(conn: &Connection, mut s: Server) -> DbResult<Server> {
    validate_server(&s)?;
    s.name = s.name.trim().to_string();
    s.host = s.host.trim().to_string();
    s.group = s.group.trim().to_string();
    s.tags = s
        .tags
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    let tags = serde_json::to_string(&s.tags).map_err(|e| e.to_string())?;
    if s.id.is_empty() {
        s.id = uuid::Uuid::new_v4().to_string();
        let next: i64 = conn
            .query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM servers", [], |r| {
                r.get(0)
            })
            .map_err(err)?;
        s.sort_order = next;
        conn.execute(
            "INSERT INTO servers (id, name, host, port, grp, tags, notes, sort_order, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![s.id, s.name, s.host, s.port, s.group, tags, s.notes, s.sort_order, now_ms()],
        )
        .map_err(err)?;
    } else {
        let changed = conn
            .execute(
                "UPDATE servers SET name = ?2, host = ?3, port = ?4, grp = ?5, tags = ?6, notes = ?7 WHERE id = ?1",
                params![s.id, s.name, s.host, s.port, s.group, tags, s.notes],
            )
            .map_err(err)?;
        if changed == 0 {
            return Err("server not found".into());
        }
        s.sort_order = conn
            .query_row("SELECT sort_order FROM servers WHERE id = ?1", [&s.id], |r| r.get(0))
            .map_err(err)?;
    }
    Ok(s)
}

pub fn server_delete(conn: &Connection, id: &str) -> DbResult<()> {
    conn.execute("DELETE FROM servers WHERE id = ?1", [id]).map_err(err)?;
    Ok(())
}

pub fn servers_reorder(conn: &mut Connection, ids: &[String]) -> DbResult<()> {
    let tx = conn.transaction().map_err(err)?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE servers SET sort_order = ?2 WHERE id = ?1",
            params![id, i as i64],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)
}

pub fn servers_import(conn: &mut Connection, servers: Vec<Server>) -> DbResult<usize> {
    let mut count = 0;
    let tx = conn.transaction().map_err(err)?;
    for mut s in servers {
        if validate_server(&s).is_err() {
            continue;
        }
        s.id = String::new();
        server_save(&tx, s)?;
        count += 1;
    }
    tx.commit().map_err(err)?;
    Ok(count)
}

pub fn task_insert(
    conn: &Connection,
    id: &str,
    kind: &str,
    target: &str,
    params: &Value,
    started_at: i64,
) -> DbResult<()> {
    conn.execute(
        "INSERT INTO tasks (id, kind, target, params, status, started_at) VALUES (?1, ?2, ?3, ?4, 'running', ?5)",
        params![id, kind, target, params.to_string(), started_at],
    )
    .map_err(err)?;
    Ok(())
}

pub fn task_finish(conn: &Connection, id: &str, status: &str, duration_ms: i64, result: &Value) -> DbResult<()> {
    conn.execute(
        "UPDATE tasks SET status = ?2, duration_ms = ?3, result = ?4 WHERE id = ?1",
        params![id, status, duration_ms, result.to_string()],
    )
    .map_err(err)?;
    Ok(())
}

fn row_to_task(row: &rusqlite::Row<'_>, with_result: bool) -> rusqlite::Result<TaskRow> {
    let params: String = row.get(3)?;
    let result: Option<String> = if with_result { row.get(7)? } else { None };
    Ok(TaskRow {
        id: row.get(0)?,
        kind: row.get(1)?,
        target: row.get(2)?,
        params: serde_json::from_str(&params).unwrap_or(Value::Null),
        status: row.get(4)?,
        started_at: row.get(5)?,
        duration_ms: row.get(6)?,
        result: result.and_then(|r| serde_json::from_str(&r).ok()),
    })
}

pub fn tasks_list(conn: &Connection, limit: i64, kind: Option<&str>) -> DbResult<Vec<TaskRow>> {
    let limit = limit.clamp(1, 1000);
    let sql = "SELECT id, kind, target, params, status, started_at, duration_ms, NULL FROM tasks \
               WHERE (?1 IS NULL OR kind = ?1) ORDER BY started_at DESC LIMIT ?2";
    let mut stmt = conn.prepare(sql).map_err(err)?;
    let rows = stmt
        .query_map(params![kind, limit], |r| row_to_task(r, false))
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

pub fn task_get(conn: &Connection, id: &str) -> DbResult<TaskRow> {
    conn.query_row(
        "SELECT id, kind, target, params, status, started_at, duration_ms, result FROM tasks WHERE id = ?1",
        [id],
        |r| row_to_task(r, true),
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| "task not found".into())
}

pub fn task_delete(conn: &Connection, id: &str) -> DbResult<()> {
    conn.execute("DELETE FROM tasks WHERE id = ?1 AND status != 'running'", [id])
        .map_err(err)?;
    Ok(())
}

pub fn tasks_clear(conn: &Connection) -> DbResult<()> {
    conn.execute("DELETE FROM tasks WHERE status != 'running'", [])
        .map_err(err)?;
    Ok(())
}

pub fn settings_get(conn: &Connection) -> DbResult<HashMap<String, String>> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings").map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?;
    rows.collect::<Result<HashMap<_, _>, _>>().map_err(err)
}

pub fn setting_set(conn: &Connection, key: &str, value: &str) -> DbResult<()> {
    if !SETTING_KEYS.contains(&key) {
        return Err(format!("unknown setting {key}"));
    }
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(err)?;
    Ok(())
}

fn setting_i64(conn: &Connection, key: &str, default: i64) -> i64 {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
        r.get::<_, String>(0)
    })
    .ok()
    .and_then(|v| v.parse().ok())
    .unwrap_or(default)
}

/// Deletes history older than `retentionDays` and beyond `retentionMax` rows.
pub fn apply_retention(conn: &Connection) -> DbResult<()> {
    let days = setting_i64(conn, "retentionDays", 30).max(1);
    let max = setting_i64(conn, "retentionMax", 500).max(10);
    let cutoff = now_ms() - days * 24 * 60 * 60 * 1000;
    conn.execute(
        "DELETE FROM tasks WHERE status != 'running' AND started_at < ?1",
        [cutoff],
    )
    .map_err(err)?;
    conn.execute(
        "DELETE FROM tasks WHERE status != 'running' AND id NOT IN (SELECT id FROM tasks ORDER BY started_at DESC LIMIT ?1)",
        [max],
    )
    .map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        c
    }

    #[test]
    fn servers_crud_and_order() {
        let mut c = mem();
        let a = server_save(
            &c,
            Server {
                name: "Web".into(),
                host: "example.com".into(),
                port: Some(443),
                tags: vec![" prod ".into(), "".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(a.tags, vec!["prod"]);
        let b = server_save(
            &c,
            Server {
                name: "Router".into(),
                host: "192.168.1.1".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(b.sort_order, 1);
        servers_reorder(&mut c, &[b.id.clone(), a.id.clone()]).unwrap();
        let list = servers_list(&c).unwrap();
        assert_eq!(list[0].id, b.id);
        assert!(server_save(&c, Server::default()).is_err());
        let n = servers_import(&mut c, vec![a.clone(), Server::default()]).unwrap();
        assert_eq!(n, 1);
        server_delete(&c, &a.id).unwrap();
        assert_eq!(servers_list(&c).unwrap().len(), 2);
    }

    #[test]
    fn tasks_and_retention() {
        let c = mem();
        let params = serde_json::json!({"host": "a"});
        task_insert(&c, "old", "ping", "a", &params, 1).unwrap();
        task_finish(&c, "old", "ok", 10, &serde_json::json!({"items": []})).unwrap();
        task_insert(&c, "new", "dns", "b", &params, now_ms()).unwrap();
        task_finish(&c, "new", "ok", 5, &serde_json::json!({"items": [1]})).unwrap();
        apply_retention(&c).unwrap();
        let list = tasks_list(&c, 50, None).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].result.is_none());
        assert_eq!(task_get(&c, "new").unwrap().result.unwrap()["items"][0], 1);
        assert_eq!(tasks_list(&c, 50, Some("ping")).unwrap().len(), 0);
    }

    #[test]
    fn settings_whitelist() {
        let c = mem();
        setting_set(&c, "theme", "dark").unwrap();
        assert!(setting_set(&c, "evil", "1").is_err());
        assert_eq!(settings_get(&c).unwrap()["theme"], "dark");
    }
}
