//! Sessions that finished while the user wasn't looking, numbered oldest first.

use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnreadEntry {
    pub session_id: String,
    pub title: String,
    pub project: String,
    pub account_org: Option<String>,
    pub stopped_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NumberedUnread {
    pub n: u32,
    pub entry: UnreadEntry,
}

pub struct UnreadStore {
    conn: Connection,
}

impl UnreadStore {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(30))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS unread (
                session_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                project TEXT NOT NULL,
                account_org TEXT,
                stopped_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS offsets (
                path TEXT PRIMARY KEY,
                offset INTEGER NOT NULL
            );",
        )?;
        Ok(UnreadStore { conn })
    }

    /// Adds the session, or moves it to the newer stop time if already unread.
    pub fn mark_unread(&self, e: &UnreadEntry) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO unread (session_id, title, project, account_org, stopped_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(session_id) DO UPDATE SET
                title = excluded.title,
                project = excluded.project,
                account_org = excluded.account_org,
                stopped_at = excluded.stopped_at
             WHERE excluded.stopped_at > unread.stopped_at",
            params![e.session_id, e.title, e.project, e.account_org, e.stopped_at.to_rfc3339_opts(chrono::SecondsFormat::Micros, true)],
        )?;
        Ok(())
    }

    pub fn mark_read(&self, session_id: &str) -> Result<(), CoreError> {
        self.conn.execute("DELETE FROM unread WHERE session_id = ?1", [session_id])?;
        Ok(())
    }

    /// Where reading of an events file stopped last time (0 if never read).
    /// The saved read position in an events file, or None if never saved.
    pub fn get_offset(&self, path: &str) -> Result<Option<u64>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT offset FROM offsets WHERE path = ?1")?;
        let mut rows = stmt.query([path])?;
        Ok(match rows.next()? {
            Some(r) => Some(r.get::<_, i64>(0)? as u64),
            None => None,
        })
    }

    pub fn set_offset(&self, path: &str, offset: u64) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO offsets (path, offset) VALUES (?1, ?2)
             ON CONFLICT(path) DO UPDATE SET offset = excluded.offset",
            params![path, offset as i64],
        )?;
        Ok(())
    }

    pub fn clear_all(&self) -> Result<(), CoreError> {
        self.conn.execute("DELETE FROM unread", [])?;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<NumberedUnread>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT session_id, title, project, account_org, stopped_at
             FROM unread ORDER BY stopped_at ASC, session_id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let stopped: String = r.get(4)?;
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, stopped))
        })?;
        let mut out = Vec::new();
        for (i, row) in rows.enumerate() {
            let (session_id, title, project, account_org, stopped): (String, String, String, Option<String>, String) = row?;
            let stopped_at = DateTime::parse_from_rfc3339(&stopped)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_default();
            out.push(NumberedUnread {
                n: i as u32 + 1,
                entry: UnreadEntry { session_id, title, project, account_org, stopped_at },
            });
        }
        Ok(out)
    }
}
