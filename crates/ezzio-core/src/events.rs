//! Reading the events Ezzio's Stop hook appends, and deciding how a session stopped.

use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::session::prompt_text;

pub(crate) const INTERRUPT_MARKER: &str = "[Request interrupted by user";

#[derive(Debug, Clone, PartialEq)]
pub struct StopEvent {
    pub ts: DateTime<Utc>,
    pub session_id: String,
    pub transcript_path: Option<String>,
    pub cwd: Option<String>,
    pub event_name: String,
    /// Background tasks (such as sub-agents) still running when the main
    /// reply stopped. A stop with running work is not "done" yet.
    pub background_running: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum StopKind {
    Done,
    Interrupted,
    Unknown,
}

/// Where to start reading an events file: the saved offset, or, when none is
/// saved yet (first run, or a lost database), the current end of the file so
/// old stops are not replayed as alerts.
pub fn start_offset(path: &Path, saved: Option<u64>) -> u64 {
    saved.unwrap_or_else(|| std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

/// Events after `offset`, and the offset to use next time. An incomplete last
/// line is left for the next call. If the file is shorter than `offset`
/// (truncated or replaced), reading starts again from 0.
pub fn read_new_events(path: &Path, offset: u64) -> Result<(Vec<StopEvent>, u64), CoreError> {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((Vec::new(), 0)),
        Err(e) => return Err(e.into()),
    };
    let len = file.metadata()?.len();
    let start = if len < offset { 0 } else { offset };
    file.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;

    let complete = match buf.iter().rposition(|b| *b == b'\n') {
        Some(i) => i + 1,
        None => return Ok((Vec::new(), start)),
    };
    let events = String::from_utf8_lossy(&buf[..complete])
        .lines()
        .filter_map(parse_line)
        .collect();
    Ok((events, start + complete as u64))
}

fn parse_line(line: &str) -> Option<StopEvent> {
    let v: Value = serde_json::from_str(line).ok()?;
    let ts = v
        .get("ts")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())?
        .with_timezone(&Utc);
    let event = v.get("event")?;
    let text = |k: &str| event.get(k).and_then(Value::as_str).map(str::to_string);
    Some(StopEvent {
        ts,
        session_id: text("session_id")?,
        transcript_path: text("transcript_path"),
        cwd: text("cwd"),
        event_name: text("hook_event_name").unwrap_or_else(|| "Stop".into()),
        background_running: event
            .get("background_tasks")
            .and_then(Value::as_array)
            .map(|tasks| {
                tasks
                    .iter()
                    .filter(|t| t.get("status").and_then(Value::as_str) == Some("running"))
                    .count() as u32
            })
            .unwrap_or(0),
    })
}

/// Done when the last main-thread record is an assistant reply that ended its
/// turn; Interrupted when it is the user's interrupt marker; otherwise Unknown.
pub fn classify_stop(transcript: &Path) -> StopKind {
    let Ok(file) = File::open(transcript) else {
        return StopKind::Unknown;
    };
    let mut kind = StopKind::Unknown;
    for raw in BufReader::new(file).split(b'\n') {
        let Ok(raw) = raw else { break };
        let Ok(line) = std::str::from_utf8(&raw) else { continue };
        let Ok(rec) = serde_json::from_str::<Value>(line) else { continue };
        if rec.get("isSidechain").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(msg) = rec.get("message") else { continue };
        match rec.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                kind = if msg.get("stop_reason").and_then(Value::as_str) == Some("end_turn") {
                    StopKind::Done
                } else {
                    StopKind::Unknown
                };
            }
            Some("user") => {
                kind = match prompt_text(msg) {
                    Some(t) if t.starts_with(INTERRUPT_MARKER) => StopKind::Interrupted,
                    _ => StopKind::Unknown,
                };
            }
            _ => {}
        }
    }
    kind
}
