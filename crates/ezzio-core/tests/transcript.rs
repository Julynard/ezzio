use std::fs;
use std::io::Write;
use std::path::PathBuf;

use ezzio_core::transcript::{read_transcript, search_texts, subagent_runs, Item, TextKind, Turn};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transcripts/clean.jsonl")
}

fn turns() -> Vec<Turn> {
    read_transcript(&fixture()).unwrap()
}

fn kinds(items: &[Item]) -> Vec<&'static str> {
    items
        .iter()
        .map(|i| match i {
            Item::Prompt { .. } => "prompt",
            Item::Queued { .. } => "queued",
            Item::Context { .. } => "context",
            Item::Command { .. } => "command",
            Item::Edit { .. } => "edit",
            Item::Tools { .. } => "tools",
            Item::Subagents { .. } => "subagents",
            Item::Reply { .. } => "reply",
        })
        .collect()
}

#[test]
fn prompt_and_reply_make_one_turn() {
    let t = turns();
    assert_eq!(t.len(), 2);
    match &t[0].prompt {
        Some(Item::Prompt { text, images, .. }) => {
            assert_eq!(text, "fix the order export");
            assert_eq!(*images, 1);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        kinds(&t[0].items),
        vec!["context", "reply", "command", "queued", "command", "edit", "edit", "tools", "subagents", "context", "reply"]
    );
}

#[test]
fn queued_human_message_is_queued_item() {
    assert!(turns()[0]
        .items
        .iter()
        .any(|i| matches!(i, Item::Queued { text, .. } if text == "also check the order page")));
}

#[test]
fn task_notification_is_context_not_prompt() {
    let t = turns();
    assert!(matches!(t[0].items[9], Item::Context { other: 2, .. }));
    assert_eq!(t.len(), 2, "no turn starts at a task notification");
}

#[test]
fn reminders_and_hooks_collapse_into_one_context() {
    match &turns()[0].items[0] {
        Item::Context { reminders, hooks, labels, .. } => {
            assert_eq!((*reminders, *hooks), (1, 1));
            assert_eq!(labels, &vec!["SessionStart:startup".to_string()]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn bash_exit_code_from_error_text() {
    match &turns()[0].items[2] {
        Item::Command { command, exit, failed } => {
            assert_eq!(command, "npm test");
            assert_eq!(*exit, Some(2));
            assert!(*failed);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn bash_success_is_exit_zero() {
    assert!(matches!(&turns()[0].items[4], Item::Command { exit: Some(0), failed: false, .. }));
}

#[test]
fn edit_counts_added_and_removed() {
    match &turns()[0].items[5] {
        Item::Edit { path, added, removed } => {
            assert_eq!(path, "/home/dev/shop/src/export.ts");
            assert_eq!((*added, *removed), (2, 1));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn write_create_counts_all_lines_added() {
    assert!(matches!(&turns()[0].items[6], Item::Edit { added: 3, removed: 0, .. }));
}

#[test]
fn other_tools_are_counted_together() {
    match &turns()[0].items[7] {
        Item::Tools { counts } => assert_eq!(counts, &vec![("Read".to_string(), 1), ("Grep".to_string(), 1)]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn slash_command_prompt_shows_as_command() {
    match &turns()[1].prompt {
        Some(Item::Prompt { text, .. }) => assert_eq!(text, "/review src"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn subagent_runs_read_meta_json() {
    let runs = subagent_runs(&fixture());
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].agent_type, "Explore");
    assert_eq!(runs[0].description, "look around the export code");
    assert!(runs[0].path.ends_with("clean/subagents/agent-a1.jsonl"));
}

#[test]
fn search_texts_has_prompts_and_replies_only() {
    let texts = search_texts(&turns());
    let prompts: Vec<&str> = texts.iter().filter(|(k, _)| *k == TextKind::Prompt).map(|(_, t)| t.as_str()).collect();
    let replies: Vec<&str> = texts.iter().filter(|(k, _)| *k == TextKind::Reply).map(|(_, t)| t.as_str()).collect();
    assert_eq!(prompts, vec!["fix the order export", "also check the order page", "/review src"]);
    assert_eq!(replies, vec!["Looking.", "Fixed the export.", "Looks good."]);
}

#[test]
fn reads_gzipped_archive_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let gz = tmp.path().join("clean.jsonl.gz");
    let mut enc = flate2::write::GzEncoder::new(fs::File::create(&gz).unwrap(), flate2::Compression::fast());
    enc.write_all(&fs::read(fixture()).unwrap()).unwrap();
    enc.finish().unwrap();
    assert_eq!(read_transcript(&gz).unwrap().len(), 2);
}

#[test]
fn subagent_transcript_keeps_sidechain_lines() {
    let run = &subagent_runs(&fixture())[0];
    let turns = ezzio_core::transcript::read_subagent(&run.path).unwrap();
    assert_eq!(turns.len(), 1);
    assert!(matches!(&turns[0].prompt, Some(Item::Prompt { text, .. }) if text == "look"));
}

#[test]
fn interrupt_marker_is_context_not_a_prompt() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sessions/interrupted.jsonl");
    let t = read_transcript(&path).unwrap();
    assert_eq!(t.len(), 1);
    assert!(matches!(t[0].items.last(), Some(Item::Context { other: 1, .. })));
}
