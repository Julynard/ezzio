//! Claude Code's `history.jsonl`: every prompt typed, kept after the
//! transcript itself is deleted. Lines: `display`, `pastedContents`,
//! `project` (the working folder), `sessionId`, `timestamp` (Unix ms).

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryPrompt {
    pub session_id: String,
    pub project: String,
    pub text: String,
    pub at: DateTime<Utc>,
}

/// Reads every prompt that names its session. Lines that are not valid JSON
/// or lack a session id or time are skipped.
pub fn read_history(path: &Path) -> Result<Vec<HistoryPrompt>, CoreError> {
    let mut out = Vec::new();
    for raw in BufReader::new(File::open(path)?).split(b'\n') {
        let raw = raw?;
        let Ok(rec) = serde_json::from_slice::<Value>(&raw) else { continue };
        let (Some(id), Some(ms)) = (
            rec.get("sessionId").and_then(Value::as_str),
            rec.get("timestamp").and_then(Value::as_i64),
        ) else {
            continue;
        };
        let Some(at) = DateTime::from_timestamp_millis(ms) else { continue };
        out.push(HistoryPrompt {
            session_id: id.to_string(),
            project: rec.get("project").and_then(Value::as_str).unwrap_or("").to_string(),
            text: rec.get("display").and_then(Value::as_str).unwrap_or("").to_string(),
            at,
        });
    }
    Ok(out)
}
