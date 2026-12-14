use std::fs;
use std::path::PathBuf;

use chrono::{TimeZone, Utc};
use ezzio_core::alerts::{badge_name, decide_alerts, overlay_name, process_events, record_alerts, Theme};
use ezzio_core::events::StopEvent;
use ezzio_core::unread::UnreadStore;

fn transcript(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/transcripts")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

fn stop(id: &str, file: &str, mm: u32, event: &str, background: u32) -> StopEvent {
    StopEvent {
        ts: Utc.with_ymd_and_hms(2026, 12, 13, 10, mm, 0).unwrap(),
        session_id: id.into(),
        transcript_path: Some(transcript(file)),
        cwd: Some("/home/dev/shop-app".into()),
        event_name: event.into(),
        background_running: background,
    }
}

fn store() -> (tempfile::TempDir, UnreadStore) {
    let d = tempfile::tempdir().unwrap();
    let s = UnreadStore::open(&d.path().join("ezzio.db")).unwrap();
    (d, s)
}

#[test]
fn badge_names() {
    assert_eq!(badge_name(0, Theme::Dark), "tray-idle-dark-taskbar-32.png");
    assert_eq!(badge_name(3, Theme::Light), "tray-unread-light-3-32.png");
    assert_eq!(badge_name(12, Theme::Dark), "tray-unread-dark-9plus-32.png");
}

#[test]
fn overlay_names() {
    assert_eq!(overlay_name(0, Theme::Dark), None);
    assert_eq!(overlay_name(3, Theme::Dark).as_deref(), Some("overlay-dark-3-32.png"));
    assert_eq!(overlay_name(12, Theme::Light).as_deref(), Some("overlay-light-9plus-32.png"));
}

#[test]
fn done_stop_alerts_with_title_and_number() {
    let (_d, s) = store();
    let alerts = process_events(&s, &[stop("A", "done.jsonl", 0, "Stop", 0)]).unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].n, 1);
    assert_eq!(alerts[0].entry.project, "shop-app");
    assert_eq!(s.list().unwrap().len(), 1);
}

#[test]
fn interrupted_running_and_subagent_stops_do_not_alert() {
    let (_d, s) = store();
    let events = [
        stop("A", "interrupted.jsonl", 0, "Stop", 0),
        stop("B", "done.jsonl", 1, "Stop", 1),
        stop("C", "done.jsonl", 2, "SubagentStop", 0),
        stop("D", "tool-use-last.jsonl", 3, "Stop", 0),
    ];
    assert!(process_events(&s, &events).unwrap().is_empty());
    assert!(s.list().unwrap().is_empty());
}

#[test]
fn offsets_survive_reopen() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("ezzio.db");
    UnreadStore::open(&db).unwrap().set_offset("/c/ezzio/events.jsonl", 512).unwrap();
    let again = UnreadStore::open(&db).unwrap();
    assert_eq!(again.get_offset("/c/ezzio/events.jsonl").unwrap(), Some(512));
    assert_eq!(again.get_offset("/other").unwrap(), None);
    fs::remove_file(db).ok();
}

#[test]
fn decide_needs_no_store_and_record_numbers_them() {
    let events = vec![stop("a", "done.jsonl", 1, "Stop", 0), stop("b", "interrupted.jsonl", 2, "Stop", 0)];
    let entries = decide_alerts(&events);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].session_id, "a");
    let (_d, s) = store();
    let alerts = record_alerts(&s, &entries).unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].n, 1);
}
