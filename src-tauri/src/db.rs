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
    "aiEnabled",
    "aiProviders",
    "aiActive",
    "aiConsent",
    "aiSshMode",
    "speedtestServers",
    "speedtestActive",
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
CREATE TABLE IF NOT EXISTS known_hosts (
    id TEXT PRIMARY KEY,
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    algorithm TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    public_key TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    UNIQUE (host, port, algorithm)
);
-- Metadata only: the password or private key lives in the OS keychain.
CREATE TABLE IF NOT EXISTS ssh_credentials (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    username TEXT NOT NULL,
    kind TEXT NOT NULL,
    key_type TEXT,
    key_fingerprint TEXT,
    created_at INTEGER NOT NULL
);
"#;

/// Columns added after the first release, applied when missing.
const MIGRATIONS: &[(&str, &str, &str)] = &[
    ("servers", "ssh_user", "ALTER TABLE servers ADD COLUMN ssh_user TEXT"),
    (
        "servers",
        "ssh_credential_id",
        "ALTER TABLE servers ADD COLUMN ssh_credential_id TEXT",
    ),
];

fn has_column(conn: &Connection, table: &str, column: &str) -> DbResult<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).map_err(err)?;
    let names = stmt.query_map([], |r| r.get::<_, String>(1)).map_err(err)?;
    for name in names {
        if name.map_err(err)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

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
    pub ssh_user: Option<String>,
    pub ssh_credential_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KnownHost {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub fingerprint: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SshCredential {
    pub id: String,
    pub label: String,
    pub username: String,
    /// `password` or `key`
    pub kind: String,
    pub key_type: Option<String>,
    pub key_fingerprint: Option<String>,
    pub created_at: i64,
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
    for (table, column, sql) in MIGRATIONS {
        if !has_column(conn, table, column)? {
            conn.execute_batch(sql).map_err(err)?;
        }
    }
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
        ssh_user: row.get(8)?,
        ssh_credential_id: row.get(9)?,
    })
}

pub fn servers_list(conn: &Connection) -> DbResult<Vec<Server>> {
    let mut stmt = conn
        .prepare("SELECT id, name, host, port, grp, tags, notes, sort_order, ssh_user, ssh_credential_id FROM servers ORDER BY sort_order, name")
        .map_err(err)?;
    let rows = stmt.query_map([], row_to_server).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

pub fn server_get(conn: &Connection, id: &str) -> DbResult<Server> {
    conn.query_row(
        "SELECT id, name, host, port, grp, tags, notes, sort_order, ssh_user, ssh_credential_id FROM servers WHERE id = ?1",
        [id],
        row_to_server,
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| "server not found".into())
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
    s.ssh_user = s.ssh_user.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
    s.ssh_credential_id = s.ssh_credential_id.filter(|c| !c.is_empty());
    if s.id.is_empty() {
        s.id = uuid::Uuid::new_v4().to_string();
        let next: i64 = conn
            .query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM servers", [], |r| {
                r.get(0)
            })
            .map_err(err)?;
        s.sort_order = next;
        conn.execute(
            "INSERT INTO servers (id, name, host, port, grp, tags, notes, sort_order, created_at, ssh_user, ssh_credential_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![s.id, s.name, s.host, s.port, s.group, tags, s.notes, s.sort_order, now_ms(), s.ssh_user, s.ssh_credential_id],
        )
        .map_err(err)?;
    } else {
        let changed = conn
            .execute(
                "UPDATE servers SET name = ?2, host = ?3, port = ?4, grp = ?5, tags = ?6, notes = ?7, ssh_user = ?8, ssh_credential_id = ?9 WHERE id = ?1",
                params![s.id, s.name, s.host, s.port, s.group, tags, s.notes, s.ssh_user, s.ssh_credential_id],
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

/// The stored keys for `host:port`, one per algorithm.
pub fn known_hosts_for(conn: &Connection, host: &str, port: u16) -> DbResult<Vec<(String, String)>> {
    let mut stmt = conn
        .prepare("SELECT algorithm, fingerprint FROM known_hosts WHERE host = ?1 AND port = ?2")
        .map_err(err)?;
    let rows = stmt
        .query_map(params![host.to_ascii_lowercase(), port], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

/// Stores (or replaces) the trusted key of `host:port` for its algorithm. A
/// changed key the user accepted replaces every key stored for that host.
pub fn known_host_save(
    conn: &Connection,
    host: &str,
    port: u16,
    algorithm: &str,
    fingerprint: &str,
    public_key: &str,
    replace_all: bool,
) -> DbResult<()> {
    let host = host.to_ascii_lowercase();
    if replace_all {
        conn.execute(
            "DELETE FROM known_hosts WHERE host = ?1 AND port = ?2",
            params![host, port],
        )
        .map_err(err)?;
    }
    conn.execute(
        "INSERT INTO known_hosts (id, host, port, algorithm, fingerprint, public_key, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(host, port, algorithm) DO UPDATE SET fingerprint = excluded.fingerprint, public_key = excluded.public_key, added_at = excluded.added_at",
        params![uuid::Uuid::new_v4().to_string(), host, port, algorithm, fingerprint, public_key, now_ms()],
    )
    .map_err(err)?;
    Ok(())
}

pub fn known_hosts_list(conn: &Connection) -> DbResult<Vec<KnownHost>> {
    let mut stmt = conn
        .prepare("SELECT id, host, port, algorithm, fingerprint, added_at FROM known_hosts ORDER BY host, port")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(KnownHost {
                id: r.get(0)?,
                host: r.get(1)?,
                port: r.get(2)?,
                algorithm: r.get(3)?,
                fingerprint: r.get(4)?,
                added_at: r.get(5)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

pub fn known_host_delete(conn: &Connection, id: &str) -> DbResult<()> {
    conn.execute("DELETE FROM known_hosts WHERE id = ?1", [id])
        .map_err(err)?;
    Ok(())
}

fn row_to_credential(r: &rusqlite::Row<'_>) -> rusqlite::Result<SshCredential> {
    Ok(SshCredential {
        id: r.get(0)?,
        label: r.get(1)?,
        username: r.get(2)?,
        kind: r.get(3)?,
        key_type: r.get(4)?,
        key_fingerprint: r.get(5)?,
        created_at: r.get(6)?,
    })
}

const CREDENTIAL_COLUMNS: &str = "id, label, username, kind, key_type, key_fingerprint, created_at";

pub fn ssh_credentials_list(conn: &Connection) -> DbResult<Vec<SshCredential>> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {CREDENTIAL_COLUMNS} FROM ssh_credentials ORDER BY label COLLATE NOCASE"
        ))
        .map_err(err)?;
    let rows = stmt.query_map([], row_to_credential).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

pub fn ssh_credential_get(conn: &Connection, id: &str) -> DbResult<SshCredential> {
    conn.query_row(
        &format!("SELECT {CREDENTIAL_COLUMNS} FROM ssh_credentials WHERE id = ?1"),
        [id],
        row_to_credential,
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| "saved credential not found".into())
}

/// Inserts or updates the metadata; the caller stores the secret first.
pub fn ssh_credential_upsert(conn: &Connection, c: &SshCredential) -> DbResult<()> {
    conn.execute(
        "INSERT INTO ssh_credentials (id, label, username, kind, key_type, key_fingerprint, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(id) DO UPDATE SET label = excluded.label, username = excluded.username, kind = excluded.kind, \
         key_type = excluded.key_type, key_fingerprint = excluded.key_fingerprint",
        params![c.id, c.label, c.username, c.kind, c.key_type, c.key_fingerprint, c.created_at],
    )
    .map_err(err)?;
    Ok(())
}

/// Removes the metadata and unlinks it from servers.
pub fn ssh_credential_delete(conn: &Connection, id: &str) -> DbResult<()> {
    conn.execute("DELETE FROM ssh_credentials WHERE id = ?1", [id])
        .map_err(err)?;
    conn.execute(
        "UPDATE servers SET ssh_credential_id = NULL WHERE ssh_credential_id = ?1",
        [id],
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
    fn known_hosts_and_credentials() {
        let c = mem();
        assert!(known_hosts_for(&c, "Router.lan", 22).unwrap().is_empty());
        known_host_save(&c, "Router.lan", 22, "ssh-ed25519", "SHA256:a", "k1", false).unwrap();
        known_host_save(&c, "router.lan", 22, "ssh-ed25519", "SHA256:b", "k2", false).unwrap();
        known_host_save(&c, "router.lan", 22, "rsa-sha2-512", "SHA256:r", "k3", false).unwrap();
        let mut found = known_hosts_for(&c, "ROUTER.LAN", 22).unwrap();
        found.sort();
        assert_eq!(
            found,
            vec![
                ("rsa-sha2-512".into(), "SHA256:r".into()),
                ("ssh-ed25519".into(), "SHA256:b".into())
            ]
        );
        known_host_save(&c, "router.lan", 22, "ssh-ed25519", "SHA256:c", "k4", true).unwrap();
        assert_eq!(known_hosts_list(&c).unwrap().len(), 1);

        let cred = SshCredential {
            id: "c1".into(),
            label: "Router".into(),
            username: "admin".into(),
            kind: "password".into(),
            created_at: 1,
            ..Default::default()
        };
        ssh_credential_upsert(&c, &cred).unwrap();
        let s = server_save(
            &c,
            Server {
                name: "R".into(),
                host: "router.lan".into(),
                ssh_user: Some(" admin ".into()),
                ssh_credential_id: Some("c1".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.ssh_user.as_deref(), Some("admin"));
        assert_eq!(server_get(&c, &s.id).unwrap(), s);
        assert!(server_get(&c, "missing").is_err());
        assert_eq!(ssh_credential_get(&c, "c1").unwrap().label, "Router");
        ssh_credential_delete(&c, "c1").unwrap();
        assert!(ssh_credential_get(&c, "c1").is_err());
        assert_eq!(servers_list(&c).unwrap()[0].ssh_credential_id, None);
    }

    #[test]
    fn migrates_old_servers_table() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE servers (id TEXT PRIMARY KEY, name TEXT NOT NULL, host TEXT NOT NULL, port INTEGER, \
             grp TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '[]', notes TEXT NOT NULL DEFAULT '', \
             sort_order INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL); \
             INSERT INTO servers (id, name, host, created_at) VALUES ('a', 'A', 'h', 1);",
        )
        .unwrap();
        init(&c).unwrap();
        init(&c).unwrap();
        assert_eq!(servers_list(&c).unwrap()[0].ssh_user, None);
    }

    #[test]
    fn settings_whitelist() {
        let c = mem();
        setting_set(&c, "theme", "dark").unwrap();
        assert!(setting_set(&c, "evil", "1").is_err());
        assert_eq!(settings_get(&c).unwrap()["theme"], "dark");
    }
}
