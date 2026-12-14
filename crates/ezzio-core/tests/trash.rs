use std::fs;
use std::path::{Path, PathBuf};

use chrono::{TimeZone, Utc};
use ezzio_core::history::HistoryPrompt;
use ezzio_core::index::Index;
use ezzio_core::scan::scan_dir;
use ezzio_core::session::SessionStatus;
use ezzio_core::sources::ConfigDir;
use ezzio_core::trash::{deletable, freedesktop_trash, move_to_trash, wsl_trash_home, TrashedTo};

#[test]
fn wsl_trash_home_parses_home_and_root() {
    let (home, linux) = wsl_trash_home(Path::new(r"\\wsl.localhost\Ubuntu\home\dev\.claude\projects\p\a.jsonl")).unwrap();
    assert_eq!(home, PathBuf::from(r"\\wsl.localhost\Ubuntu\home\dev"));
    assert_eq!(linux, "/home/dev/.claude/projects/p/a.jsonl");
    let (home, linux) = wsl_trash_home(Path::new(r"\\wsl$\Debian\root\.claude\projects\p\b.jsonl")).unwrap();
    assert_eq!(home, PathBuf::from(r"\\wsl$\Debian\root"));
    assert_eq!(linux, "/root/.claude/projects/p/b.jsonl");
}

#[test]
fn wsl_trash_home_none_outside_home() {
    assert!(wsl_trash_home(Path::new(r"\\wsl.localhost\Ubuntu\opt\claude\projects\p\a.jsonl")).is_none());
    assert!(wsl_trash_home(Path::new(r"C:\Users\dev\.claude\projects\p\a.jsonl")).is_none());
}

#[test]
fn freedesktop_trash_writes_info_and_moves_file() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let file = home.join(".claude/projects/p/a b.jsonl");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "data").unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 14, 9, 30, 0).unwrap();

    let moved = freedesktop_trash(&file, &home, "/home/u/.claude/projects/p/a b.jsonl", now).unwrap();
    assert_eq!(moved, home.join(".local/share/Trash/files/a b.jsonl"));
    assert!(!file.exists());
    assert_eq!(fs::read_to_string(&moved).unwrap(), "data");
    let info = fs::read_to_string(home.join(".local/share/Trash/info/a b.jsonl.trashinfo")).unwrap();
    assert!(info.starts_with("[Trash Info]\n"), "{info}");
    assert!(info.contains("Path=/home/u/.claude/projects/p/a%20b.jsonl\n"), "{info}");
    assert!(info.contains("DeletionDate=2026-12-1"), "{info}");
}

#[test]
fn freedesktop_trash_picks_free_name() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().to_path_buf();
    for _ in 0..2 {
        let f = home.join("a.jsonl");
        fs::write(&f, "x").unwrap();
        freedesktop_trash(&f, &home, "/home/u/a.jsonl", Utc::now()).unwrap();
    }
    assert!(home.join(".local/share/Trash/files/a.jsonl").exists());
    assert!(home.join(".local/share/Trash/files/a.jsonl.2").exists());
    assert!(home.join(".local/share/Trash/info/a.jsonl.2.trashinfo").exists());
}

#[test]
fn missing_file_is_already_gone() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(move_to_trash(&tmp.path().join("nope.jsonl"), Utc::now()).unwrap(), TrashedTo::AlreadyGone);
}

#[test]
fn delete_refuses_running() {
    assert!(!deletable(SessionStatus::Running));
    assert!(deletable(SessionStatus::Done));
}

fn scanned(tmp: &Path) -> (Index, ConfigDir, PathBuf) {
    let index = Index::open(&tmp.join("ezzio.db")).unwrap();
    let project = tmp.join("claude/projects/-home-dev-shop");
    fs::create_dir_all(&project).unwrap();
    fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transcripts/clean.jsonl"),
        project.join("clean.jsonl"),
    )
    .unwrap();
    let dir = ConfigDir { path: tmp.join("claude"), label: "t".into() };
    scan_dir(&index, &tmp.join("archive"), &dir, Utc::now()).unwrap();
    (index, dir, project.join("clean.jsonl"))
}

#[test]
fn forget_removes_archive_copy_and_search_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let (index, _dir, _file) = scanned(tmp.path());
    let archived = PathBuf::from(index.get("clean").unwrap().unwrap().archive_path.unwrap());
    assert!(archived.exists());
    index.forget(&["clean".to_string()]).unwrap();
    assert!(index.get("clean").unwrap().is_none());
    assert!(!archived.exists());
    assert!(index.search("order export", 5).unwrap().is_empty());
}

#[test]
fn delete_missing_file_still_removes_from_ezzio() {
    let tmp = tempfile::tempdir().unwrap();
    let (index, _dir, file) = scanned(tmp.path());
    fs::remove_file(&file).unwrap();
    assert_eq!(move_to_trash(&file, Utc::now()).unwrap(), TrashedTo::AlreadyGone);
    index.forget(&["clean".to_string()]).unwrap();
    assert!(index.list().unwrap().is_empty());
}

#[test]
fn deleted_session_prompts_stay_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let prompt = HistoryPrompt { session_id: "s1".into(), project: "/p".into(), text: "old work".into(), at: Utc::now() };
    index.replace_history("cfg", &[prompt]).unwrap();
    index.forget(&["s1".to_string()]).unwrap();
    assert!(index.prompts_only().unwrap().is_empty());
    assert!(index.search("old work", 5).unwrap().is_empty());
}

#[test]
fn restored_file_comes_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (index, dir, file) = scanned(tmp.path());
    let saved = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    index.forget(&["clean".to_string()]).unwrap();
    fs::write(&file, saved).unwrap();
    scan_dir(&index, &tmp.path().join("archive"), &dir, Utc::now()).unwrap();
    assert_eq!(index.list().unwrap().len(), 1);
    assert_eq!(index.search("order export", 5).unwrap().len(), 1);
}

#[test]
fn old_meta_table_gets_deleted_column() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ezzio.db");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "CREATE TABLE session_meta (session_id TEXT PRIMARY KEY, name TEXT,
             archived INTEGER NOT NULL DEFAULT 0, pinned INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0);
             INSERT INTO session_meta (session_id, name) VALUES ('s1', 'Kept name');",
        )
        .unwrap();
    let index = Index::open(&db).unwrap();
    index.forget(&["s2".to_string()]).unwrap();
    assert_eq!(index.meta().unwrap()["s1"].name.as_deref(), Some("Kept name"));
}
