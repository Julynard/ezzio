//! Clean transcripts: a session file turned into turns of readable items.
//! Injected context collapses into one card, tool calls become short cards,
//! and messages typed while Claude was working are marked as queued.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use flate2::read::GzDecoder;
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    Prompt { text: String, images: u32, at: Option<DateTime<Utc>> },
    Queued { text: String, at: Option<DateTime<Utc>> },
    Context { reminders: u32, hooks: u32, other: u32, labels: Vec<String> },
    Command { command: String, exit: Option<i32>, failed: bool },
    Edit { path: String, added: u32, removed: u32 },
    Tools { counts: Vec<(String, u32)> },
    Subagents { types: Vec<String> },
    Reply { text: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct Turn {
    pub prompt: Option<Item>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SubagentRun {
    pub agent_type: String,
    pub description: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TextKind {
    Prompt,
    Reply,
}

/// Opens a session file, or its gzipped archive copy (`.gz`).
pub fn open_lines(path: &Path) -> Result<Box<dyn BufRead>, CoreError> {
    let file = File::open(path)?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|e| e == "gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    Ok(Box::new(BufReader::new(reader)))
}

/// What a user text means. Claude Code stores slash commands, local command
/// output and background notices as user text too.
enum UserText {
    Prompt(String),
    Reminder,
    Other,
}

/// The command in a typed `/name` message, without its slash.
pub fn typed_command(text: &str) -> Option<&str> {
    let t = text.trim_start();
    if !t.starts_with("<command-name>") && !t.starts_with("<command-message>") {
        return None;
    }
    tag(t, "command-name").map(|n| n.trim_start_matches('/')).filter(|n| !n.is_empty())
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].trim())
}

fn classify(text: &str) -> UserText {
    let t = text.trim_start();
    if t.starts_with("<command-name>") || t.starts_with("<command-message>") {
        let name = tag(t, "command-name").map(str::to_string).or_else(|| tag(t, "command-message").map(|m| format!("/{m}")));
        let args = tag(t, "command-args").unwrap_or("");
        return match name {
            Some(n) if args.is_empty() => UserText::Prompt(n),
            Some(n) => UserText::Prompt(format!("{n} {args}")),
            None => UserText::Other,
        };
    }
    if t.starts_with("<system-reminder>") {
        return UserText::Reminder;
    }
    // Esc in Claude Code leaves "[Request interrupted by user…]" as user text.
    if t.starts_with("<local-command")
        || t.starts_with("<task-notification>")
        || t.starts_with("<bash-")
        || t.starts_with(crate::events::INTERRUPT_MARKER)
    {
        return UserText::Other;
    }
    UserText::Prompt(text.to_string())
}

/// The prompt a user line shows as, or None when it is not something the
/// person typed (context, command output, notices). Used for titles too.
pub fn clean_prompt(text: &str) -> Option<String> {
    match classify(text) {
        UserText::Prompt(p) if !p.trim().is_empty() => Some(p),
        _ => None,
    }
}

struct Builder {
    turns: Vec<Turn>,
    /// tool_use id -> (turn, item) of its Command or Edit card.
    pending: HashMap<String, (usize, usize)>,
}

impl Builder {
    fn current(&mut self) -> &mut Turn {
        if self.turns.is_empty() {
            self.turns.push(Turn::default());
        }
        self.turns.last_mut().expect("one turn")
    }

    fn push(&mut self, item: Item) -> (usize, usize) {
        let turn = self.current();
        turn.items.push(item);
        (self.turns.len() - 1, self.turns.last().map_or(0, |t| t.items.len() - 1))
    }

    fn context(&mut self, reminders: u32, hooks: u32, other: u32, label: Option<&str>) {
        let turn = self.current();
        if let Some(Item::Context { reminders: r, hooks: h, other: o, labels }) = turn.items.last_mut() {
            *r += reminders;
            *h += hooks;
            *o += other;
            if let Some(l) = label {
                if !labels.iter().any(|x| x == l) {
                    labels.push(l.to_string());
                }
            }
            return;
        }
        let labels = label.map(|l| vec![l.to_string()]).unwrap_or_default();
        turn.items.push(Item::Context { reminders, hooks, other, labels });
    }

    fn reply(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let turn = self.current();
        if let Some(Item::Reply { text: t }) = turn.items.last_mut() {
            t.push_str("\n\n");
            t.push_str(text);
        } else {
            turn.items.push(Item::Reply { text: text.to_string() });
        }
    }

    fn tool(&mut self, name: &str) {
        let turn = self.current();
        if let Some(Item::Tools { counts }) = turn.items.last_mut() {
            match counts.iter_mut().find(|(n, _)| n == name) {
                Some((_, c)) => *c += 1,
                None => counts.push((name.to_string(), 1)),
            }
            return;
        }
        turn.items.push(Item::Tools { counts: vec![(name.to_string(), 1)] });
    }

    fn subagent(&mut self, kind: &str) {
        let turn = self.current();
        if let Some(Item::Subagents { types }) = turn.items.last_mut() {
            types.push(kind.to_string());
            return;
        }
        turn.items.push(Item::Subagents { types: vec![kind.to_string()] });
    }

    fn item_mut(&mut self, at: (usize, usize)) -> Option<&mut Item> {
        self.turns.get_mut(at.0)?.items.get_mut(at.1)
    }
}

pub(crate) fn time(rec: &Value) -> Option<DateTime<Utc>> {
    rec.get("timestamp")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
}

fn result_text(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn exit_code(text: &str) -> Option<i32> {
    let rest = text.trim_start().strip_prefix("Exit code ")?;
    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

pub(crate) fn patch_counts(result: &Value) -> (u32, u32) {
    if result.get("type").and_then(Value::as_str) == Some("create") {
        let lines = result.get("content").and_then(Value::as_str).map_or(0, |c| c.lines().count());
        return (lines as u32, 0);
    }
    let (mut added, mut removed) = (0, 0);
    for hunk in result.get("structuredPatch").and_then(Value::as_array).into_iter().flatten() {
        for line in hunk.get("lines").and_then(Value::as_array).into_iter().flatten() {
            match line.as_str().and_then(|l| l.chars().next()) {
                Some('+') => added += 1,
                Some('-') => removed += 1,
                _ => {}
            }
        }
    }
    (added, removed)
}

pub(crate) fn is_human(origin: Option<&Value>) -> bool {
    origin.is_none_or(|o| o.get("kind").and_then(Value::as_str) == Some("human"))
}

pub fn read_transcript(path: &Path) -> Result<Vec<Turn>, CoreError> {
    read(path, false)
}

/// A sub-agent's own file: every line in it is marked as a side chain.
pub fn read_subagent(path: &Path) -> Result<Vec<Turn>, CoreError> {
    read(path, true)
}

fn read(path: &Path, sidechain: bool) -> Result<Vec<Turn>, CoreError> {
    let mut b = Builder { turns: Vec::new(), pending: HashMap::new() };
    for raw in open_lines(path)?.split(b'\n') {
        let raw = raw?;
        let Ok(rec) = serde_json::from_slice::<Value>(&raw) else { continue };
        if !sidechain && rec.get("isSidechain").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        match rec.get("type").and_then(Value::as_str).unwrap_or("") {
            "user" => user(&mut b, &rec),
            "assistant" => assistant(&mut b, &rec),
            "attachment" => attachment(&mut b, &rec),
            _ => {}
        }
    }
    Ok(b.turns)
}

fn user(b: &mut Builder, rec: &Value) {
    let Some(message) = rec.get("message") else { return };
    let meta = rec.get("isMeta").and_then(Value::as_bool).unwrap_or(false);
    if rec.get("isCompactSummary").and_then(Value::as_bool).unwrap_or(false) {
        return b.context(0, 0, 1, Some("Conversation compacted"));
    }
    if !is_human(rec.get("origin")) {
        return b.context(0, 0, 1, None);
    }
    let blocks: Vec<Value> = match message.get("content") {
        Some(Value::String(s)) => vec![serde_json::json!({"type": "text", "text": s})],
        Some(Value::Array(a)) => a.clone(),
        _ => return,
    };
    let mut prompt = Vec::new();
    let mut images = 0;
    for block in &blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let text = block.get("text").and_then(Value::as_str).unwrap_or("");
                match classify(text) {
                    UserText::Reminder => b.context(1, 0, 0, None),
                    UserText::Other => b.context(0, 0, 1, None),
                    UserText::Prompt(_) if meta => b.context(0, 0, 1, None),
                    UserText::Prompt(p) => prompt.push(p),
                }
            }
            Some("image") => images += 1,
            Some("tool_result") => tool_result(b, rec, block),
            _ => {}
        }
    }
    if !prompt.is_empty() || images > 0 {
        b.turns.push(Turn {
            prompt: Some(Item::Prompt { text: prompt.join("\n\n"), images, at: time(rec) }),
            items: Vec::new(),
        });
    }
}

fn tool_result(b: &mut Builder, rec: &Value, block: &Value) {
    let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else { return };
    let Some(at) = b.pending.remove(id) else { return };
    let is_error = block.get("is_error").and_then(Value::as_bool).unwrap_or(false);
    let text = result_text(block);
    let counts = rec.get("toolUseResult").map(patch_counts);
    match b.item_mut(at) {
        Some(Item::Command { exit, failed, .. }) => {
            *failed = is_error;
            *exit = if is_error { exit_code(&text) } else { Some(0) };
        }
        Some(Item::Edit { added, removed, .. }) => {
            if let Some((a, r)) = counts {
                *added = a;
                *removed = r;
            }
        }
        _ => {}
    }
}

fn assistant(b: &mut Builder, rec: &Value) {
    let Some(Value::Array(blocks)) = rec.get("message").and_then(|m| m.get("content")) else { return };
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => b.reply(block.get("text").and_then(Value::as_str).unwrap_or("")),
            Some("tool_use") => {
                let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                let id = block.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let input = block.get("input").cloned().unwrap_or(Value::Null);
                let text = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                match name {
                    "Bash" => {
                        let at = b.push(Item::Command { command: text("command"), exit: None, failed: false });
                        b.pending.insert(id, at);
                    }
                    "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
                        let path = if input.get("file_path").is_some() { text("file_path") } else { text("notebook_path") };
                        let at = b.push(Item::Edit { path, added: 0, removed: 0 });
                        b.pending.insert(id, at);
                    }
                    "Agent" | "Task" => b.subagent(&text("subagent_type")),
                    _ => b.tool(name),
                }
            }
            _ => {}
        }
    }
}

fn attachment(b: &mut Builder, rec: &Value) {
    let Some(a) = rec.get("attachment") else { return };
    match a.get("type").and_then(Value::as_str) {
        Some("queued_command") => {
            if !is_human(a.get("origin")) {
                return b.context(0, 0, 1, None);
            }
            let text = match a.get("prompt") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(|p| p.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => return,
            };
            let at = a.get("timestamp").and_then(Value::as_str).and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|t| t.with_timezone(&Utc)).or_else(|| time(rec));
            b.push(Item::Queued { text, at });
        }
        Some("hook_success") | Some("hook_additional_context") => {
            b.context(0, 1, 0, a.get("hookName").and_then(Value::as_str));
        }
        _ => {}
    }
}

/// Sub-agent runs saved next to a session: `<dir>/<id>/subagents/*.meta.json`.
pub fn subagent_runs(session_file: &Path) -> Vec<SubagentRun> {
    let (Some(dir), Some(stem)) = (session_file.parent(), session_file.file_stem()) else { return Vec::new() };
    let Ok(entries) = fs::read_dir(dir.join(stem).join("subagents")) else { return Vec::new() };
    let mut runs: Vec<SubagentRun> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let base = name.strip_suffix(".meta.json")?;
            let meta: Value = serde_json::from_slice(&fs::read(e.path()).ok()?).ok()?;
            Some(SubagentRun {
                agent_type: meta.get("agentType").and_then(Value::as_str).unwrap_or("agent").to_string(),
                description: meta.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                path: e.path().with_file_name(format!("{base}.jsonl")),
            })
        })
        .collect();
    runs.sort_by(|a, b| a.path.cmp(&b.path));
    runs
}

/// The text worth searching: prompts (typed and queued) and replies.
pub fn search_texts(turns: &[Turn]) -> Vec<(TextKind, String)> {
    let mut out = Vec::new();
    for turn in turns {
        for item in turn.prompt.iter().chain(turn.items.iter()) {
            match item {
                Item::Prompt { text, .. } | Item::Queued { text, .. } if !text.is_empty() => {
                    out.push((TextKind::Prompt, text.clone()))
                }
                Item::Reply { text } => out.push((TextKind::Reply, text.clone())),
                _ => {}
            }
        }
    }
    out
}
