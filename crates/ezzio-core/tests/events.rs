use std::fs;
use std::path::PathBuf;

use ezzio_core::events::{classify_stop, read_new_events, StopKind};

fn transcript(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transcripts").join(name)
}

const L1: &str = r#"{"ts":"2026-12-13T10:00:00Z","event":{"session_id":"s1","transcript_path":"/t/s1.jsonl","cwd":"/home/dev/app","hook_event_name":"Stop"}}"#;
const L2: &str = r#"{"ts":"2026-12-13T10:05:00Z","event":{"session_id":"s2","hook_event_name":"Stop"}}"#;

#[test]
fn reads_events_and_offset() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    fs::write(&path, format!("{L1}\n{L2}\n")).unwrap();
    let (events, offset) = read_new_events(&path, 0).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].session_id, "s1");
    assert_eq!(events[0].transcript_path.as_deref(), Some("/t/s1.jsonl"));
    assert_eq!(events[0].event_name, "Stop");
    assert_eq!(events[1].cwd, None);
    assert_eq!(offset, fs::metadata(&path).unwrap().len());
    let (again, same) = read_new_events(&path, offset).unwrap();
    assert!(again.is_empty());
    assert_eq!(same, offset);
}

const L3: &str = r#"{"ts":"2026-12-13T10:06:00Z","event":{"session_id":"s3","hook_event_name":"Stop","background_tasks":[{"type":"subagent","status":"running"},{"type":"subagent","status":"completed"}]}}"#;

#[test]
fn background_work_still_running_is_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    fs::write(&path, format!("{L1}\n{L3}\n")).unwrap();
    let (events, _) = read_new_events(&path, 0).unwrap();
    assert_eq!(events[0].background_running, 0);
    assert_eq!(events[1].background_running, 1);
}

#[test]
fn waits_for_incomplete_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    fs::write(&path, format!("{L1}\n{L2}")).unwrap();
    let (events, offset) = read_new_events(&path, 0).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(offset, (L1.len() + 1) as u64);
}

#[test]
fn truncated_file_resets_offset() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    fs::write(&path, format!("{L1}\n")).unwrap();
    let (events, _) = read_new_events(&path, 10_000).unwrap();
    assert_eq!(events.len(), 1);
}

#[test]
fn missing_file_is_no_events() {
    let dir = tempfile::tempdir().unwrap();
    let (events, offset) = read_new_events(&dir.path().join("none.jsonl"), 0).unwrap();
    assert!(events.is_empty());
    assert_eq!(offset, 0);
}

#[test]
fn classify_done() {
    assert_eq!(classify_stop(&transcript("done.jsonl")), StopKind::Done);
}

#[test]
fn classify_interrupted() {
    assert_eq!(classify_stop(&transcript("interrupted.jsonl")), StopKind::Interrupted);
    assert_eq!(classify_stop(&transcript("interrupted-tool.jsonl")), StopKind::Interrupted);
}

#[test]
fn classify_unknown_when_tool_use_last() {
    assert_eq!(classify_stop(&transcript("tool-use-last.jsonl")), StopKind::Unknown);
    assert_eq!(classify_stop(&transcript("missing.jsonl")), StopKind::Unknown);
}

#[test]
fn classify_reads_past_invalid_utf8_line() {
    assert_eq!(classify_stop(&transcript("done-after-bad-utf8.jsonl")), StopKind::Done);
}

#[test]
fn start_offset_is_end_of_file_when_none_saved() {
    use ezzio_core::events::start_offset;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    fs::write(&path, format!("{L1}\n{L2}\n")).unwrap();
    let len = fs::metadata(&path).unwrap().len();
    assert_eq!(start_offset(&path, None), len);
    assert_eq!(start_offset(&path, Some(7)), 7);
    assert_eq!(start_offset(&dir.path().join("missing.jsonl"), None), 0);
}
