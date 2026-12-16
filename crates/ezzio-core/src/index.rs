//! Ezzio's own session index in `ezzio.db`: one row per session file seen,
//! plus a full-text `search` table. Claude Code's files are only ever read.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::error::CoreError;
use crate::history::HistoryPrompt;
use crate::session::short_title;

/// A file is re-indexed at most this often, so a busy running session isn't
/// re-parsed on every poll.
pub const REINDEX_SECS: i64 = 15;

const SCHEMA_VERSION: i64 = 6;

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
    /// Background tasks not yet reported finished (see session.rs).
    pub background: Vec<crate::session::BackgroundTask>,
    /// The skill loaded in the current turn, and every skill used.
    pub current_skill: Option<(String, DateTime<Utc>)>,
    pub skills_used: Vec<String>,
    pub skill_uses: crate::skills::SkillUses,
    pub stamp: FileStamp,
}

/// Search text kept per session, prompts and names first, then replies.
pub const SEARCH_CAP_BYTES: usize = 200 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub session_id: String,
    /// What matched: title, name, prompt, history or reply.
    pub kind: String,
    pub snippet: String,
}

/// FTS5 query for typo-tolerant search: every 3-character piece of every
/// word, quoted (so FTS syntax in the input is plain text) and OR-ed. A word
/// with a typo still shares most pieces with the right word, and bm25 ranks
/// sessions that share more pieces higher. None when no word has 3 characters.
pub fn fts_query(q: &str) -> Option<String> {
    let mut grams: Vec<String> = Vec::new();
    for word in q.to_lowercase().split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        for w in chars.windows(3) {
            let g: String = w.iter().collect();
            if !grams.contains(&g) {
                grams.push(g);
            }
        }
    }
    if grams.is_empty() {
        return None;
    }
    Some(grams.iter().map(|g| format!("\"{}\"", g.replace('"', "\"\""))).collect::<Vec<_>>().join(" OR "))
}

/// Share of a word's 3-character pieces a text must contain for the word to
/// count as found: a typo keeps most pieces; an unrelated word shares one or two.
const WORD_MATCH: f64 = 0.6;

fn word_grams(q: &str) -> Vec<Vec<String>> {
    q.to_lowercase()
        .split_whitespace()
        .map(|w| {
            let chars: Vec<char> = w.chars().collect();
            chars.windows(3).map(|g| g.iter().collect::<String>()).collect::<Vec<_>>()
        })
        .filter(|g| !g.is_empty())
        .collect()
}

fn word_found(grams: &[String], text_lower: &str) -> bool {
    let hit = grams.iter().filter(|g| text_lower.contains(g.as_str())).count();
    hit as f64 >= (grams.len() as f64 * WORD_MATCH).ceil().max(1.0)
}

fn kind_rank(kind: &str) -> u8 {
    match kind {
        "title" | "name" => 0,
        "prompt" | "history" => 1,
        _ => 2,
    }
}

fn cut(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub struct Index {
    pub(crate) conn: Connection,
    /// See [`Index::guard`].
    pub(crate) guard: std::cell::RefCell<Option<std::sync::Arc<crate::vault::Guard>>>,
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
    background TEXT NOT NULL DEFAULT '[]',
    skills TEXT NOT NULL DEFAULT '{}',
    mtime_ms INTEGER NOT NULL,
    size INTEGER NOT NULL,
    indexed_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_id ON sessions(id);
CREATE TABLE IF NOT EXISTS index_meta (key TEXT PRIMARY KEY, value INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS sessions_dir ON sessions(config_dir);
CREATE TABLE IF NOT EXISTS history_prompts (
    config_dir TEXT NOT NULL,
    session_id TEXT NOT NULL,
    project TEXT NOT NULL,
    text TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS history_session ON history_prompts(session_id);
CREATE TABLE IF NOT EXISTS file_stamps (
    path TEXT PRIMARY KEY,
    mtime_ms INTEGER NOT NULL,
    size INTEGER NOT NULL
);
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

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Skills {
    current: Option<(String, DateTime<Utc>)>,
    used: Vec<String>,
    #[serde(default)]
    uses: crate::skills::SkillUses,
}

fn from_row(r: &Row) -> rusqlite::Result<IndexedSession> {
    let orgs: String = r.get("org_ids")?;
    let sk: Skills = serde_json::from_str(&r.get::<_, String>("skills")?).unwrap_or_default();
    let skills = (sk.current, sk.used, sk.uses);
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
        background: serde_json::from_str(&r.get::<_, String>("background")?).unwrap_or_default(),
        current_skill: skills.0,
        skills_used: skills.1,
        skill_uses: skills.2,
        stamp: FileStamp { mtime_ms: r.get("mtime_ms")?, size: r.get::<_, i64>("size")? as u64 },
    })
}

impl Index {
    /// A consistent copy of the whole database (every table, the unread list
    /// too) written to `dest`, which must not exist yet.
    pub fn vacuum_into(&self, dest: &Path) -> Result<(), CoreError> {
        self.conn.execute("VACUUM INTO ?1", params![dest.to_string_lossy()])?;
        Ok(())
    }

    /// Points archived session copies under `old_root` at `new_root` (after
    /// the data folder moved). Returns how many sessions changed.
    pub fn rebase_archive(&self, old_root: &str, new_root: &str) -> Result<usize, CoreError> {
        Ok(self.conn.execute(
            "UPDATE sessions SET archive_path = ?2 || substr(archive_path, length(?1) + 1)
             WHERE substr(archive_path, 1, length(?1)) = ?1",
            params![old_root, new_root],
        )?)
    }

    pub fn open(path: &Path) -> Result<Index, CoreError> {
        let conn = Connection::open(path)?;
        // WAL lets the UI read while the scanner writes from its own connection.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // Long enough to wait out the rewrite after secrets were taken out.
        conn.busy_timeout(std::time::Duration::from_secs(30))?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(crate::organize::SCHEMA)?;
        conn.execute_batch(crate::usage::SCHEMA)?;
        conn.execute_batch(crate::accounts::SCHEMA)?;
        conn.execute_batch(crate::files::SCHEMA)?;
        conn.execute_batch(crate::vault::SCHEMA)?;
        conn.execute_batch(crate::trust::SCHEMA)?;
        conn.execute_batch(crate::projects::SCHEMA)?;
        let index = Index { conn, guard: Default::default() };
        index.migrate_meta()?;
        index.migrate()?;
        Ok(index)
    }

    /// Version 2 added search rows, 3 background tasks, 4 their task ids,
    /// 5 skills, 6 how often each ran: sessions
    /// indexed before are parsed again once.
    fn migrate(&self) -> Result<(), CoreError> {
        let version: i64 = self
            .conn
            .query_row("SELECT value FROM index_meta WHERE key = 'schema'", [], |r| r.get(0))
            .optional()?
            .unwrap_or(1);
        let has_bg: bool = self.conn.prepare("SELECT 1 FROM pragma_table_info('sessions') WHERE name = 'background'")?.exists([])?;
        if !has_bg {
            self.conn.execute("ALTER TABLE sessions ADD COLUMN background TEXT NOT NULL DEFAULT '[]'", [])?;
        }
        let has_skills: bool = self.conn.prepare("SELECT 1 FROM pragma_table_info('sessions') WHERE name = 'skills'")?.exists([])?;
        if !has_skills {
            self.conn.execute("ALTER TABLE sessions ADD COLUMN skills TEXT NOT NULL DEFAULT '{}'", [])?;
        }
        if version < SCHEMA_VERSION {
            self.conn.execute("UPDATE sessions SET mtime_ms = -1, indexed_at = '1970-01-01T00:00:00Z'", [])?;
            self.conn.execute(
                "INSERT INTO index_meta (key, value) VALUES ('schema', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![SCHEMA_VERSION],
            )?;
        }
        Ok(())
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
                title_is_ai, org_ids, started_at, last_activity, prompts, waiting, mtime_ms, size, indexed_at, background, skills)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
             ON CONFLICT(path) DO UPDATE SET id = excluded.id, config_dir = excluded.config_dir,
                archive_path = excluded.archive_path, from_archive = excluded.from_archive,
                project = excluded.project, cwd = excluded.cwd, title = excluded.title,
                title_is_ai = excluded.title_is_ai, org_ids = excluded.org_ids,
                started_at = excluded.started_at, last_activity = excluded.last_activity,
                prompts = excluded.prompts, waiting = excluded.waiting, mtime_ms = excluded.mtime_ms,
                size = excluded.size, indexed_at = excluded.indexed_at, background = excluded.background, skills = excluded.skills",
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
                serde_json::to_string(&s.background)?,
                serde_json::to_string(&Skills { current: s.current_skill.clone(), used: s.skills_used.clone(), uses: s.skill_uses.clone() })?,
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

    /// The row `list` would show for one session id.
    pub fn get(&self, id: &str) -> Result<Option<IndexedSession>, CoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT * FROM sessions WHERE id = ?1 ORDER BY from_archive ASC, last_activity DESC, path ASC LIMIT 1",
                params![id],
                from_row,
            )
            .optional()?)
    }

    /// Every file Ezzio has for a session id (one per config dir it was seen in).
    pub fn paths_for(&self, id: &str) -> Result<Vec<String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT path FROM sessions WHERE id = ?1 AND from_archive = 0 ORDER BY path")?;
        let rows = stmt.query_map(params![id], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One row per session id: a live file wins over an archived copy, then
    /// the newest activity. Newest sessions first.
    pub fn list(&self) -> Result<Vec<IndexedSession>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM sessions ORDER BY id, from_archive ASC, last_activity DESC, path ASC",
        )?;
        let all: Vec<IndexedSession> = stmt.query_map([], from_row)?.collect::<Result<_, _>>()?;
        let mut seen = HashSet::new();
        let mut out: Vec<IndexedSession> = all.into_iter().filter(|s| seen.insert(s.id.clone())).collect();
        out.sort_by(|a, b| b.last_activity.cmp(&a.last_activity));
        Ok(out)
    }

    /// Replaces every history prompt read from one config dir.
    pub fn replace_history(&self, config_dir: &str, prompts: &[HistoryPrompt]) -> Result<(), CoreError> {
        let guard = self.guard()?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM history_prompts WHERE config_dir = ?1", params![config_dir])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO history_prompts (config_dir, session_id, project, text, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for p in prompts {
                let mut hits = crate::vault::Hits::default();
                let masked = guard.as_ref().and_then(|g| g.mask(&p.text, "prompt", &mut hits));
                if let Some(g) = &guard {
                    self.save_hits(g, &hits, &p.session_id, Some(p.at))?;
                }
                stmt.execute(params![config_dir, p.session_id, p.project, masked.as_ref().unwrap_or(&p.text), time_text(&Some(p.at))])?;
            }
        }
        // History prompts are searchable too, so deleted sessions can be found.
        tx.execute("DELETE FROM search WHERE kind = 'history'", [])?;
        tx.execute(
            "INSERT INTO search (session_id, kind, text) SELECT DISTINCT session_id, 'history', text FROM history_prompts",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Sessions known only from history: their transcript is gone and Ezzio
    /// has no copy. The title is the first prompt, cut like a session title.
    pub fn prompts_only(&self) -> Result<Vec<IndexedSession>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT session_id, min(config_dir), min(project), count(DISTINCT at || text), min(at), max(at),
                    (SELECT text FROM history_prompts h2 WHERE h2.session_id = h.session_id ORDER BY at LIMIT 1)
             FROM history_prompts h
             WHERE session_id NOT IN (SELECT id FROM sessions)
               AND session_id NOT IN (SELECT session_id FROM session_meta WHERE deleted = 1)
             GROUP BY session_id
             ORDER BY max(at) DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let cwd: String = r.get(2)?;
            let first: String = r.get(6)?;
            Ok(IndexedSession {
                id: r.get(0)?,
                config_dir: r.get(1)?,
                path: String::new(),
                archive_path: None,
                from_archive: false,
                project: cwd.clone(),
                cwd: Some(cwd).filter(|c| !c.is_empty()),
                title: short_title(&first),
                title_is_ai: false,
                org_ids: Vec::new(),
                started_at: parse_time(r.get(4)?),
                last_activity: parse_time(r.get(5)?),
                prompts: r.get(3)?,
                waiting_on_claude: false,
                background: Vec::new(),
                current_skill: None,
                skills_used: Vec::new(),
                skill_uses: Default::default(),
                stamp: FileStamp { mtime_ms: 0, size: 0 },
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The slash commands typed most recently (from history.jsonl), newest
    /// first, each once, without their arguments. Pasted paths like
    /// `/mnt/c/...` are not commands.
    pub fn recent_commands(&self, limit: usize) -> Result<Vec<String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT text FROM history_prompts WHERE text LIKE '/%' ORDER BY at DESC LIMIT 2000")?;
        let texts: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut out: Vec<String> = Vec::new();
        for t in texts {
            let name = t.split_whitespace().next().unwrap_or("");
            let ok = name.len() > 1
                && name[1..].chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && name[1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':');
            if ok && !out.iter().any(|o| o == name) {
                out.push(name.to_string());
                if out.len() == limit {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// The history prompts of one session, oldest first.
    pub fn history_prompts(&self, session_id: &str) -> Result<Vec<HistoryPrompt>, CoreError> {
        let mut stmt = self.conn.prepare(
            // A shared projects/ folder means two config dirs can log the same prompt.
            "SELECT session_id, min(project), text, at FROM history_prompts WHERE session_id = ?1
             GROUP BY at, text ORDER BY at",
        )?;
        let rows = stmt.query_map(params![session_id], |r| {
            Ok(HistoryPrompt {
                session_id: r.get(0)?,
                project: r.get(1)?,
                text: r.get(2)?,
                at: parse_time(r.get(3)?).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stamp of a non-session file (such as `history.jsonl`) when last read.
    pub fn file_stamp(&self, path: &str) -> Result<Option<FileStamp>, CoreError> {
        Ok(self
            .conn
            .query_row("SELECT mtime_ms, size FROM file_stamps WHERE path = ?1", params![path], |r| {
                Ok(FileStamp { mtime_ms: r.get(0)?, size: r.get::<_, i64>(1)? as u64 })
            })
            .optional()?)
    }

    pub fn set_file_stamp(&self, path: &str, stamp: &FileStamp) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO file_stamps (path, mtime_ms, size) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET mtime_ms = excluded.mtime_ms, size = excluded.size",
            params![path, stamp.mtime_ms, stamp.size as i64],
        )?;
        Ok(())
    }

    /// Replaces the search rows of one session: (kind, text) pairs, capped at
    /// SEARCH_CAP_BYTES with titles and prompts kept before replies.
    pub fn replace_search(&self, session_id: &str, texts: &[(String, String)]) -> Result<(), CoreError> {
        let mut sorted: Vec<&(String, String)> = texts.iter().collect();
        sorted.sort_by_key(|(k, _)| kind_rank(k));
        let tx = self.conn.unchecked_transaction()?;
        // The user's name and history rows are kept; they don't come from the transcript.
        tx.execute(
            "DELETE FROM search WHERE session_id = ?1 AND kind NOT IN ('history', 'name')",
            params![session_id],
        )?;
        {
            let mut stmt = tx.prepare("INSERT INTO search (session_id, kind, text) VALUES (?1, ?2, ?3)")?;
            let mut left = SEARCH_CAP_BYTES;
            for (kind, text) in sorted {
                if left == 0 {
                    break;
                }
                let t = cut(text, left);
                if t.trim().is_empty() {
                    continue;
                }
                stmt.execute(params![session_id, kind, t])?;
                left -= t.len();
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Sessions matching `q`, best first, one hit per session.
    pub fn search(&self, q: &str, limit: usize) -> Result<Vec<SearchHit>, CoreError> {
        let mut hits = Vec::new();
        // Hidden sessions never show in search.
        let mut seen = self.hidden_ids()?;
        let mut push = |h: SearchHit, hits: &mut Vec<SearchHit>| {
            if hits.len() < limit && seen.insert(h.session_id.clone()) {
                hits.push(h);
            }
        };
        match fts_query(q) {
            Some(fts) => {
                // FTS finds rows sharing any piece, best first; a session is a
                // hit once every word of the query is found in one of its rows.
                let words = word_grams(q);
                let mut stmt = self.conn.prepare(
                    "SELECT session_id, kind, snippet(search, 2, '', '', '…', 12), text FROM search
                     WHERE search MATCH ?1 ORDER BY bm25(search) LIMIT 5000",
                )?;
                let rows = stmt.query_map(params![fts], |r| {
                    Ok((
                        SearchHit { session_id: r.get(0)?, kind: r.get(1)?, snippet: r.get(2)? },
                        r.get::<_, String>(3)?,
                    ))
                })?;
                let mut found: HashMap<String, (Vec<bool>, Option<SearchHit>)> = HashMap::new();
                for row in rows {
                    let (hit, text) = row?;
                    let lower = text.to_lowercase();
                    let entry = found.entry(hit.session_id.clone()).or_insert_with(|| (vec![false; words.len()], None));
                    let mut any = false;
                    for (i, w) in words.iter().enumerate() {
                        if word_found(w, &lower) {
                            entry.0[i] = true;
                            any = true;
                        }
                    }
                    if any && entry.1.is_none() {
                        entry.1 = Some(hit.clone());
                    }
                    if entry.0.iter().all(|f| *f) {
                        if let Some(h) = entry.1.clone() {
                            push(h, &mut hits);
                        }
                    }
                }
            }
            None => {
                // Under 3 characters: titles and names starting with it, or with a word starting with it.
                let q = q.trim().to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                if q.is_empty() {
                    return Ok(hits);
                }
                let mut stmt = self.conn.prepare(
                    "SELECT session_id, kind, text FROM search WHERE kind IN ('title', 'name')
                     AND (lower(text) LIKE ?1 ESCAPE '\\' OR lower(text) LIKE ?2 ESCAPE '\\') LIMIT 2000",
                )?;
                let rows = stmt.query_map(params![format!("{q}%"), format!("% {q}%")], |r| {
                    Ok(SearchHit { session_id: r.get(0)?, kind: r.get(1)?, snippet: r.get(2)? })
                })?;
                for h in rows {
                    push(h?, &mut hits);
                }
            }
        }
        Ok(hits)
    }
}
