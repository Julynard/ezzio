//! Summaries of Claude Code session files (`projects/<project>/<id>.jsonl`).

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::transcript::clean_prompt;

const TITLE_MAX_CHARS: usize = 60;
pub const UNTITLED: &str = "Untitled session";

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

/// Work Claude started in the background (a command or a sub-agent) that has
/// not reported back yet.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct BackgroundTask {
    pub tool_use_id: String,
    /// The id Claude Code gave the running task (`b1`…), once its result came.
    #[serde(default)]
    pub task_id: Option<String>,
    /// `command` or `agent`.
    pub kind: String,
    pub description: String,
    pub started_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    /// How often each skill ran, whether Claude loaded it or the user typed it.
    pub skill_uses: crate::skills::SkillUses,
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
    /// Background tasks started and not yet reported finished, oldest first.
    pub background: Vec<BackgroundTask>,
    /// The skill Claude loaded in the current turn (since the last typed prompt).
    pub current_skill: Option<(String, DateTime<Utc>)>,
    /// Every skill loaded in the session, once each, in order.
    pub skills_used: Vec<String>,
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
    let mut background: Vec<BackgroundTask> = Vec::new();
    let mut current_skill: Option<(String, DateTime<Utc>)> = None;
    let mut skills_used: Vec<String> = Vec::new();
    let mut skill_uses = crate::skills::SkillUses::new();
    // Claude Code can write the same call twice: each counts once.
    let mut skill_calls: HashSet<String> = HashSet::new();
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
            "attachment" => {
                // A notice queued for Claude also says which task finished.
                if let Some(p) = rec.pointer("/attachment/prompt").and_then(Value::as_str) {
                    finish_background(&mut background, p);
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
                if kind == "user" && !sidechain {
                    if let Some(text) = message.and_then(prompt_text) {
                        // A typed "/name". Built-in commands (/clear) are counted
                        // too; they match no installed skill, so they never show.
                        if let Some(name) = crate::transcript::typed_command(&text) {
                            crate::skills::count_use(&mut skill_uses, name, timestamp(&rec));
                        }
                        finish_background(&mut background, &text);
                    }
                }
                if kind == "user" && !sidechain {
                    // The result of a background start carries the task's id.
                    if let Some(task) = rec.pointer("/toolUseResult/backgroundTaskId").and_then(Value::as_str) {
                        if let Some(Value::Array(blocks)) = message.and_then(|m| m.get("content")) {
                            for b in blocks {
                                let id = b.get("tool_use_id").and_then(Value::as_str);
                                if let Some(t) = background.iter_mut().find(|t| Some(t.tool_use_id.as_str()) == id) {
                                    t.task_id = Some(task.to_string());
                                }
                            }
                        }
                    }
                }
                if kind == "assistant" && !sidechain {
                    if let Some(Value::Array(blocks)) = message.and_then(|m| m.get("content")) {
                        for b in blocks {
                            if b.get("name").and_then(Value::as_str) == Some("Skill") {
                                if let Some(name) = b.pointer("/input/skill").and_then(Value::as_str) {
                                    if !skills_used.iter().any(|s| s == name) {
                                        skills_used.push(name.to_string());
                                    }
                                    let call = b.get("id").and_then(Value::as_str).unwrap_or("");
                                    if call.is_empty() || skill_calls.insert(call.to_string()) {
                                        crate::skills::count_use(&mut skill_uses, name, timestamp(&rec));
                                    }
                                    if let Some(at) = timestamp(&rec) {
                                        current_skill = Some((name.to_string(), at));
                                    }
                                }
                            }
                            // TaskStop ends a task by its id.
                            if b.get("name").and_then(Value::as_str) == Some("TaskStop") {
                                let input = b.get("input");
                                let stopped = input
                                    .and_then(|i| i.get("task_id").or_else(|| i.get("shell_id")))
                                    .and_then(Value::as_str);
                                if let Some(id) = stopped {
                                    background.retain(|t| t.task_id.as_deref() != Some(id));
                                }
                            }
                            let input = b.get("input");
                            let bg = input.and_then(|i| i.get("run_in_background")).and_then(Value::as_bool).unwrap_or(false);
                            if b.get("type").and_then(Value::as_str) != Some("tool_use") || !bg {
                                continue;
                            }
                            let name = b.get("name").and_then(Value::as_str).unwrap_or("");
                            let text = |k: &str| input.and_then(|i| i.get(k)).and_then(Value::as_str).unwrap_or("").to_string();
                            let description = Some(text("description")).filter(|d| !d.is_empty()).unwrap_or_else(|| text("command"));
                            background.push(BackgroundTask {
                                tool_use_id: b.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                                task_id: None,
                                kind: if name == "Agent" || name == "Task" { "agent" } else { "command" }.to_string(),
                                description,
                                started_at: timestamp(&rec),
                            });
                        }
                    }
                }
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
                            current_skill = None;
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
        background,
        current_skill,
        skills_used,
        skill_uses,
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
/// A task notification names the finished task by its tool call
/// (`<tool-use-id>`) and/or its task id (`<task-id>`).
fn finish_background(background: &mut Vec<BackgroundTask>, text: &str) {
    if !text.contains("<task-notification>") {
        return;
    }
    for (tag, by_task) in [("tool-use-id", false), ("task-id", true)] {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        let mut rest = text;
        while let Some(start) = rest.find(&open) {
            let after = &rest[start + open.len()..];
            let Some(end) = after.find(&close) else { break };
            let id = after[..end].trim();
            background.retain(|b| if by_task { b.task_id.as_deref() != Some(id) } else { b.tool_use_id != id });
            rest = &after[end..];
        }
    }
}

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

/// Background tasks end with Claude Code itself, without a notice. They are
/// shown while the session's Ezzio tab runs, or, for sessions Ezzio didn't
/// start, while the session was active in the last BACKGROUND_HOURS.
pub const BACKGROUND_HOURS: i64 = 12;

pub fn background_visible(last_activity: Option<DateTime<Utc>>, now: DateTime<Utc>, in_live_tab: bool, in_exited_tab: bool) -> bool {
    if in_live_tab {
        return true;
    }
    if in_exited_tab {
        return false;
    }
    last_activity.is_some_and(|t| now - t < chrono::Duration::hours(BACKGROUND_HOURS))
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
