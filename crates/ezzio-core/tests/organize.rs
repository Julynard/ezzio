use chrono::Utc;
use ezzio_core::history::HistoryPrompt;
use ezzio_core::index::Index;
use ezzio_core::organize::resume_command;

fn open() -> (tempfile::TempDir, Index) {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    (tmp, index)
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn rename_is_searchable_and_clearable() {
    let (_tmp, index) = open();
    index.replace_search("s1", &[("title".into(), "Next steps".into())]).unwrap();
    index.rename("s1", Some("Checkout redesign")).unwrap();
    assert_eq!(index.meta().unwrap()["s1"].name.as_deref(), Some("Checkout redesign"));
    assert_eq!(index.search("checkout", 5).unwrap()[0].session_id, "s1");
    // Re-indexing the transcript keeps the name searchable.
    index.replace_search("s1", &[("title".into(), "Next steps".into())]).unwrap();
    assert_eq!(index.search("checkout", 5).unwrap().len(), 1);
    index.rename("s1", None).unwrap();
    assert_eq!(index.meta().unwrap().get("s1").and_then(|m| m.name.clone()), None);
    assert!(index.search("checkout", 5).unwrap().is_empty());
}

#[test]
fn group_names_unique_ignoring_case() {
    let (_tmp, index) = open();
    index.create_group("Sprint 24", "#E8964A").unwrap();
    assert!(index.create_group("sprint 24", "#5B8DEF").is_err());
}

#[test]
fn session_in_two_groups_counts_in_both() {
    let (_tmp, index) = open();
    let a = index.create_group("Client launch", "#E8964A").unwrap();
    let b = index.create_group("Ideas", "#5B8DEF").unwrap();
    index.add_to_group(a, &ids(&["s1", "s2"])).unwrap();
    index.add_to_group(b, &ids(&["s1"])).unwrap();
    let groups = index.groups().unwrap();
    assert_eq!(groups.iter().map(|g| (g.name.as_str(), g.count)).collect::<Vec<_>>(), vec![("Client launch", 2), ("Ideas", 1)]);
    let mut g = index.meta().unwrap()["s1"].group_ids.clone();
    g.sort();
    assert_eq!(g, vec![a, b]);
}

#[test]
fn add_to_group_is_idempotent() {
    let (_tmp, index) = open();
    let a = index.create_group("Ideas", "#E8964A").unwrap();
    index.add_to_group(a, &ids(&["s1"])).unwrap();
    index.add_to_group(a, &ids(&["s1"])).unwrap();
    assert_eq!(index.groups().unwrap()[0].count, 1);
    index.remove_from_group(a, &ids(&["s1"])).unwrap();
    assert_eq!(index.groups().unwrap()[0].count, 0);
}

#[test]
fn delete_group_keeps_sessions() {
    let (_tmp, index) = open();
    let a = index.create_group("Ideas", "#E8964A").unwrap();
    index.add_to_group(a, &ids(&["s1"])).unwrap();
    index.rename("s1", Some("Kept")).unwrap();
    index.delete_group(a).unwrap();
    assert!(index.groups().unwrap().is_empty());
    let meta = index.meta().unwrap();
    assert_eq!(meta["s1"].name.as_deref(), Some("Kept"));
    assert!(meta["s1"].group_ids.is_empty());
}

#[test]
fn rename_group_refuses_a_taken_name() {
    let (_tmp, index) = open();
    let a = index.create_group("Ideas", "#E8964A").unwrap();
    index.create_group("Sprint", "#5B8DEF").unwrap();
    assert!(index.rename_group(a, "SPRINT").is_err());
    index.rename_group(a, "Later").unwrap();
    assert_eq!(index.groups().unwrap()[0].name, "Later");
}

#[test]
fn archived_pinned_and_hidden_flags_round_trip() {
    let (_tmp, index) = open();
    index.set_archived(&ids(&["s1", "s2"]), true).unwrap();
    index.set_pinned(&["s1".to_string()], true).unwrap();
    index.set_hidden(&ids(&["s3"]), true).unwrap();
    let m = index.meta().unwrap();
    assert!(m["s1"].archived && m["s1"].pinned && !m["s1"].hidden);
    assert!(m["s2"].archived && !m["s2"].pinned);
    assert!(m["s3"].hidden);
    index.set_archived(&ids(&["s1"]), false).unwrap();
    assert!(!index.meta().unwrap()["s1"].archived);
}

#[test]
fn hidden_prompts_only_session_stays_listed_for_unhide() {
    let (_tmp, index) = open();
    index
        .replace_history(
            "cfg",
            &[HistoryPrompt { session_id: "gone-1".into(), project: "/p".into(), text: "old prompt".into(), at: Utc::now() }],
        )
        .unwrap();
    index.set_hidden(&ids(&["gone-1"]), true).unwrap();
    assert_eq!(index.prompts_only().unwrap().len(), 1);
}

#[test]
fn hidden_sessions_not_in_search() {
    let (_tmp, index) = open();
    index.replace_search("s1", &[("title".into(), "Payment retries".into())]).unwrap();
    index.set_hidden(&ids(&["s1"]), true).unwrap();
    assert!(index.search("payment", 5).unwrap().is_empty());
    assert!(index.search("pa", 5).unwrap().is_empty());
}

#[test]
fn resume_command_quotes_and_names_config_dir() {
    assert_eq!(resume_command(Some("/home/dev/shop app"), "abc", None), "cd '/home/dev/shop app' && claude --resume abc");
    assert_eq!(
        resume_command(Some("/home/dev/it's"), "abc", Some("/home/dev/.claude-work")),
        "cd '/home/dev/it'\\''s' && CLAUDE_CONFIG_DIR='/home/dev/.claude-work' claude --resume abc"
    );
    assert_eq!(resume_command(None, "abc", None), "claude --resume abc");
}

#[test]
fn skip_permissions_defaults_off_and_is_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ezzio.db");
    {
        let index = Index::open(&db).unwrap();
        assert!(!index.skip_permissions().unwrap(), "off until turned on");
        index.set_skip_permissions(true).unwrap();
    }
    let index = Index::open(&db).unwrap();
    assert!(index.skip_permissions().unwrap());
    index.set_skip_permissions(false).unwrap();
    assert!(!index.skip_permissions().unwrap());
}
