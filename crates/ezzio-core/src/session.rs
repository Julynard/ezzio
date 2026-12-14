//! Summaries of Claude Code session files (`projects/<project>/<id>.jsonl`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::transcript::clean_prompt;

const TITLE_MAX_CHARS: usize = 60;
const UNTITLED: &str = "Untitled session";

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct UsageTotals {
    pub input: u64,
    pub output: u64,
    pub cache_creation: u64,
    pub cache_read: u64,
}

impl UsageTotals {
    fn add(&mut self, other: &UsageTotals) {
        self.input += other.input;
        self.output += other.output;
        self.cache_creation += other.cache_creation;
        self.cache_read += other.cache_read;
    }

    fn from_json(usage: &Value) -> Self {
        let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
        UsageTotals {
            input: n("input_tokens"),
            output: n("output_tokens"),
            cache_creation: n("cache_creation_input_tokens"),
            cache_read: n("cache_read_input_tokens"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    pub id: String,
    pub project_dir: String,
    pub cwd: Option<String>,
    pub title: String,
    pub title_is_ai: bool,
    pub org_ids: Vec<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub last_activity: Option<DateTime<Utc>>,
    pub prompts: u32,
    pub last_stop_reason: Option<String>,
    /// The last main-chain message is one Claude still has to answer: a
    /// prompt, a tool result, or a reply cut at a tool call or mid-stream.
    pub waiting_on_claude: bool,
    pub usage: UsageTotals,
    pub subagent_usage: UsageTotals,
}

/// Reads one session file. Lines that are not valid JSON (for example a
/// last line still being written) are skipped.
pub fn parse_session(path: &Path) -> Result<SessionSummary, CoreError> {
    let reader = BufReader::new(File::open(path)?);

    let mut ai_title: Option<String> = None;
    let mut first_prompt: Option<String> = None;
    let mut org_ids: Vec<String> = Vec::new();
    let mut cwd: Option<String> = None;
    let mut started_at: Option<DateTime<Utc>> = None;
    let mut last_activity: Option<DateTime<Utc>> = None;
    let mut prompts = 0u32;
    let mut last_stop_reason: Option<String> = None;
    let mut waiting_on_claude = false;
    let mut saw_message = false;
    // message id -> (usage of its last row, is sidechain)
    let mut usage_by_id: HashMap<String, (UsageTotals, bool)> = HashMap::new();

    for raw in reader.split(b'\n') {
        let raw = raw?;
        // A line cut mid-character (still being written) is not valid UTF-8: skip it.
        let Ok(line) = std::str::from_utf8(&raw) else { continue };
        let Ok(rec) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let kind = rec.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "ai-title" => {
                if let Some(t) = rec.get("aiTitle").and_then(Value::as_str) {
                    ai_title = Some(t.to_string());
                }
            }
            "session-owner" => {
                if let Some(org) = rec.get("organizationUuid").and_then(Value::as_str) {
                    if !org_ids.iter().any(|o| o == org) {
                        org_ids.push(org.to_string());
                    }
                }
            }
            "user" | "assistant" => {
                saw_message = true;
                if cwd.is_none() {
                    cwd = rec.get("cwd").and_then(Value::as_str).map(str::to_string);
                }
                if let Some(ts) = timestamp(&rec) {
                    started_at = Some(started_at.map_or(ts, |s| s.min(ts)));
                    last_activity = Some(last_activity.map_or(ts, |l| l.max(ts)));
                }
                let sidechain = rec.get("isSidechain").and_then(Value::as_bool).unwrap_or(false);
                let message = rec.get("message");
                if kind == "user" {
                    let meta = rec.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
                    if !sidechain && !meta {
                        if message.is_some_and(awaits_reply) {
                            waiting_on_claude = true;
                        } else if message
                            .and_then(prompt_text)
                            .is_some_and(|t| t.trim_start().starts_with(crate::events::INTERRUPT_MARKER))
                        {
                            // Esc: Claude stopped, nothing more is coming.
                            waiting_on_claude = false;
                        }
                    }
                    if !sidechain && !meta {
                        if let Some(text) = message.and_then(prompt_text).and_then(|t| clean_prompt(&t)) {
                            prompts += 1;
                            if first_prompt.is_none() {
                                first_prompt = Some(text);
                            }
                        }
                    }
                } else if let Some(msg) = message {
                    if !sidechain {
                        last_stop_reason = msg
                            .get("stop_reason")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        waiting_on_claude =
                            matches!(last_stop_reason.as_deref(), None | Some("tool_use"));
                    }
                    if let (Some(id), Some(usage)) =
                        (msg.get("id").and_then(Value::as_str), msg.get("usage"))
                    {
                        usage_by_id.insert(id.to_string(), (UsageTotals::from_json(usage), sidechain));
                    }
                }
            }
            _ => {}
        }
    }

    if !saw_message {
        return Err(CoreError::NotASession);
    }

    let mut usage = UsageTotals::default();
    let mut subagent_usage = UsageTotals::default();
    for (u, sidechain) in usage_by_id.values() {
        if *sidechain {
            subagent_usage.add(u);
        } else {
            usage.add(u);
        }
    }

    let (title, title_is_ai) = match (ai_title, first_prompt) {
        (Some(t), _) => (t, true),
        (None, Some(p)) => (short_title(&p), false),
        (None, None) => (UNTITLED.to_string(), false),
    };

    Ok(SessionSummary {
        id: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        project_dir: path
            .parent()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        cwd,
        title,
        title_is_ai,
        org_ids,
        started_at,
        last_activity,
        prompts,
        last_stop_reason,
        waiting_on_claude,
        usage,
        subagent_usage,
    })
}

fn timestamp(rec: &Value) -> Option<DateTime<Utc>> {
    rec.get("timestamp")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
}

/// The text of a user prompt, or None for tool results and other non-prompt content.
/// A user line Claude will answer: a tool result or a typed prompt. Local
/// slash commands (`/login`, `/usage`) and their output get no reply.
fn awaits_reply(message: &Value) -> bool {
    if let Some(Value::Array(blocks)) = message.get("content") {
        if blocks.iter().any(|b| b.get("type").and_then(Value::as_str) == Some("tool_result")) {
            return true;
        }
    }
    // Slash commands are typed prompts for the transcript, but local ones
    // (`/login`) get no reply, so only plain text counts as waiting here.
    match prompt_text(message) {
        Some(t) => {
            let trimmed = t.trim_start();
            !(trimmed.starts_with("<command-") || trimmed.starts_with("<local-command")) && clean_prompt(&t).is_some()
        }
        None => false,
    }
}

/// Running: Claude still owes a reply and the file changed recently. A session
/// killed mid-turn stops counting as running after this window.
pub const RUNNING_WINDOW_MINUTES: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Running,
    Done,
}

pub fn session_status(waiting: bool, last_activity: Option<DateTime<Utc>>, now: DateTime<Utc>) -> SessionStatus {
    match last_activity {
        Some(t) if waiting && now - t < chrono::Duration::minutes(RUNNING_WINDOW_MINUTES) => SessionStatus::Running,
        _ => SessionStatus::Done,
    }
}

pub(crate) fn prompt_text(message: &Value) -> Option<String> {
    match message.get("content")? {
        Value::String(s) => Some(s.clone()),
        Value::Array(blocks) => blocks
            .iter()
            .find(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .and_then(|b| b.get("text").and_then(Value::as_str))
            .map(str::to_string),
        _ => None,
    }
}

/// A title made from a prompt: whitespace collapsed, cut to 60 characters.
pub fn short_title(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= TITLE_MAX_CHARS {
        return collapsed;
    }
    let mut out: String = collapsed.chars().take(TITLE_MAX_CHARS - 1).collect();
    out.push('…');
    out
}
