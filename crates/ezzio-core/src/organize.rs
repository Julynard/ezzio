//! What the user decides about sessions, kept in Ezzio only: names, groups,
//! archive, pin and hide. Claude Code's files are never changed.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::error::CoreError;
use crate::index::Index;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS session_meta (
    session_id TEXT PRIMARY KEY,
    name TEXT,
    archived INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS groups (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS group_members (
    group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    session_id TEXT NOT NULL,
    PRIMARY KEY (group_id, session_id)
);
";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SessionMeta {
    pub name: Option<String>,
    pub archived: bool,
    pub pinned: bool,
    pub hidden: bool,
    pub group_ids: Vec<i64>,
}

/// A shell command that reopens a session in its folder. `config_dir` is the
/// Linux path of a config dir other than the default `~/.claude`, because
/// Claude Code only finds sessions in its own config dir.
pub fn resume_command(cwd: Option<&str>, id: &str, config_dir: Option<&str>) -> String {
    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let env = config_dir.map(|d| format!("CLAUDE_CONFIG_DIR={} ", q(d))).unwrap_or_default();
    let claude = format!("{env}claude --resume {id}");
    match cwd {
        Some(c) => format!("cd {} && {claude}", q(c)),
        None => claude,
    }
}

fn taken(e: rusqlite::Error, name: &str) -> CoreError {
    match e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            CoreError::Invalid(format!("A group named “{name}” already exists."))
        }
        other => other.into(),
    }
}

impl Index {
    fn ensure_meta(&self, id: &str) -> Result<(), CoreError> {
        self.conn.execute("INSERT OR IGNORE INTO session_meta (session_id) VALUES (?1)", params![id])?;
        Ok(())
    }

    fn set_flag(&self, column: &str, ids: &[String], on: bool) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute("INSERT OR IGNORE INTO session_meta (session_id) VALUES (?1)", params![id])?;
            tx.execute(&format!("UPDATE session_meta SET {column} = ?1 WHERE session_id = ?2"), params![on, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets or clears the user's name for a session; the name is searchable.
    pub fn rename(&self, id: &str, name: Option<&str>) -> Result<(), CoreError> {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        self.ensure_meta(id)?;
        self.conn.execute("UPDATE session_meta SET name = ?1 WHERE session_id = ?2", params![name, id])?;
        self.conn.execute("DELETE FROM search WHERE session_id = ?1 AND kind = 'name'", params![id])?;
        if let Some(n) = name {
            self.conn.execute("INSERT INTO search (session_id, kind, text) VALUES (?1, 'name', ?2)", params![id, n])?;
        }
        Ok(())
    }

    pub fn set_archived(&self, ids: &[String], on: bool) -> Result<(), CoreError> {
        self.set_flag("archived", ids, on)
    }

    pub fn set_pinned(&self, ids: &[String], on: bool) -> Result<(), CoreError> {
        self.set_flag("pinned", ids, on)
    }

    pub fn set_hidden(&self, ids: &[String], on: bool) -> Result<(), CoreError> {
        self.set_flag("hidden", ids, on)
    }

    pub fn create_group(&self, name: &str, color: &str) -> Result<i64, CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("A group needs a name.".into()));
        }
        self.conn
            .execute("INSERT INTO groups (name, color) VALUES (?1, ?2)", params![name, color])
            .map_err(|e| taken(e, name))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_group(&self, id: i64, name: &str) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("A group needs a name.".into()));
        }
        self.conn
            .execute("UPDATE groups SET name = ?1 WHERE id = ?2", params![name, id])
            .map_err(|e| taken(e, name))?;
        Ok(())
    }

    /// Deletes a group; its sessions stay.
    pub fn delete_group(&self, id: i64) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM group_members WHERE group_id = ?1", params![id])?;
        tx.execute("DELETE FROM file_groups WHERE group_id = ?1", params![id])?;
        tx.execute("DELETE FROM groups WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_to_group(&self, group: i64, ids: &[String]) -> Result<(), CoreError> {
        let exists: Option<i64> =
            self.conn.query_row("SELECT id FROM groups WHERE id = ?1", params![group], |r| r.get(0)).optional()?;
        if exists.is_none() {
            return Err(CoreError::Invalid("That group no longer exists.".into()));
        }
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute("INSERT OR IGNORE INTO group_members (group_id, session_id) VALUES (?1, ?2)", params![group, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_from_group(&self, group: i64, ids: &[String]) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute("DELETE FROM group_members WHERE group_id = ?1 AND session_id = ?2", params![group, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Groups in creation order, with how many sessions each holds.
    pub fn groups(&self) -> Result<Vec<Group>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT g.id, g.name, g.color, count(m.session_id) FROM groups g
             LEFT JOIN group_members m ON m.group_id = g.id GROUP BY g.id ORDER BY g.id",
        )?;
        let rows = stmt.query_map([], |r| Ok(Group { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, count: r.get(3)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Everything the user set, by session id.
    pub fn meta(&self) -> Result<HashMap<String, SessionMeta>, CoreError> {
        let mut out: HashMap<String, SessionMeta> = HashMap::new();
        let mut stmt = self.conn.prepare("SELECT session_id, name, archived, pinned, hidden FROM session_meta")?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                SessionMeta { name: r.get(1)?, archived: r.get(2)?, pinned: r.get(3)?, hidden: r.get(4)?, group_ids: Vec::new() },
            ))
        })? {
            let (id, m) = row?;
            out.insert(id, m);
        }
        let mut stmt = self.conn.prepare("SELECT session_id, group_id FROM group_members")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (id, g) = row?;
            out.entry(id).or_default().group_ids.push(g);
        }
        Ok(out)
    }

    /// Databases from before `deleted` existed get the column.
    pub(crate) fn migrate_meta(&self) -> Result<(), CoreError> {
        let has: bool = self
            .conn
            .prepare("SELECT 1 FROM pragma_table_info('session_meta') WHERE name = 'deleted'")?
            .exists([])?;
        if !has {
            self.conn.execute("ALTER TABLE session_meta ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0", [])?;
        }
        Ok(())
    }

    /// Removes sessions from Ezzio after their files went to the trash: rows,
    /// search text, archive copies and groups. They stay marked as deleted so
    /// history.jsonl prompts don't bring them back.
    pub fn forget(&self, ids: &[String]) -> Result<(), CoreError> {
        for id in ids {
            let mut stmt = self.conn.prepare("SELECT archive_path FROM sessions WHERE id = ?1")?;
            let copies: Vec<Option<String>> = stmt.query_map(params![id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for copy in copies.into_iter().flatten() {
                match std::fs::remove_file(&copy) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
            tx.execute("DELETE FROM search WHERE session_id = ?1", params![id])?;
            tx.execute("DELETE FROM group_members WHERE session_id = ?1", params![id])?;
            tx.execute("INSERT OR IGNORE INTO session_meta (session_id) VALUES (?1)", params![id])?;
            tx.execute("UPDATE session_meta SET deleted = 1, pinned = 0 WHERE session_id = ?1", params![id])?;
        }
        self.forget_secrets(ids)?;
        tx.commit()?;
        Ok(())
    }

    /// Start Claude Code with `--dangerously-skip-permissions` in new tabs.
    /// On by default (the author's choice); a switch in the header changes it.
    pub fn skip_permissions(&self) -> Result<bool, CoreError> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = 'skip_permissions'", [], |r| r.get(0))
            .optional()?;
        Ok(v.as_deref() != Some("0"))
    }

    pub fn set_skip_permissions(&self, on: bool) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES ('skip_permissions', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![if on { "1" } else { "0" }],
        )?;
        Ok(())
    }

    pub fn undelete(&self, id: &str) -> Result<(), CoreError> {
        self.conn.execute("UPDATE session_meta SET deleted = 0 WHERE session_id = ?1 AND deleted = 1", params![id])?;
        Ok(())
    }

    /// Sessions search must skip: hidden or deleted.
    pub(crate) fn hidden_ids(&self) -> Result<HashSet<String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT session_id FROM session_meta WHERE hidden = 1 OR deleted = 1")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
