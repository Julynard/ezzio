use chrono::Utc;
use ezzio_core::history::HistoryPrompt;
use ezzio_core::index::{fts_query, Index};

fn open() -> (tempfile::TempDir, Index) {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    (tmp, index)
}

fn texts(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect()
}

#[test]
fn fts_query_makes_quoted_trigrams() {
    assert_eq!(
        fts_query("Migraton").as_deref(),
        Some(r#""mig" OR "igr" OR "gra" OR "rat" OR "ato" OR "ton""#)
    );
    assert_eq!(fts_query("a b"), None);
    assert_eq!(fts_query(r#"a"b"#).as_deref(), Some(r#""a""b""#));
}

#[test]
fn typo_finds_session() {
    let (_tmp, index) = open();
    index.replace_search("s1", &texts(&[("title", "Weather report"), ("prompt", "what is the forecast")])).unwrap();
    index.replace_search("s2", &texts(&[("title", "Schema work"), ("prompt", "write the database migration")])).unwrap();
    let hits = index.search("migraton", 10).unwrap();
    assert_eq!(hits[0].session_id, "s2");
    assert!(hits.iter().all(|h| h.session_id != "s1"));
}

#[test]
fn one_hit_per_session() {
    let (_tmp, index) = open();
    index
        .replace_search("s1", &texts(&[("title", "Migration plan"), ("prompt", "run the migration"), ("reply", "migration done")]))
        .unwrap();
    assert_eq!(index.search("migration", 10).unwrap().len(), 1);
}

#[test]
fn search_with_fts_syntax_does_not_error() {
    let (_tmp, index) = open();
    index.replace_search("s1", &texts(&[("prompt", "anything")])).unwrap();
    for q in [r#"a"b* -c AND (d:"#, "NEAR(", "\"", "-", "***", "(:)"] {
        assert!(index.search(q, 10).is_ok(), "query {q:?}");
    }
}

#[test]
fn short_query_matches_title_prefix() {
    let (_tmp, index) = open();
    index.replace_search("s1", &texts(&[("title", "QA audit")])).unwrap();
    index.replace_search("s2", &texts(&[("title", "Release notes")])).unwrap();
    let hits = index.search("qa", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session_id, "s1");
}

#[test]
fn reindex_replaces_search_rows() {
    let (tmp, index) = open();
    index.replace_search("s1", &texts(&[("prompt", "first version")])).unwrap();
    index.replace_search("s1", &texts(&[("prompt", "second version")])).unwrap();
    let conn = rusqlite::Connection::open(tmp.path().join("ezzio.db")).unwrap();
    let n: i64 = conn.query_row("SELECT count(*) FROM search WHERE session_id = 's1'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    assert!(index.search("first", 10).unwrap().is_empty());
}

#[test]
fn search_text_capped_at_200kb() {
    let (tmp, index) = open();
    let big = "word ".repeat(60_000); // 300 KB
    index.replace_search("s1", &texts(&[("prompt", "short prompt"), ("reply", &big), ("reply", &big)])).unwrap();
    let conn = rusqlite::Connection::open(tmp.path().join("ezzio.db")).unwrap();
    let total: i64 = conn
        .query_row("SELECT sum(length(text)) FROM search WHERE session_id = 's1'", [], |r| r.get(0))
        .unwrap();
    assert!(total <= 200 * 1024, "{total}");
    assert!(index.search("short prompt", 10).unwrap().len() == 1, "prompts are kept first");
}

#[test]
fn search_finds_prompts_only_sessions() {
    let (_tmp, index) = open();
    index
        .replace_history(
            "cfg",
            &[HistoryPrompt {
                session_id: "gone-1".into(),
                project: "/home/dev/app".into(),
                text: "add a dark mode toggle".into(),
                at: Utc::now(),
            }],
        )
        .unwrap();
    let hits = index.search("dark mode", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session_id, "gone-1");
}

#[test]
fn shared_piece_alone_is_not_a_match() {
    let (_tmp, index) = open();
    index.replace_search("s1", &texts(&[("title", "Employer survey")])).unwrap();
    index.replace_search("s2", &texts(&[("title", "Ratio of costs")])).unwrap();
    assert!(index.search("deploy", 10).unwrap().is_empty());
    assert!(index.search("migration", 10).unwrap().is_empty());
}

#[test]
fn words_can_match_different_rows_of_a_session() {
    let (_tmp, index) = open();
    index.replace_search("s1", &texts(&[("title", "Cloudflare setup"), ("prompt", "deploy the worker")])).unwrap();
    index.replace_search("s2", &texts(&[("title", "Cloudflare costs")])).unwrap();
    let hits = index.search("cloudflre deploy", 10).unwrap();
    assert_eq!(hits.iter().map(|h| h.session_id.as_str()).collect::<Vec<_>>(), vec!["s1"]);
}
