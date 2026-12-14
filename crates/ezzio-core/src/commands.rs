//! Slash commands for the command list (Ctrl+/): Claude Code's own, then the
//! user's from `<config dir>/commands/**/*.md`.

use std::fs;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
    /// `built-in` or `yours`.
    pub source: String,
}

const BUILT_IN: &[(&str, &str)] = &[
    ("/usage", "Plan usage: 5-hour and weekly limits"),
    ("/compact", "Summarise the conversation to free up context"),
    ("/context", "Show what is using the context window"),
    ("/model", "Pick the model and effort"),
    ("/clear", "Start over with an empty conversation"),
    ("/rewind", "Go back to an earlier point in the conversation"),
    ("/resume", "Open another session"),
    ("/status", "Version, account and settings"),
    ("/cost", "Token use of this session"),
    ("/memory", "Edit CLAUDE.md memory files"),
    ("/agents", "Manage sub-agents"),
    ("/help", "All commands and shortcuts"),
];

fn description(text: &str) -> String {
    let mut lines = text.lines();
    let mut first = lines.next();
    if first.map(str::trim) == Some("---") {
        for line in lines.by_ref() {
            let l = line.trim();
            if l == "---" {
                break;
            }
            if let Some(d) = l.strip_prefix("description:") {
                return d.trim().trim_matches(['"', '\'']).to_string();
            }
        }
        first = lines.next();
    }
    std::iter::once(first.unwrap_or(""))
        .chain(lines)
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<SlashCommand>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            walk(&path, &format!("{prefix}{name}:"), out);
        } else if let Some(stem) = name.strip_suffix(".md") {
            out.push(SlashCommand {
                name: format!("/{prefix}{stem}"),
                description: fs::read_to_string(&path).map(|t| description(&t)).unwrap_or_default(),
                source: "yours".into(),
            });
        }
    }
}

pub fn list_commands(config_dir: &Path) -> Vec<SlashCommand> {
    let mut out: Vec<SlashCommand> = BUILT_IN
        .iter()
        .map(|(n, d)| SlashCommand { name: n.to_string(), description: d.to_string(), source: "built-in".into() })
        .collect();
    walk(&config_dir.join("commands"), "", &mut out);
    out
}
