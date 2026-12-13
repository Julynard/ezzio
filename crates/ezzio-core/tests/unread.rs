use chrono::{TimeZone, Utc};
use ezzio_core::unread::{UnreadEntry, UnreadStore};

fn entry(id: &str, hh: u32, mm: u32) -> UnreadEntry {
    UnreadEntry {
        session_id: id.to_string(),
        title: format!("Title {id}"),
        project: "shop-app".into(),
        account_org: Some("org-a".into()),
        stopped_at: Utc.with_ymd_and_hms(2026, 12, 13, hh, mm, 0).unwrap(),
    }
}

fn order(store: &UnreadStore) -> Vec<(u32, String)> {
    store.list().unwrap().into_iter().map(|n| (n.n, n.entry.session_id)).collect()
}

fn open() -> (tempfile::TempDir, UnreadStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = UnreadStore::open(&dir.path().join("ezzio.db")).unwrap();
    (dir, store)
}

#[test]
fn numbering_oldest_first() {
    let (_d, s) = open();
    s.mark_unread(&entry("A", 10, 0)).unwrap();
    s.mark_unread(&entry("B", 10, 5)).unwrap();
    assert_eq!(order(&s), vec![(1, "A".into()), (2, "B".into())]);
}

#[test]
fn repeat_stop_keeps_one_entry() {
    let (_d, s) = open();
    s.mark_unread(&entry("A", 10, 0)).unwrap();
    s.mark_unread(&entry("B", 10, 5)).unwrap();
    s.mark_unread(&entry("A", 10, 10)).unwrap();
    assert_eq!(order(&s), vec![(1, "B".into()), (2, "A".into())]);
}

#[test]
fn mark_read_renumbers() {
    let (_d, s) = open();
    for (id, m) in [("A", 0), ("B", 5), ("C", 10)] {
        s.mark_unread(&entry(id, 10, m)).unwrap();
    }
    s.mark_read("B").unwrap();
    assert_eq!(order(&s), vec![(1, "A".into()), (2, "C".into())]);
    s.clear_all().unwrap();
    assert!(order(&s).is_empty());
}

#[test]
fn survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ezzio.db");
    UnreadStore::open(&path).unwrap().mark_unread(&entry("A", 10, 0)).unwrap();
    let again = UnreadStore::open(&path).unwrap();
    let list = again.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].entry.title, "Title A");
    assert_eq!(list[0].entry.account_org.as_deref(), Some("org-a"));
}

#[test]
fn offset_is_none_until_saved() {
    let (_d, store) = open();
    assert_eq!(store.get_offset("/x/events.jsonl").unwrap(), None);
    store.set_offset("/x/events.jsonl", 42).unwrap();
    assert_eq!(store.get_offset("/x/events.jsonl").unwrap(), Some(42));
}
