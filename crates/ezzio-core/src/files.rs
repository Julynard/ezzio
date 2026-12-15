//! Files, photos & links (§5.6, §5.10): what each session holds besides its
//! text. Photos, documents and pastes are copied once each into the data
//! folder, so they outlive Claude Code's 30-day cleanup; files Claude edited
//! are only listed. Nothing in the user's projects is ever touched.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use base64::Engine;
use chrono::{DateTime, Duration, Local, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::CoreError;
use crate::index::Index;
use crate::vault::{Guard, Hits};
use crate::transcript::{clean_prompt, is_human, open_lines, patch_counts, time};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY,
    session_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    name TEXT NOT NULL,
    renamed TEXT,
    stored TEXT,
    origin TEXT,
    size INTEGER NOT NULL DEFAULT 0,
    added INTEGER NOT NULL DEFAULT 0,
    removed INTEGER NOT NULL DEFAULT 0,
    message TEXT NOT NULL DEFAULT '',
    at TEXT,
    text TEXT,
    deleted INTEGER NOT NULL DEFAULT 0,
    UNIQUE (session_id, kind, key)
);
CREATE TABLE IF NOT EXISTS file_groups (file_id INTEGER NOT NULL, group_id INTEGER NOT NULL, PRIMARY KEY (file_id, group_id));
CREATE TABLE IF NOT EXISTS links (
    session_id TEXT NOT NULL,
    url TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL,
    at TEXT,
    UNIQUE (session_id, url)
);
CREATE TABLE IF NOT EXISTS file_scans (path TEXT PRIMARY KEY, mtime_ms INTEGER NOT NULL, size INTEGER NOT NULL, scanned_at TEXT NOT NULL);
";

/// A session that keeps changing is read again at most this often.
const RESCAN: Duration = Duration::seconds(60);
/// Text kept for search, per file.
pub(crate) const TEXT_LIMIT: usize = 40_000;
/// Characters kept of the message a file came with.
pub(crate) const MESSAGE_LIMIT: usize = 400;

/// `photo`, `doc`, `paste` or `edited`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewFile {
    pub kind: &'static str,
    /// The content's hash, or the path of an edited file.
    pub key: String,
    pub name: String,
    /// What to save, and its extension. None for edited files.
    pub content: Option<(Vec<u8>, String)>,
    pub origin: Option<String>,
    pub added: u32,
    pub removed: u32,
    /// The message it came with. This and `text` are whole here; only the
    /// start of each is kept.
    pub message: String,
    pub at: Option<DateTime<Utc>>,
    /// Searchable text. None for photos until they are read (OCR).
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewLink {
    pub url: String,
    pub title: String,
    /// `you`, `claude` or `web`.
    pub source: &'static str,
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Extracted {
    pub files: Vec<NewFile>,
    pub links: Vec<NewLink>,
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn image_ext(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        _ => None,
    }
}

fn decode(block: &Value) -> Option<(Vec<u8>, &str)> {
    let source = block.get("source")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(source.get("data")?.as_str()?).ok()?;
    Some((bytes, source.get("media_type").and_then(Value::as_str).unwrap_or("")))
}

/// The typed text without Claude Code's `[Image #1]` and `[Pasted text #1 …]` marks.
fn without_marks(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('[') {
        let mark = ["[Image #", "[Pasted text #"].iter().any(|m| rest[i..].starts_with(m));
        match rest[i..].find(']').filter(|_| mark) {
            Some(end) => {
                out.push_str(&rest[..i]);
                rest = &rest[i + end + 1..];
            }
            None => {
                out.push_str(&rest[..=i]);
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    // "they sent "[Pasted text #1]"" leaves empty quotes behind.
    out.replace("\"\"", "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Everything in one session file (or its archive copy).
pub fn extract(path: &Path) -> Result<Extracted, CoreError> {
    let mut x = Reader::default();
    for raw in open_lines(path)?.split(b'\n') {
        let Ok(rec) = serde_json::from_slice::<Value>(&raw?) else { continue };
        if rec.get("isSidechain").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        match rec.get("type").and_then(Value::as_str).unwrap_or("") {
            "user" => x.user(&rec),
            "assistant" => x.assistant(&rec),
            "attachment" => x.attachment(&rec),
            _ => {}
        }
    }
    Ok(x.finish())
}

#[derive(Default)]
struct Reader {
    out: Extracted,
    seen: HashMap<(&'static str, String), usize>,
    links: HashMap<String, usize>,
    /// Photos of the last message, waiting for the line naming their files.
    last_photos: Vec<usize>,
    /// Edits not yet confirmed: tool call id → path.
    edits: HashMap<String, String>,
    edited: BTreeMap<String, NewFile>,
}

impl Reader {
    fn user(&mut self, rec: &Value) {
        let content = rec.pointer("/message/content");
        let meta = rec.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
        let at = time(rec);
        if let Some(blocks) = content.and_then(Value::as_array) {
            for b in blocks {
                if b.get("type").and_then(Value::as_str) == Some("tool_result") {
                    self.tool_result(rec, b, at);
                }
            }
        }
        if meta {
            return self.photo_sources(content);
        }
        if !is_human(rec.get("origin")) || rec.get("isCompactSummary").and_then(Value::as_bool).unwrap_or(false) {
            return;
        }
        match content {
            Some(Value::String(s)) => self.message(&[s.as_str()], &[], at),
            Some(Value::Array(blocks)) => self.blocks(blocks, at),
            _ => {}
        }
    }

    fn blocks(&mut self, blocks: &[Value], at: Option<DateTime<Utc>>) {
        let texts: Vec<&str> = blocks.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect();
        self.message(&texts, blocks, at);
    }

    /// One message from the person: its links, photos and documents.
    fn message(&mut self, texts: &[&str], blocks: &[Value], at: Option<DateTime<Utc>>) {
        let typed: Vec<String> = texts.iter().filter_map(|t| clean_prompt(t)).collect();
        for t in &typed {
            self.text_links(t, "you", at);
        }
        let message = without_marks(&typed.join(" "));
        let mut photos = Vec::new();
        for b in blocks {
            let kind = b.get("type").and_then(Value::as_str);
            let Some((bytes, mime)) = decode(b) else { continue };
            let key = hash(&bytes);
            let base = NewFile { key, message: message.clone(), at, ..Default::default() };
            match (kind, image_ext(mime)) {
                (Some("image"), Some(ext)) => {
                    let when = at.map(|t| t.with_timezone(&Local).format("%Y-%m-%d %H.%M").to_string()).unwrap_or_default();
                    let f = NewFile { kind: "photo", name: format!("Screenshot {when}.{ext}"), content: Some((bytes, ext.into())), ..base };
                    photos.push(self.add(f));
                }
                (Some("document"), _) => {
                    let title = b.get("title").and_then(Value::as_str).unwrap_or("Document.pdf");
                    let f = NewFile { kind: "doc", name: file_name(title).into(), content: Some((bytes, "pdf".into())), text: Some(String::new()), ..base };
                    self.add(f);
                }
                _ => {}
            }
        }
        if !photos.is_empty() {
            self.last_photos = photos;
        }
    }

    /// `[Image: source: /path/name.png]`, written right after a message with
    /// photos: a real file name is better than "Screenshot <time>".
    fn photo_sources(&mut self, content: Option<&Value>) {
        let text = match content {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(b)) => b.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
            _ => return,
        };
        let mut sources = text.split("[Image: source: ").skip(1).filter_map(|p| p.split(']').next());
        if !text.contains("[Image: source: ") {
            return;
        }
        for i in std::mem::take(&mut self.last_photos) {
            let Some(path) = sources.next() else { break };
            let f = &mut self.out.files[i];
            f.origin = Some(path.to_string());
            let name = file_name(path);
            let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
            // Clipboard tools name files by id ({EC9E…}, 17f2a21d4ff1); people don't.
            let id = stem.starts_with('{') || (stem.len() >= 12 && stem.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
            if !id && stem.parse::<u32>().is_err() && !stem.is_empty() {
                f.name = name.to_string();
            }
        }
    }

    fn assistant(&mut self, rec: &Value) {
        let at = time(rec);
        for b in rec.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
            let input = |k: &str| b.pointer(&format!("/input/{k}")).and_then(Value::as_str);
            match (b.get("type").and_then(Value::as_str), b.get("name").and_then(Value::as_str)) {
                (Some("text"), _) => self.text_links(b.get("text").and_then(Value::as_str).unwrap_or(""), "claude", at),
                (Some("tool_use"), Some("Edit" | "Write" | "MultiEdit" | "NotebookEdit")) => {
                    if let (Some(id), Some(path)) = (b.get("id").and_then(Value::as_str), input("file_path").or_else(|| input("notebook_path"))) {
                        self.edits.insert(id.to_string(), path.to_string());
                    }
                }
                (Some("tool_use"), Some("WebFetch")) => {
                    if let Some(url) = input("url") {
                        self.link(url, "", "web", at);
                    }
                }
                _ => {}
            }
        }
    }

    fn tool_result(&mut self, rec: &Value, block: &Value, at: Option<DateTime<Utc>>) {
        let result = rec.get("toolUseResult");
        let id = block.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
        if let Some(path) = self.edits.remove(id) {
            if block.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
                return;
            }
            let (added, removed) = result.map(patch_counts).unwrap_or_default();
            let f = self.edited.entry(path.clone()).or_insert_with(|| NewFile {
                kind: "edited",
                key: path.clone(),
                name: file_name(&path).to_string(),
                origin: Some(path),
                text: Some(String::new()),
                ..Default::default()
            });
            f.added += added;
            f.removed += removed;
            f.at = f.at.max(at);
        }
        // A web search lists its results.
        if result.and_then(|r| r.get("query")).is_some() {
            for r in result.and_then(|r| r.get("results")).and_then(Value::as_array).into_iter().flatten() {
                for hit in r.get("content").and_then(Value::as_array).into_iter().flatten() {
                    if let Some(url) = hit.get("url").and_then(Value::as_str) {
                        self.link(url, hit.get("title").and_then(Value::as_str).unwrap_or(""), "web", at);
                    }
                }
            }
        }
    }

    fn attachment(&mut self, rec: &Value) {
        let Some(a) = rec.get("attachment") else { return };
        let at = time(rec);
        match a.get("type").and_then(Value::as_str) {
            // Typed while Claude was working.
            Some("queued_command") if is_human(a.get("origin")) => match a.get("prompt") {
                Some(Value::String(s)) => self.message(&[s.as_str()], &[], at),
                Some(Value::Array(blocks)) => self.blocks(blocks, at),
                _ => {}
            },
            // A file the person named with @.
            Some("file") => {
                let path = a.get("filename").and_then(Value::as_str).unwrap_or("");
                let Some(text) = a.pointer("/content/file/content").and_then(Value::as_str) else { return };
                // Claude Code's own notes (memory files) come this way too.
                if path.contains("/.claude/") || path.contains("\\.claude\\") || text.is_empty() {
                    return;
                }
                let name = file_name(path);
                let ext = name.rsplit_once('.').map_or("txt", |(_, e)| e);
                let ext = if ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric()) { ext } else { "txt" };
                self.add(NewFile {
                    kind: "doc",
                    key: hash(text.as_bytes()),
                    name: name.into(),
                    content: Some((text.as_bytes().to_vec(), ext.to_lowercase())),
                    origin: Some(path.into()),
                    at,
                    text: Some(text.into()),
                    ..Default::default()
                });
            }
            _ => {}
        }
    }

    /// Adds a file once per session; the first message it came with stays.
    fn add(&mut self, f: NewFile) -> usize {
        let key = (f.kind, f.key.clone());
        if let Some(i) = self.seen.get(&key) {
            return *i;
        }
        self.out.files.push(f);
        self.seen.insert(key, self.out.files.len() - 1);
        self.out.files.len() - 1
    }

    fn text_links(&mut self, text: &str, source: &'static str, at: Option<DateTime<Utc>>) {
        for (url, title) in find_links(text) {
            self.link(&url, &title, source, at);
        }
    }

    fn link(&mut self, url: &str, title: &str, source: &'static str, at: Option<DateTime<Utc>>) {
        if !worth_keeping(url) {
            return;
        }
        let title = cut(title.trim(), 200);
        match self.links.get(url) {
            Some(i) => {
                let l = &mut self.out.links[*i];
                if l.title.is_empty() {
                    l.title = title;
                }
            }
            None => {
                self.out.links.push(NewLink { url: url.to_string(), title, source, at });
                self.links.insert(url.to_string(), self.out.links.len() - 1);
            }
        }
    }

    fn finish(mut self) -> Extracted {
        self.out.files.extend(self.edited.into_values());
        self.out
    }
}

/// Web addresses in a text, each with its Markdown title when it has one.
/// Code blocks are skipped: addresses there are code, not places to visit.
pub fn find_links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            continue;
        }
        let mut from = 0;
        while let Some(i) = line[from..].find("http") {
            let start = from + i;
            let rest = &line[start..];
            if !(rest.starts_with("http://") || rest.starts_with("https://")) {
                from = start + 4;
                continue;
            }
            let end = rest.find(|c: char| c.is_whitespace() || "<>\"'`|\\^{}…".contains(c)).unwrap_or(rest.len());
            let mut url = &rest[..end];
            // A closing bracket belongs to the text unless the address opens one.
            for (open, close) in [('(', ')'), ('[', ']')] {
                let mut depth = 0;
                if let Some((cut_at, _)) = url.char_indices().find(|(_, c)| {
                    depth += if *c == open { 1 } else if *c == close { -1 } else { 0 };
                    depth < 0
                }) {
                    url = &url[..cut_at];
                }
            }
            let url = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_', '~']);
            let title = line[..start]
                .strip_suffix("](")
                .and_then(|before| before.rfind('[').map(|o| before[o + 1..].to_string()))
                .filter(|t| !t.starts_with("http"))
                .unwrap_or_default();
            out.push((url.to_string(), title));
            from = start + url.len().max(4);
        }
    }
    out
}

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("")
}

/// Leaves out addresses that lead nowhere for a reader: this PC, test
/// domains, examples and XML names.
fn worth_keeping(url: &str) -> bool {
    let h = host(url).to_ascii_lowercase();
    let local = [".local", ".localhost", ".test", ".example", ".invalid", ".internal"];
    h.contains('.')
        && !h.ends_with('.')
        && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !h.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !local.iter().any(|l| h.ends_with(l))
        && !["example.com", "example.org", "www.example.com", "www.w3.org", "json-schema.org"].contains(&h.as_str())
}

/// Long pastes from one folder's prompt history, by session. Newer ones name
/// a file in `paste-cache/`; Claude Code removes those after a while.
pub fn extract_pastes(config_dir: &Path) -> Result<Vec<(String, NewFile)>, CoreError> {
    let mut out = Vec::new();
    for raw in open_lines(&config_dir.join("history.jsonl"))?.split(b'\n') {
        let Ok(rec) = serde_json::from_slice::<Value>(&raw?) else { continue };
        let (Some(session), Some(pastes)) = (rec.get("sessionId").and_then(Value::as_str), rec.get("pastedContents").and_then(Value::as_object)) else { continue };
        let at = rec.get("timestamp").and_then(Value::as_i64).and_then(DateTime::from_timestamp_millis);
        let message = without_marks(rec.get("display").and_then(Value::as_str).unwrap_or(""));
        for p in pastes.values() {
            if p.get("type").and_then(Value::as_str) != Some("text") {
                continue;
            }
            let text = match (p.get("content").and_then(Value::as_str), p.get("contentHash").and_then(Value::as_str)) {
                (Some(t), _) => t.to_string(),
                (None, Some(h)) if h.chars().all(|c| c.is_ascii_alphanumeric()) => {
                    match fs::read(config_dir.join("paste-cache").join(format!("{h}.txt"))) {
                        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                        Err(_) => continue,
                    }
                }
                _ => continue,
            };
            if text.trim().is_empty() {
                continue;
            }
            let lines = text.lines().count();
            out.push((
                session.to_string(),
                NewFile {
                    kind: "paste",
                    key: hash(text.as_bytes()),
                    name: format!("Pasted text · {lines} {}", if lines == 1 { "line" } else { "lines" }),
                    message: message.clone(),
                    at,
                    text: Some(text.clone()),
                    content: Some((text.into_bytes(), "txt".into())),
                    ..Default::default()
                },
            ));
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileRow {
    pub id: i64,
    pub session_id: String,
    pub kind: String,
    pub name: String,
    pub origin: Option<String>,
    pub size: i64,
    pub added: u32,
    pub removed: u32,
    pub message: String,
    pub at: Option<DateTime<Utc>>,
    pub group_ids: Vec<i64>,
    /// With a search: what matched, in words.
    pub why: Option<String>,
    /// Encrypted whole: only shown with the PIN.
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkRow {
    pub session_id: String,
    pub url: String,
    pub title: String,
    pub source: String,
    pub at: Option<DateTime<Utc>>,
}

/// The saved copies, inside the data folder.
pub fn store_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("attachments").join("files")
}

/// A saved copy's path, from its relative name.
pub(crate) fn stored_path(data_dir: &Path, stored: &str) -> PathBuf {
    stored.split('/').fold(store_dir(data_dir), |d, p| d.join(p))
}

/// Saves content once: `<aa>/<hash>.<ext>`. Returns that relative name.
fn store(data_dir: &Path, key: &str, bytes: &[u8], ext: &str) -> Result<String, CoreError> {
    let rel = format!("{}/{key}.{ext}", &key[..2]);
    let dir = store_dir(data_dir).join(&key[..2]);
    let path = dir.join(format!("{key}.{ext}"));
    if !path.exists() {
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("{key}.{ext}.tmp"));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &path)?;
    }
    Ok(rel)
}

fn when(at: Option<DateTime<Utc>>) -> Option<String> {
    at.map(|t| t.to_rfc3339())
}

fn parse(at: Option<String>) -> Option<DateTime<Utc>> {
    at.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|t| t.with_timezone(&Utc))
}

/// A piece of `text` around the first place `word` appears.
fn snippet(text: &str, word: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let low = flat.to_lowercase();
    let at = low.find(word).map_or(0, |b| low[..b].chars().count());
    let start = at.saturating_sub(30);
    let piece: String = flat.chars().skip(start).take(90).collect();
    let more = flat.chars().count() > start + 90;
    format!("“{}{}{}”", if start > 0 { "… " } else { "" }, piece.trim(), if more { " …" } else { "" })
}

impl Index {
    /// Adds what a session holds. A file already listed keeps the user's
    /// name; a deleted one stays deleted.
    pub fn save_files(&self, data_dir: &Path, session: &str, files: &[NewFile]) -> Result<(), CoreError> {
        let guard = self.guard()?;
        for f in files {
            let masked = match &guard {
                Some(g) => self.masked_file(g, session, f)?,
                None => None,
            };
            let f = masked.as_ref().unwrap_or(f);
            let gone: Option<bool> = self
                .conn
                .query_row("SELECT deleted FROM files WHERE session_id = ?1 AND kind = ?2 AND key = ?3", params![session, f.kind, f.key], |r| r.get(0))
                .optional()?;
            if gone == Some(true) {
                continue;
            }
            // Encrypted whole already: never saved in the open again.
            let sealed: Option<String> =
                self.conn.query_row("SELECT stored FROM files WHERE key = ?1 AND stored LIKE '%.sealed' LIMIT 1", params![f.key], |r| r.get(0)).optional()?;
            let stored = match (&f.content, sealed) {
                (Some(_), Some(s)) => Some(s),
                (Some((bytes, ext)), None) => Some(store(data_dir, &f.key, bytes, ext)?),
                (None, _) => None,
            };
            // The same photo in another session was read already.
            let known: Option<String> = match f.text {
                Some(_) => f.text.as_ref().map(|t| cut(t, TEXT_LIMIT)),
                None => self.conn.query_row("SELECT text FROM files WHERE key = ?1 AND text IS NOT NULL LIMIT 1", params![f.key], |r| r.get(0)).optional()?,
            };
            self.conn.execute(
                "INSERT INTO files (session_id, kind, key, name, stored, origin, size, added, removed, message, at, text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT (session_id, kind, key) DO UPDATE SET
                    name = excluded.name, origin = coalesce(excluded.origin, origin), added = excluded.added,
                    removed = excluded.removed, message = excluded.message, at = excluded.at, stored = coalesce(stored, excluded.stored)",
                params![session, f.kind, f.key, f.name, stored, f.origin, f.content.as_ref().map_or(0, |(b, _)| b.len() as i64), f.added, f.removed, cut(&f.message, MESSAGE_LIMIT), when(f.at), known],
            )?;
        }
        Ok(())
    }

    /// The file with its secrets taken out, or None when it has none.
    fn masked_file(&self, g: &Guard, session: &str, f: &NewFile) -> Result<Option<NewFile>, CoreError> {
        if f.kind == "edited" {
            return Ok(None);
        }
        let place = if f.kind == "paste" { "paste" } else { "doc" };
        let mut hits = Hits::default();
        let content = f.content.as_ref().filter(|_| f.kind != "photo").and_then(|(b, ext)| Some((g.mask(std::str::from_utf8(b).ok()?, place, &mut hits)?, b, ext)));
        let text = f.text.as_ref().and_then(|t| g.mask(t, place, &mut hits));
        let message = g.mask(&f.message, "prompt", &mut hits);
        let name = g.mask_cut(&f.name, "title", usize::MAX, &mut hits);
        self.save_hits(g, &hits, session, f.at)?;
        if content.is_none() && text.is_none() && message.is_none() && name.is_none() {
            return Ok(None);
        }
        let mut out = NewFile { text: text.or_else(|| f.text.clone()), message: message.unwrap_or_else(|| f.message.clone()), name: name.unwrap_or_else(|| f.name.clone()), ..f.clone() };
        if let Some((masked, bytes, ext)) = content {
            let key = g.file_key(bytes);
            // Known under its plain hash until now, perhaps as a deleted file.
            self.conn.execute("UPDATE OR IGNORE files SET key = ?4 WHERE session_id = ?1 AND kind = ?2 AND key = ?3 AND deleted = 1", params![session, f.kind, f.key, key])?;
            out.content = Some((masked.into_bytes(), ext.clone()));
            out.key = key;
        }
        Ok(Some(out))
    }

    pub fn save_links(&self, session: &str, links: &[NewLink]) -> Result<(), CoreError> {
        let guard = self.guard()?;
        for l in links {
            let mut masked = l.clone();
            if let Some(g) = &guard {
                let mut hits = Hits::default();
                let (url, title) = (g.mask(&l.url, "link", &mut hits), g.mask(&l.title, "link", &mut hits));
                self.save_hits(g, &hits, session, l.at)?;
                masked.url = url.unwrap_or(masked.url);
                masked.title = title.unwrap_or(masked.title);
            }
            let l = &masked;
            self.conn.execute(
                "INSERT INTO links (session_id, url, title, source, at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (session_id, url) DO UPDATE SET title = excluded.title, source = excluded.source, at = excluded.at",
                params![session, l.url, l.title, l.source, when(l.at)],
            )?;
        }
        Ok(())
    }

    fn scanned(&self, path: &str, mtime_ms: i64, size: i64, now: DateTime<Utc>) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO file_scans (path, mtime_ms, size, scanned_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (path) DO UPDATE SET mtime_ms = excluded.mtime_ms, size = excluded.size, scanned_at = excluded.scanned_at",
            params![path, mtime_ms, size, now.to_rfc3339()],
        )?;
        Ok(())
    }

    fn due(&self, path: &str, mtime_ms: i64, size: i64, now: DateTime<Utc>) -> Result<bool, CoreError> {
        let last: Option<(i64, i64, String)> = self
            .conn
            .query_row("SELECT mtime_ms, size, scanned_at FROM file_scans WHERE path = ?1", params![path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        Ok(match last {
            None => true,
            Some((m, s, _)) if m == mtime_ms && s == size => false,
            Some((_, _, at)) => parse(Some(at)).is_none_or(|t| now - t >= RESCAN),
        })
    }

    /// Reads up to `max` indexed sessions whose file changed since they were
    /// last read for files and links. Returns how many were read.
    pub fn scan_files(&self, data_dir: &Path, max: usize, now: DateTime<Utc>) -> Result<usize, CoreError> {
        let mut done = 0;
        for s in self.list()? {
            if done >= max {
                break;
            }
            // Not indexed again yet, or being changed right now.
            if s.stamp.mtime_ms < 0 || !self.due(&s.path, s.stamp.mtime_ms, s.stamp.size as i64, now)? {
                continue;
            }
            let file = match (&s.archive_path, s.from_archive) {
                (Some(a), true) => a.clone(),
                _ => s.path.clone(),
            };
            if let Ok(x) = extract(Path::new(&file)) {
                let tx = self.conn.unchecked_transaction()?;
                self.save_files(data_dir, &s.id, &x.files)?;
                self.save_links(&s.id, &x.links)?;
                tx.commit()?;
            }
            self.scanned(&s.path, s.stamp.mtime_ms, s.stamp.size as i64, now)?;
            done += 1;
        }
        Ok(done)
    }

    /// Reads a folder's prompt history for pastes when it changed.
    pub fn scan_pastes(&self, data_dir: &Path, config_dir: &Path, now: DateTime<Utc>) -> Result<bool, CoreError> {
        let history = config_dir.join("history.jsonl");
        let text = history.to_string_lossy().into_owned();
        // Stamped by the main scan, which reads the same file.
        let Some(st) = self.file_stamp(&text)? else { return Ok(false) };
        if !self.due(&text, st.mtime_ms, st.size as i64, now)? {
            return Ok(false);
        }
        let pastes = extract_pastes(config_dir)?;
        let tx = self.conn.unchecked_transaction()?;
        for (session, f) in &pastes {
            if !self.is_deleted(session)? {
                self.save_files(data_dir, session, std::slice::from_ref(f))?;
            }
        }
        tx.commit()?;
        self.scanned(&text, st.mtime_ms, st.size as i64, now)?;
        Ok(true)
    }

    /// A session the user deleted: nothing new is collected for it.
    fn is_deleted(&self, session: &str) -> Result<bool, CoreError> {
        Ok(self.conn.query_row("SELECT deleted FROM session_meta WHERE session_id = ?1", params![session], |r| r.get(0)).optional()?.unwrap_or(false))
    }

    /// Every file, newest first; with `query`, those where all its words
    /// appear in the name, the message or the text inside.
    pub fn files(&self, query: &str, session: Option<&str>) -> Result<Vec<FileRow>, CoreError> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
        let mut groups: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut stmt = self.conn.prepare("SELECT file_id, group_id FROM file_groups ORDER BY group_id")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (f, g) = row?;
            groups.entry(f).or_default().push(g);
        }
        // The text is only read when searching: it is most of the table.
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, kind, coalesce(renamed, name), origin, size, added, removed, message, at, CASE WHEN ?1 THEN coalesce(text, '') ELSE '' END, coalesce(stored, '') LIKE '%.sealed'
             FROM files WHERE deleted = 0 AND (kind = 'edited' OR stored IS NOT NULL) AND (?2 IS NULL OR session_id = ?2) ORDER BY at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![!words.is_empty(), session], |r| {
            Ok((
                FileRow {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    kind: r.get(2)?,
                    name: r.get(3)?,
                    origin: r.get(4)?,
                    size: r.get(5)?,
                    added: r.get(6)?,
                    removed: r.get(7)?,
                    message: r.get(8)?,
                    at: parse(r.get(9)?),
                    group_ids: Vec::new(),
                    why: None,
                    locked: r.get(11)?,
                },
                r.get::<_, String>(10)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (mut f, text) = row?;
            if let Some(first) = words.first() {
                let name = format!("{} {}", f.name, f.origin.as_deref().unwrap_or("")).to_lowercase();
                let (message, inside) = (f.message.to_lowercase(), text.to_lowercase());
                if !words.iter().all(|w| name.contains(w) || message.contains(w) || inside.contains(w)) {
                    continue;
                }
                f.why = Some(if name.contains(first) {
                    "File name".into()
                } else if inside.contains(first) {
                    let place = match f.kind.as_str() {
                        "photo" => "Text in photo",
                        "paste" => "In the pasted text",
                        _ => "In the document",
                    };
                    format!("{place}: {}", snippet(&text, first))
                } else {
                    format!("{}: {}", if f.kind == "paste" { "Pasted with" } else { "Sent with" }, snippet(&f.message, first))
                });
            }
            f.group_ids = groups.remove(&f.id).unwrap_or_default();
            out.push(f);
        }
        Ok(out)
    }

    pub fn links(&self, query: &str, session: Option<&str>) -> Result<Vec<LinkRow>, CoreError> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
        let mut stmt = self.conn.prepare("SELECT session_id, url, title, source, at FROM links WHERE ?1 IS NULL OR session_id = ?1 ORDER BY at DESC, rowid DESC")?;
        let rows = stmt.query_map(params![session], |r| {
            Ok(LinkRow { session_id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, source: r.get(3)?, at: parse(r.get(4)?) })
        })?;
        let mut out: Vec<LinkRow> = rows.collect::<Result<_, _>>()?;
        out.retain(|l| {
            let text = format!("{} {}", l.title, l.url).to_lowercase();
            words.iter().all(|w| text.contains(w))
        });
        Ok(out)
    }

    /// Where a file can be opened: Ezzio's saved copy, or for an edited file
    /// its path in the project (as Claude Code wrote it) and its session.
    pub fn file_place(&self, data_dir: &Path, id: i64) -> Result<FilePlace, CoreError> {
        self.conn
            .query_row("SELECT session_id, stored, origin, coalesce(renamed, name) FROM files WHERE id = ?1 AND deleted = 0", params![id], |r| {
                let stored: Option<String> = r.get(1)?;
                Ok(FilePlace {
                    session_id: r.get(0)?,
                    saved: stored.map(|s| stored_path(data_dir, &s)),
                    origin: r.get(2)?,
                    name: r.get(3)?,
                })
            })
            .optional()?
            .ok_or_else(|| CoreError::Invalid("That file is no longer in Ezzio.".into()))
    }

    /// Names Ezzio's entry; the saved copy keeps its content name.
    pub fn rename_file(&self, id: i64, name: &str) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("A file needs a name.".into()));
        }
        self.conn.execute("UPDATE files SET renamed = ?1 WHERE id = ?2", params![name, id])?;
        Ok(())
    }

    /// Takes files out of Ezzio and deletes saved copies nothing else uses.
    /// The entries stay, marked, so the next read doesn't bring them back.
    pub fn delete_files(&self, data_dir: &Path, ids: &[i64]) -> Result<(), CoreError> {
        let mut copies = Vec::new();
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            let stored: Option<Option<String>> = tx.query_row("SELECT stored FROM files WHERE id = ?1", params![id], |r| r.get(0)).optional()?;
            tx.execute("UPDATE files SET deleted = 1, text = '', message = '' WHERE id = ?1", params![id])?;
            tx.execute("DELETE FROM file_groups WHERE file_id = ?1", params![id])?;
            copies.extend(stored.flatten());
        }
        let mut unused = Vec::new();
        for c in copies {
            let used: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM files WHERE stored = ?1 AND deleted = 0)", params![c], |r| r.get(0))?;
            if !used {
                unused.push(c);
            }
        }
        tx.commit()?;
        for c in unused {
            match fs::remove_file(stored_path(data_dir, &c)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Saved copies (not edited files) added before `before`, with their size.
    pub fn files_before(&self, before: DateTime<Utc>) -> Result<(Vec<i64>, i64), CoreError> {
        let mut stmt = self.conn.prepare("SELECT id, size, at FROM files WHERE deleted = 0 AND stored IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<String>>(2)?)))?;
        let mut out = (Vec::new(), 0);
        for row in rows {
            let (id, size, at) = row?;
            if parse(at).is_some_and(|t| t < before) {
                out.0.push(id);
                out.1 += size;
            }
        }
        Ok(out)
    }

    /// Lists the same files under another session as well.
    pub fn attach_to_session(&self, ids: &[i64], session: &str, now: DateTime<Utc>) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute(
                "INSERT INTO files (session_id, kind, key, name, renamed, stored, origin, size, added, removed, message, at, text)
                 SELECT ?2, kind, key, name, renamed, stored, origin, size, added, removed, message, ?3, text FROM files WHERE id = ?1 AND deleted = 0
                 ON CONFLICT (session_id, kind, key) DO UPDATE SET deleted = 0, stored = excluded.stored, text = excluded.text, message = excluded.message",
                params![id, session, now.to_rfc3339()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// "+ Attach file": copies a file into Ezzio, listed under a session.
    pub fn attach_file(&self, data_dir: &Path, session: &str, path: &Path, now: DateTime<Utc>) -> Result<(), CoreError> {
        const MAX: u64 = 200 * 1024 * 1024;
        let size = fs::metadata(path)?.len();
        if size > MAX {
            return Err(CoreError::Invalid("That file is over 200 MB. Ezzio keeps smaller ones.".into()));
        }
        let bytes = fs::read(path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "File".into());
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).filter(|e| e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or_else(|| "bin".into());
        let photo = ["png", "jpg", "jpeg", "gif", "webp"].contains(&ext.as_str());
        let text = if photo { None } else { Some(std::str::from_utf8(&bytes).map(|t| cut(t, TEXT_LIMIT)).unwrap_or_default()) };
        let key = hash(&bytes);
        // Attaching again brings back one that was deleted.
        self.conn.execute("DELETE FROM files WHERE session_id = ?1 AND key = ?2 AND deleted = 1", params![session, key])?;
        let f = NewFile {
            kind: if photo { "photo" } else { "doc" },
            key,
            name,
            content: Some((bytes, if ext == "jpeg" { "jpg".into() } else { ext })),
            origin: Some(path.to_string_lossy().into_owned()),
            at: Some(now),
            text,
            ..Default::default()
        };
        self.save_files(data_dir, session, &[f])
    }

    pub fn add_files_to_group(&self, group: i64, ids: &[i64]) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute("INSERT OR IGNORE INTO file_groups (file_id, group_id) SELECT ?1, id FROM groups WHERE id = ?2", params![id, group])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The next photo whose text hasn't been read: its key and saved copy.
    pub fn next_unread_photo(&self, data_dir: &Path) -> Result<Option<(String, PathBuf)>, CoreError> {
        // Between a forgotten PIN and a new one, a photo with a secret
        // couldn't be encrypted: photos wait.
        if self.guard()?.is_some() && !self.vault_state()?.has_pin {
            return Ok(None);
        }
        Ok(self
            .conn
            .query_row("SELECT key, stored FROM files WHERE kind = 'photo' AND text IS NULL AND stored IS NOT NULL AND stored NOT LIKE '%.sealed' AND deleted = 0 ORDER BY at DESC LIMIT 1", [], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?
            .map(|(k, s)| (k, stored_path(data_dir, &s))))
    }

    /// Saves the text read from a photo, for every session that has it.
    /// One with a secret in it is encrypted whole.
    pub fn set_photo_text(&self, data_dir: &Path, key: &str, text: &str) -> Result<(), CoreError> {
        let mut hits = Hits::default();
        let guard = self.guard()?;
        let masked = guard.as_ref().and_then(|g| g.mask(text, "photo", &mut hits));
        if let (Some(g), false) = (&guard, hits.is_empty()) {
            let mut stmt = self.conn.prepare("SELECT id, session_id, at FROM files WHERE kind = 'photo' AND key = ?1 AND deleted = 0 AND stored IS NOT NULL")?;
            let rows: Vec<(i64, String, Option<String>)> = stmt.query_map(params![key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
            for (_, session, at) in &rows {
                self.save_hits(g, &hits, session, parse(at.clone()))?;
            }
            if let Some((id, ..)) = rows.first() {
                self.seal_file(data_dir, *id)?;
            }
        }
        self.conn.execute("UPDATE files SET text = ?2 WHERE kind = 'photo' AND key = ?1 AND deleted = 0", params![key, cut(masked.as_deref().unwrap_or(text), TEXT_LIMIT)])?;
        Ok(())
    }

    /// Files and links of sessions being deleted.
    pub fn file_ids_of(&self, sessions: &[String]) -> Result<Vec<i64>, CoreError> {
        let mut out = Vec::new();
        for s in sessions {
            let mut stmt = self.conn.prepare("SELECT id FROM files WHERE session_id = ?1 AND deleted = 0")?;
            for id in stmt.query_map(params![s], |r| r.get(0))? {
                out.push(id?);
            }
        }
        Ok(out)
    }

    pub fn delete_links_of(&self, sessions: &[String]) -> Result<(), CoreError> {
        for s in sessions {
            self.conn.execute("DELETE FROM links WHERE session_id = ?1", params![s])?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FilePlace {
    pub session_id: String,
    pub saved: Option<PathBuf>,
    pub origin: Option<String>,
    pub name: String,
}
