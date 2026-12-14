//! What Ezzio's hook helper does for Claude Code on native Windows, where the
//! `sh` scripts used in WSL can't be counted on. Same files, same format:
//! one JSON line per stop in `<config dir>/ezzio/events.jsonl`, and the latest
//! status line JSON per session in `<config dir>/ezzio/statusline/`.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{json, Value};

/// The config folder Claude Code is running with: `CLAUDE_CONFIG_DIR` when
/// set, otherwise `<home>/.claude`.
pub fn config_dir(claude_config_dir: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    match claude_config_dir.filter(|d| !d.is_empty()) {
        Some(d) => Some(PathBuf::from(d)),
        None => home.map(|h| h.join(".claude")),
    }
}

/// The line the Stop hook appends for `input` (the hook's stdin). The reply
/// text is replaced by null, as in the `sh` hook: Ezzio does not need it.
pub fn stop_line(input: &str, now: DateTime<Utc>) -> String {
    let mut event = serde_json::from_str::<Value>(input.trim()).unwrap_or(Value::Null);
    if let Some(obj) = event.as_object_mut() {
        if obj.contains_key("last_assistant_message") {
            obj.insert("last_assistant_message".into(), Value::Null);
        }
    }
    json!({ "ts": now.format("%Y-%m-%dT%H:%M:%SZ").to_string(), "event": event }).to_string()
}

/// Appends the stop event to `<config dir>/ezzio/events.jsonl` in one write.
pub fn record_stop(config_dir: &Path, input: &str, now: DateTime<Utc>) -> io::Result<()> {
    let dir = config_dir.join("ezzio");
    fs::create_dir_all(&dir)?;
    let mut line = stop_line(input, now);
    line.push('\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("events.jsonl"))?
        .write_all(line.as_bytes())
}

/// Saves the status line JSON as `<config dir>/ezzio/statusline/<session id>.json`
/// (latest only). Input without a plain session id is ignored.
pub fn save_statusline(config_dir: &Path, input: &str) -> io::Result<()> {
    let Ok(v) = serde_json::from_str::<Value>(input.trim()) else { return Ok(()) };
    let Some(id) = v.get("session_id").and_then(Value::as_str) else { return Ok(()) };
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Ok(());
    }
    let dir = config_dir.join("ezzio").join("statusline");
    fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!(".{id}.json.tmp"));
    fs::write(&tmp, input)?;
    fs::rename(&tmp, dir.join(format!("{id}.json")))
}

/// Git Bash, found the way Claude Code finds it: `CLAUDE_CODE_GIT_BASH_PATH`,
/// then `bin\bash.exe` next to the `git.exe` on PATH, then the usual install.
pub fn git_bash(env_path: Option<OsString>, path_var: Option<OsString>, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if let Some(p) = env_path.filter(|p| !p.is_empty()).map(PathBuf::from) {
        if exists(&p) {
            return Some(p);
        }
    }
    if let Some(path_var) = path_var {
        for dir in std::env::split_paths(&path_var) {
            if exists(&dir.join("git.exe")) {
                // <Git>\cmd\git.exe or <Git>\bin\git.exe → <Git>\bin\bash.exe
                if let Some(root) = dir.parent() {
                    let bash = root.join("bin").join("bash.exe");
                    if exists(&bash) {
                        return Some(bash);
                    }
                }
            }
        }
    }
    let usual = PathBuf::from(r"C:\Program Files\Git\bin\bash.exe");
    exists(&usual).then_some(usual)
}
