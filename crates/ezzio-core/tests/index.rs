use chrono::{Duration, TimeZone, Utc};
use ezzio_core::index::{FileStamp, Index, IndexedSession};

fn session(id: &str, path: &str, stamp: FileStamp) -> IndexedSession {
    IndexedSession {
        id: id.into(),
        config_dir: "cfg".into(),
        path: path.into(),
        archive_path: Some(format!("/archive/{id}.jsonl.gz")),
        from_archive: false,
        project: "-home-dev-shop".into(),
        cwd: Some("/home/dev/shop".into()),
        title: "Fix the cart".into(),
        title_is_ai: true,
        org_ids: vec!["org-a".into(), "org-b".into()],
        started_at: Some(Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap()),
        last_activity: Some(Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap()),
        prompts: 3,
        waiting_on_claude: false,
        background: vec![],
        current_skill: None,
        skills_used: vec![],
        skill_uses: Default::default(),
        stamp,
    }
}

fn open() -> (tempfile::TempDir, Index) {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    (tmp, index)
}

#[test]
fn fts5_is_available() {
    let (tmp, _index) = open();
    let conn = rusqlite::Connection::open(tmp.path().join("ezzio.db")).unwrap();
    conn.execute("INSERT INTO search (session_id, kind, text) VALUES ('s', 'prompt', 'database migration')", [])
        .unwrap();
    let n: i64 = conn
        .query_row("SELECT count(*) FROM search WHERE search MATCH '\"migr\"'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn upsert_then_list_round_trips() {
    let (_tmp, index) = open();
    let now = Utc::now();
    let mut s = session("a", "/p/a.jsonl", FileStamp { mtime_ms: 5, size: 10 });
    s.background = vec![ezzio_core::session::BackgroundTask {
        tool_use_id: "tu-1".into(),
        task_id: Some("b1".into()),
        kind: "command".into(),
        description: "Start the dev server".into(),
        started_at: Some(Utc.with_ymd_and_hms(2026, 12, 1, 9, 5, 0).unwrap()),
    }];
    s.current_skill = Some(("brainstorming".into(), Utc.with_ymd_and_hms(2026, 12, 1, 9, 6, 0).unwrap()));
    s.skills_used = vec!["brainstorming".into(), "writing-plans".into()];
    index.upsert_session(&s, now).unwrap();
    assert_eq!(index.list().unwrap(), vec![s]);
}

#[test]
fn needs_update_false_when_stamp_same() {
    let (_tmp, index) = open();
    let now = Utc::now();
    let stamp = FileStamp { mtime_ms: 5, size: 10 };
    assert!(index.needs_update("/p/a.jsonl", &stamp, now).unwrap());
    index.upsert_session(&session("a", "/p/a.jsonl", stamp.clone()), now).unwrap();
    assert!(!index.needs_update("/p/a.jsonl", &stamp, now + Duration::minutes(5)).unwrap());
}

#[test]
fn needs_update_throttled_within_15s() {
    let (_tmp, index) = open();
    let now = Utc::now();
    index.upsert_session(&session("a", "/p/a.jsonl", FileStamp { mtime_ms: 5, size: 10 }), now).unwrap();
    let grown = FileStamp { mtime_ms: 6, size: 20 };
    assert!(!index.needs_update("/p/a.jsonl", &grown, now + Duration::seconds(5)).unwrap());
    assert!(index.needs_update("/p/a.jsonl", &grown, now + Duration::seconds(20)).unwrap());
}

#[test]
fn get_prefers_the_live_file() {
    let (_tmp, index) = open();
    let now = Utc::now();
    let mut archived = session("a", "/one/a.jsonl", FileStamp { mtime_ms: 1, size: 1 });
    archived.from_archive = true;
    index.upsert_session(&archived, now).unwrap();
    index.upsert_session(&session("a", "/two/a.jsonl", FileStamp { mtime_ms: 1, size: 1 }), now).unwrap();
    assert_eq!(index.get("a").unwrap().unwrap().path, "/two/a.jsonl");
    assert!(index.get("missing").unwrap().is_none());
}

#[test]
fn index_from_before_search_is_reindexed_once() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ezzio.db");
    let stamp = FileStamp { mtime_ms: 5, size: 10 };
    let now = Utc::now() - Duration::minutes(5);
    {
        let index = Index::open(&db).unwrap();
        index.upsert_session(&session("a", "/p/a.jsonl", stamp.clone()), now).unwrap();
    }
    // A database written before search existed has no schema version.
    rusqlite::Connection::open(&db).unwrap().execute("DELETE FROM index_meta", []).unwrap();
    let index = Index::open(&db).unwrap();
    assert!(index.needs_update("/p/a.jsonl", &stamp, Utc::now()).unwrap());
    index.upsert_session(&session("a", "/p/a.jsonl", stamp.clone()), Utc::now() - Duration::minutes(1)).unwrap();
    drop(index);
    let index = Index::open(&db).unwrap();
    assert!(!index.needs_update("/p/a.jsonl", &stamp, Utc::now()).unwrap(), "only once");
}

#[test]
fn every_file_of_a_session_is_found() {
    let (_tmp, index) = open();
    let now = Utc::now();
    index.upsert_session(&session("a", "/one/a.jsonl", FileStamp { mtime_ms: 1, size: 1 }), now).unwrap();
    index.upsert_session(&session("a", "/two/a.jsonl", FileStamp { mtime_ms: 1, size: 1 }), now).unwrap();
    index.upsert_session(&session("b", "/one/b.jsonl", FileStamp { mtime_ms: 1, size: 1 }), now).unwrap();
    assert_eq!(index.paths_for("a").unwrap(), vec!["/one/a.jsonl", "/two/a.jsonl"]);
    // Equal activity: the same row every time.
    assert_eq!(index.get("a").unwrap().unwrap().path, "/one/a.jsonl");
}
