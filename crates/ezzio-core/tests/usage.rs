use std::path::PathBuf;

use chrono::{DateTime, Duration, TimeZone, Utc};
use ezzio_core::index::Index;
use ezzio_core::usage::{read_snapshot, Snapshot, Window};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/statusline").join(name)
}

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap()
}

fn open() -> (tempfile::TempDir, Index) {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    (tmp, index)
}

fn snap(session: &str, cwd: &str, at: DateTime<Utc>, five: u8, reset: DateTime<Utc>) -> Snapshot {
    Snapshot {
        session_id: session.into(),
        cwd: Some(cwd.into()),
        model: Some("Opus".into()),
        context_pct: Some(20),
        five_hour: Some(Window { pct: five, resets_at: Some(reset) }),
        seven_day: Some(Window { pct: 10, resets_at: None }),
        at,
    }
}

#[test]
fn reads_full_snapshot() {
    let s = read_snapshot(&fixture("full.json"), t0()).unwrap();
    assert_eq!(s.session_id, "s-full");
    assert_eq!(s.cwd.as_deref(), Some("/home/dev/shop"));
    assert_eq!(s.model.as_deref(), Some("Opus 5.5"));
    assert_eq!(s.context_pct, Some(38));
    assert_eq!(s.five_hour, Some(Window { pct: 46, resets_at: DateTime::from_timestamp(1764590400, 0) }));
    assert_eq!(s.seven_day.unwrap().pct, 21);
    assert_eq!(s.at, t0());
}

#[test]
fn partial_and_old_snapshots() {
    assert!(read_snapshot(&fixture("partial.json"), t0()).is_none());
    let old = read_snapshot(&fixture("old.json"), t0()).unwrap();
    assert!(old.five_hour.is_none() && old.seven_day.is_none());
    assert_eq!(old.context_pct, Some(12));
}

#[test]
fn equal_samples_are_not_repeated() {
    let (tmp, index) = open();
    let r = t0() + Duration::hours(3);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, r)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(1), 40, r)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(2), 41, r)).unwrap();
    let conn = rusqlite::Connection::open(tmp.path().join("ezzio.db")).unwrap();
    let n: i64 = conn.query_row("SELECT count(*) FROM usage_samples", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2);
}

#[test]
fn account_usage_latest_per_org() {
    let (_tmp, index) = open();
    let r = t0() + Duration::hours(3);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, r)).unwrap();
    index.record_sample("org-a", &snap("s2", "/q", t0() + Duration::minutes(5), 44, r)).unwrap();
    index.record_sample("org-b", &snap("s3", "/p", t0(), 88, r)).unwrap();
    let u = index.account_usage(t0() + Duration::minutes(10)).unwrap();
    let a = u.iter().find(|x| x.org == "org-a").unwrap();
    assert_eq!(a.five_hour.as_ref().unwrap().pct, 44);
    assert_eq!(a.as_of, t0() + Duration::minutes(5));
    assert_eq!(u.iter().find(|x| x.org == "org-b").unwrap().five_hour.as_ref().unwrap().pct, 88);
}

#[test]
fn minutes_left_from_recent_pace() {
    let (_tmp, index) = open();
    let far = t0() + Duration::hours(4);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, far)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(30), 50, far)).unwrap();
    // 10 points per 30 min, 50 left → 150 min, before the reset in 210 min.
    let u = index.account_usage(t0() + Duration::minutes(30)).unwrap();
    assert_eq!(u[0].minutes_left, Some(150));
    assert!(!u[0].resets_first);
}

#[test]
fn pace_that_resets_first_says_so_instead_of_a_number() {
    let (_tmp, index) = open();
    let soon = t0() + Duration::minutes(30) + Duration::hours(2);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, soon)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(30), 50, soon)).unwrap();
    // 150 min to the limit, but the window resets in 120: no countdown.
    let u = index.account_usage(t0() + Duration::minutes(30)).unwrap();
    assert_eq!(u[0].minutes_left, None);
    assert!(u[0].resets_first);
}

#[test]
fn pace_needs_ten_minutes_and_two_points() {
    let (_tmp, index) = open();
    let far = t0() + Duration::hours(4);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, far)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::seconds(10), 41, far)).unwrap();
    assert_eq!(index.account_usage(t0() + Duration::seconds(10)).unwrap()[0].minutes_left, None);
}

#[test]
fn stale_pace_is_not_shown() {
    let (_tmp, index) = open();
    let far = t0() + Duration::hours(4);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, far)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(30), 50, far)).unwrap();
    // Nothing new for 2 hours: the old pace says nothing about now.
    assert_eq!(index.account_usage(t0() + Duration::minutes(150)).unwrap()[0].minutes_left, None);
}

#[test]
fn window_past_its_reset_is_unknown_not_zero() {
    let (_tmp, index) = open();
    let reset = t0() + Duration::hours(1);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 40, reset)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(30), 60, reset)).unwrap();
    let u = index.account_usage(t0() + Duration::hours(4)).unwrap();
    assert_eq!(u[0].five_hour, None);
    assert_eq!(u[0].seven_day.as_ref().map(|w| w.pct), Some(10), "the week hasn't reset");
    assert_eq!(u[0].minutes_left, None);
}

#[test]
fn share_ignores_samples_from_an_earlier_window() {
    let (_tmp, index) = open();
    let r1 = t0() + Duration::hours(1);
    let r2 = t0() + Duration::hours(6);
    index.record_sample("org-a", &snap("s1", "/p", t0(), 80, r1)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(50), 90, r1)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(70), 5, r2)).unwrap();
    index.record_sample("org-a", &snap("s1", "/p", t0() + Duration::minutes(90), 12, r2)).unwrap();
    assert_eq!(index.session_share("s1").unwrap(), Some(7));
    assert_eq!(index.session_share("nope").unwrap(), None);
}

#[test]
fn project_range_needs_three_sessions() {
    let (_tmp, index) = open();
    let r = t0() + Duration::hours(5);
    // One session after another in the same window.
    let mut level = 10u8;
    for (i, used) in [2u8, 6, 10, 20].iter().enumerate() {
        let s = format!("s{i}");
        let start = t0() + Duration::minutes(30 * i as i64);
        index.record_sample("org-a", &snap(&s, "/home/dev/shop", start, level, r)).unwrap();
        level += used;
        index.record_sample("org-a", &snap(&s, "/home/dev/shop", start + Duration::minutes(20), level, r)).unwrap();
    }
    assert_eq!(index.project_range("/home/dev/shop").unwrap(), Some((6, 10)));
    assert_eq!(index.project_range("/home/dev/other").unwrap(), None);
}

#[test]
fn context_changes_update_the_status_bar_without_new_usage_rows() {
    let (tmp, index) = open();
    let r = t0() + Duration::hours(3);
    let mut s = snap("s1", "/p", t0(), 40, r);
    index.record_sample("org-a", &s).unwrap();
    s.context_pct = Some(55);
    s.at = t0() + Duration::minutes(1);
    index.record_sample("org-a", &s).unwrap();
    let conn = rusqlite::Connection::open(tmp.path().join("ezzio.db")).unwrap();
    let n: i64 = conn.query_row("SELECT count(*) FROM usage_samples", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    assert_eq!(index.latest_snapshot("s1").unwrap().unwrap().context_pct, Some(55));
}

#[test]
fn scan_reads_changed_status_lines_once() {
    use ezzio_core::index::{FileStamp, IndexedSession};
    use ezzio_core::scan::scan_statuslines;
    use ezzio_core::sources::ConfigDir;
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = ConfigDir { path: tmp.path().join("claude"), label: "t".into() };
    let sl = dir.path.join("ezzio/statusline");
    std::fs::create_dir_all(&sl).unwrap();
    std::fs::copy(fixture("full.json"), sl.join("s-full.json")).unwrap();
    // Not indexed yet: its account is unknown, so it waits.
    assert_eq!(scan_statuslines(&index, &dir).unwrap(), 0);
    index
        .upsert_session(
            &IndexedSession {
                id: "s-full".into(),
                config_dir: dir.path.to_string_lossy().into_owned(),
                path: "/p/s-full.jsonl".into(),
                archive_path: None,
                from_archive: false,
                project: "p".into(),
                cwd: None,
                title: "t".into(),
                title_is_ai: false,
                org_ids: vec!["org-a".into()],
                started_at: None,
                last_activity: None,
                prompts: 1,
                waiting_on_claude: false,
                background: vec![],
        current_skill: None,
        skills_used: vec![],
        skill_uses: Default::default(),
                stamp: FileStamp { mtime_ms: 1, size: 1 },
            },
            Utc::now(),
        )
        .unwrap();
    assert_eq!(scan_statuslines(&index, &dir).unwrap(), 1);
    assert_eq!(scan_statuslines(&index, &dir).unwrap(), 0, "unchanged file is not read again");
    assert_eq!(index.account_usage(Utc::now()).unwrap()[0].org, "org-a");
}

#[test]
fn status_lines_go_to_the_folder_login_not_the_session_owner() {
    use ezzio_core::index::{FileStamp, IndexedSession};
    use ezzio_core::scan::scan_statuslines;
    use ezzio_core::sources::ConfigDir;
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = ConfigDir { path: tmp.path().join("claude"), label: "t".into() };
    let sl = dir.path.join("ezzio/statusline");
    std::fs::create_dir_all(&sl).unwrap();
    std::fs::copy(fixture("full.json"), sl.join("s-full.json")).unwrap();
    // The session began under org-old; the folder has since signed in to
    // org-now. The status line's plan numbers are the folder's login.
    std::fs::write(dir.path.join(".claude.json"), r#"{"oauthAccount":{"organizationUuid":"org-now"}}"#).unwrap();
    index
        .upsert_session(
            &IndexedSession {
                id: "s-full".into(),
                config_dir: dir.path.to_string_lossy().into_owned(),
                path: "/p/s-full.jsonl".into(),
                archive_path: None,
                from_archive: false,
                project: "p".into(),
                cwd: None,
                title: "t".into(),
                title_is_ai: false,
                org_ids: vec!["org-old".into()],
                started_at: None,
                last_activity: None,
                prompts: 1,
                waiting_on_claude: false,
                background: vec![],
                current_skill: None,
                skills_used: vec![],
                skill_uses: Default::default(),
                stamp: FileStamp { mtime_ms: 1, size: 1 },
            },
            Utc::now(),
        )
        .unwrap();
    assert_eq!(scan_statuslines(&index, &dir).unwrap(), 1);
    let orgs: Vec<String> = index.account_usage(Utc::now()).unwrap().into_iter().map(|u| u.org).collect();
    assert_eq!(orgs, vec!["org-now".to_string()]);
}

#[test]
fn week_points_gained_since_a_time() {
    let (_tmp, index) = open();
    let r = t0() + Duration::hours(5);
    let mut s = snap("s1", "/p", t0() - Duration::hours(2), 10, r);
    s.seven_day = Some(Window { pct: 30, resets_at: None });
    index.record_sample("org-a", &s).unwrap();
    s.at = t0() + Duration::hours(1);
    s.five_hour = Some(Window { pct: 20, resets_at: Some(r) });
    s.seven_day = Some(Window { pct: 34, resets_at: None });
    index.record_sample("org-a", &s).unwrap();
    // Since t0: from the last value before it (30) to now (34).
    assert_eq!(index.week_gain_since("org-a", t0()).unwrap(), Some(4));
    assert_eq!(index.week_gain_since("org-b", t0()).unwrap(), None);
}

#[test]
fn parallel_sessions_get_only_their_own_rise() {
    let (_tmp, index) = open();
    let r = t0() + Duration::hours(5);
    // B samples at the start and the end, idle; A does the work in between.
    index.record_sample("org-a", &snap("B", "/p", t0(), 10, r)).unwrap();
    index.record_sample("org-a", &snap("A", "/p", t0() + Duration::minutes(10), 20, r)).unwrap();
    index.record_sample("org-a", &snap("A", "/p", t0() + Duration::minutes(20), 40, r)).unwrap();
    index.record_sample("org-a", &snap("B", "/p", t0() + Duration::minutes(30), 40, r)).unwrap();
    assert_eq!(index.session_share("A").unwrap(), Some(30));
    assert_eq!(index.session_share("B").unwrap(), Some(0));
}
