//! Ezzio's own session index in `ezzio.db`: one row per session file seen,
//! plus a full-text `search` table. Claude Code's files are only ever read.

use std::collections::HashSet;
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::error::CoreError;

/// A file is re-indexed at most this often, so a busy running session isn't
/// re-parsed on every poll.
pub const REINDEX_SECS: i64 = 15;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileStamp {
    pub mtime_ms: i64,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IndexedSession {
    pub id: String,
    pub config_dir: String,
    pub path: String,
    pub archive_path: Option<String>,
    /// The original file is gone; the session now lives only in the archive.
    pub from_archive: bool,
    pub project: String,
    pub cwd: Option<String>,
    pub title: String,
    pub title_is_ai: bool,
    pub org_ids: Vec<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub last_activity: Option<DateTime<Utc>>,
    pub prompts: u32,
    pub waiting_on_claude: bool,
    pub stamp: FileStamp,
}

pub struct Index {
    pub(crate) conn: Connection,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    path TEXT PRIMARY KEY,
    id TEXT NOT NULL,
    config_dir TEXT NOT NULL,
    archive_path TEXT,
    from_archive INTEGER NOT NULL DEFAULT 0,
    project TEXT NOT NULL,
    cwd TEXT,
    title TEXT NOT NULL,
    title_is_ai INTEGER NOT NULL,
    org_ids TEXT NOT NULL,
    started_at TEXT,
    last_activity TEXT,
    prompts INTEGER NOT NULL,
    waiting INTEGER NOT NULL,
    mtime_ms INTEGER NOT NULL,
    size INTEGER NOT NULL,
    indexed_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_id ON sessions(id);
CREATE INDEX IF NOT EXISTS sessions_dir ON sessions(config_dir);
CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(
    session_id UNINDEXED, kind UNINDEXED, text, tokenize = 'trigram'
);
";

fn time_text(t: &Option<DateTime<Utc>>) -> Option<String> {
    t.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
}

fn parse_time(s: Option<String>) -> Option<DateTime<Utc>> {
    s.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|t| t.with_timezone(&Utc))
}

fn from_row(r: &Row) -> rusqlite::Result<IndexedSession> {
    let orgs: String = r.get("org_ids")?;
    Ok(IndexedSession {
        id: r.get("id")?,
        config_dir: r.get("config_dir")?,
        path: r.get("path")?,
        archive_path: r.get("archive_path")?,
        from_archive: r.get("from_archive")?,
        project: r.get("project")?,
        cwd: r.get("cwd")?,
        title: r.get("title")?,
        title_is_ai: r.get("title_is_ai")?,
        org_ids: serde_json::from_str(&orgs).unwrap_or_default(),
        started_at: parse_time(r.get("started_at")?),
        last_activity: parse_time(r.get("last_activity")?),
        prompts: r.get("prompts")?,
        waiting_on_claude: r.get("waiting")?,
        stamp: FileStamp { mtime_ms: r.get("mtime_ms")?, size: r.get::<_, i64>("size")? as u64 },
    })
}

impl Index {
    pub fn open(path: &Path) -> Result<Index, CoreError> {
        let conn = Connection::open(path)?;
        // WAL lets the UI read while the scanner writes from its own connection.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Index { conn })
    }

    pub fn needs_update(&self, path: &str, stamp: &FileStamp, now: DateTime<Utc>) -> Result<bool, CoreError> {
        let row: Option<(i64, i64, String, bool)> = self
            .conn
            .query_row(
                "SELECT mtime_ms, size, indexed_at, from_archive FROM sessions WHERE path = ?1",
                params![path],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((mtime, size, indexed_at, from_archive)) = row else { return Ok(true) };
        if from_archive {
            return Ok(true); // the file is back
        }
        if mtime == stamp.mtime_ms && size as u64 == stamp.size {
            return Ok(false);
        }
        let recent = parse_time(Some(indexed_at))
            .is_some_and(|t| now - t < chrono::Duration::seconds(REINDEX_SECS));
        Ok(!recent)
    }

    pub fn upsert_session(&self, s: &IndexedSession, now: DateTime<Utc>) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO sessions (path, id, config_dir, archive_path, from_archive, project, cwd, title,
                title_is_ai, org_ids, started_at, last_activity, prompts, waiting, mtime_ms, size, indexed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
             ON CONFLICT(path) DO UPDATE SET id = excluded.id, config_dir = excluded.config_dir,
                archive_path = excluded.archive_path, from_archive = excluded.from_archive,
                project = excluded.project, cwd = excluded.cwd, title = excluded.title,
                title_is_ai = excluded.title_is_ai, org_ids = excluded.org_ids,
                started_at = excluded.started_at, last_activity = excluded.last_activity,
                prompts = excluded.prompts, waiting = excluded.waiting, mtime_ms = excluded.mtime_ms,
                size = excluded.size, indexed_at = excluded.indexed_at",
            params![
                s.path,
                s.id,
                s.config_dir,
                s.archive_path,
                s.from_archive,
                s.project,
                s.cwd,
                s.title,
                s.title_is_ai,
                serde_json::to_string(&s.org_ids)?,
                time_text(&s.started_at),
                time_text(&s.last_activity),
                s.prompts,
                s.waiting_on_claude,
                s.stamp.mtime_ms,
                s.stamp.size as i64,
                time_text(&Some(now)),
            ],
        )?;
        Ok(())
    }

    /// Rows of `config_dir` whose file is no longer there: kept from the
    /// archive copy when there is one, otherwise dropped. Returns how many changed.
    pub fn mark_missing(&self, live_paths: &HashSet<String>, config_dir: &str) -> Result<u32, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT path, archive_path FROM sessions WHERE config_dir = ?1 AND from_archive = 0",
        )?;
        let rows: Vec<(String, Option<String>)> = stmt
            .query_map(params![config_dir], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut changed = 0;
        for (path, archive) in rows {
            if live_paths.contains(&path) {
                continue;
            }
            match archive.filter(|a| Path::new(a).exists()) {
                Some(_) => self.conn.execute("UPDATE sessions SET from_archive = 1 WHERE path = ?1", params![path])?,
                None => self.conn.execute("DELETE FROM sessions WHERE path = ?1", params![path])?,
            };
            changed += 1;
        }
        Ok(changed)
    }

    /// One row per session id: a live file wins over an archived copy, then
    /// the newest activity. Newest sessions first.
    pub fn list(&self) -> Result<Vec<IndexedSession>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM sessions ORDER BY id, from_archive ASC, last_activity DESC",
        )?;
        let all: Vec<IndexedSession> = stmt.query_map([], from_row)?.collect::<Result<_, _>>()?;
        let mut seen = HashSet::new();
        let mut out: Vec<IndexedSession> = all.into_iter().filter(|s| seen.insert(s.id.clone())).collect();
        out.sort_by(|a, b| b.last_activity.cmp(&a.last_activity));
        Ok(out)
    }
}
