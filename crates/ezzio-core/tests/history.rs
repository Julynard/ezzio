use std::path::PathBuf;

use chrono::{TimeZone, Utc};
use ezzio_core::history::read_history;
use ezzio_core::index::{FileStamp, Index, IndexedSession};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/history/history.jsonl")
}

#[test]
fn history_skips_malformed_lines() {
    let prompts = read_history(&fixture()).unwrap();
    // 5 lines: one is not JSON, one has no session id.
    assert_eq!(prompts.len(), 3);
}

#[test]
fn history_reads_ms_timestamps() {
    let prompts = read_history(&fixture()).unwrap();
    assert_eq!(prompts[0].session_id, "gone-1");
    assert_eq!(prompts[0].project, "/home/dev/shop-app");
    assert_eq!(prompts[0].text, "add a dark mode toggle to the settings page");
    assert_eq!(prompts[0].at, Utc.with_ymd_and_hms(2025, 12, 1, 10, 0, 0).unwrap());
}

fn kept(id: &str, from_archive: bool) -> IndexedSession {
    IndexedSession {
        id: id.into(),
        config_dir: "cfg".into(),
        path: format!("/p/{id}.jsonl"),
        archive_path: None,
        from_archive,
        project: "-home-dev-landing".into(),
        cwd: Some("/home/dev/landing".into()),
        title: "Release notes".into(),
        title_is_ai: true,
        org_ids: vec![],
        started_at: None,
        last_activity: None,
        prompts: 1,
        waiting_on_claude: false,
        background: vec![],
        current_skill: None,
        skills_used: vec![],
        skill_uses: Default::default(),
        stamp: FileStamp { mtime_ms: 1, size: 1 },
    }
}

#[test]
fn prompts_only_excludes_sessions_with_transcripts() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let mut prompts = read_history(&fixture()).unwrap();
    prompts.push(ezzio_core::history::HistoryPrompt {
        session_id: "archived-1".into(),
        project: "/home/dev/landing".into(),
        text: "old one".into(),
        at: Utc::now(),
    });
    index.replace_history("cfg", &prompts).unwrap();
    index.upsert_session(&kept("kept-1", false), Utc::now()).unwrap();
    index.upsert_session(&kept("archived-1", true), Utc::now()).unwrap();

    let only = index.prompts_only().unwrap();
    assert_eq!(only.len(), 1);
    let s = &only[0];
    assert_eq!(s.id, "gone-1");
    assert_eq!(s.title, "add a dark mode toggle to the settings page");
    assert_eq!(s.prompts, 2);
    assert_eq!(s.cwd.as_deref(), Some("/home/dev/shop-app"));
    assert_eq!(s.last_activity, Some(Utc.with_ymd_and_hms(2025, 12, 1, 10, 1, 0).unwrap()));
}

#[test]
fn history_prompts_for_one_session_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    index.replace_history("cfg", &read_history(&fixture()).unwrap()).unwrap();
    let texts: Vec<String> = index.history_prompts("gone-1").unwrap().into_iter().map(|p| p.text).collect();
    assert_eq!(texts, vec!["add a dark mode toggle to the settings page", "also persist it in local storage"]);
}

#[test]
fn same_prompt_from_two_config_dirs_shows_once() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let prompts = read_history(&fixture()).unwrap();
    index.replace_history("one", &prompts).unwrap();
    index.replace_history("two", &prompts).unwrap();
    assert_eq!(index.history_prompts("gone-1").unwrap().len(), 2);
    let only = index.prompts_only().unwrap();
    assert_eq!(only.iter().find(|s| s.id == "gone-1").unwrap().prompts, 2);
}

#[test]
fn recent_commands_newest_first_without_args_or_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let at = |m: i64| Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap() + chrono::Duration::minutes(m);
    let p = |text: &str, m: i64| ezzio_core::history::HistoryPrompt { session_id: "s".into(), project: "/p".into(), text: text.into(), at: at(m) };
    index
        .replace_history(
            "cfg",
            &[
                p("/compact", 1),
                p("/model opus", 2),
                p("fix the cart", 3),
                p("/mnt/c/Users/x/shot.png what is this", 4),
                p("/superpowers:brainstorming plan it", 5),
                p("/compact", 6),
                p("/clear", 7),
            ],
        )
        .unwrap();
    assert_eq!(index.recent_commands(6).unwrap(), vec!["/clear", "/compact", "/superpowers:brainstorming", "/model"]);
    assert_eq!(index.recent_commands(2).unwrap(), vec!["/clear", "/compact"]);
}
