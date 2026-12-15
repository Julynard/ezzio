use std::fs;
use std::path::{Path, PathBuf};

use ezzio_core::index::Index;
use ezzio_core::setup::{check_data_folder, default_data_folder, load, save, Drive, SetupConfig, CONFIG_FILE};
use ezzio_core::unread::UnreadStore;

#[test]
fn first_run_is_not_set_up_and_is_remembered() {
    let cfg_dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let c = load(cfg_dir.path(), data.path()).unwrap();
    assert_eq!(c, SetupConfig::default());
    // Written at once: quitting mid-setup must not look like an old install later.
    assert!(cfg_dir.path().join(CONFIG_FILE).is_file());
    fs::write(data.path().join("ezzio.db"), "x").unwrap();
    assert!(!load(cfg_dir.path(), data.path()).unwrap().setup_done);
}

#[test]
fn an_install_from_before_setup_skips_it() {
    let cfg_dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("ezzio.db"), "x").unwrap();
    let c = load(cfg_dir.path(), data.path()).unwrap();
    assert!(c.setup_done);
    assert_eq!(c.data_dir.as_deref(), Some(data.path().to_str().unwrap()));
    assert!(cfg_dir.path().join(CONFIG_FILE).is_file());
}

#[test]
fn save_and_load_round_trip() {
    let cfg_dir = tempfile::tempdir().unwrap();
    let c = SetupConfig { data_dir: Some("/data/ezzio".into()), setup_done: false, extra_folders: vec!["/x/.claude".into()] };
    save(cfg_dir.path(), &c).unwrap();
    assert_eq!(load(cfg_dir.path(), Path::new("/nowhere")).unwrap(), c);
}

#[test]
fn a_broken_config_is_an_error_not_a_fresh_start() {
    let cfg_dir = tempfile::tempdir().unwrap();
    fs::write(cfg_dir.path().join(CONFIG_FILE), "{not json").unwrap();
    assert!(load(cfg_dir.path(), Path::new("/nowhere")).is_err());
}

#[test]
fn data_folder_is_created_and_checked() {
    let root = tempfile::tempdir().unwrap();
    let want = root.path().join("Ezzio");
    let r = check_data_folder(want.to_str().unwrap(), &[]).unwrap();
    assert_eq!(r.path, want);
    assert!(want.is_dir());
    assert!(!r.has_data);
    assert_eq!(fs::read_dir(&want).unwrap().count(), 0, "the write test leaves nothing behind");
    fs::write(want.join("ezzio.db"), "x").unwrap();
    assert!(check_data_folder(want.to_str().unwrap(), &[]).unwrap().has_data);
}

#[test]
fn data_folder_refusals() {
    let root = tempfile::tempdir().unwrap();
    let claude = root.path().join(".claude");
    fs::create_dir_all(&claude).unwrap();
    for bad in ["", "   ", "relative/folder", r"\\server\share\ezzio", r"\\wsl.localhost\Ubuntu\home\dev\ezzio", "//server/share"] {
        assert!(check_data_folder(bad, &[]).is_err(), "{bad:?} should be refused");
    }
    let inside = claude.join("ezzio-data");
    assert!(check_data_folder(inside.to_str().unwrap(), &[claude.clone()]).is_err());
    assert!(check_data_folder(claude.to_str().unwrap(), &[claude.clone()]).is_err());
    // A sibling whose name only starts the same is fine.
    let sibling = root.path().join(".claude-data");
    assert!(check_data_folder(sibling.to_str().unwrap(), &[claude]).is_ok());
}

#[test]
fn default_folder_is_on_the_roomiest_drive() {
    let system = PathBuf::from(r"C:\Users\dev\AppData\Roaming\io.example.ezzio");
    let d = |root: &str, free: u64| Drive { root: root.into(), free };
    assert_eq!(default_data_folder(&[d(r"C:\", 10), d(r"D:\", 500)], &system), PathBuf::from(r"D:\Ezzio"));
    // The system drive is roomiest: keep the normal app data folder.
    assert_eq!(default_data_folder(&[d(r"C:\", 900), d(r"D:\", 500)], &system), system);
    assert_eq!(default_data_folder(&[], &system), system);
}

#[test]
fn in_memory_stores_open_for_the_setup_screens() {
    let mem = Path::new(":memory:");
    let index = Index::open(mem).unwrap();
    assert!(index.list().unwrap().is_empty());
    let store = UnreadStore::open(mem).unwrap();
    assert!(store.list().unwrap().is_empty());
}

mod move_data {
    use std::fs;

    use chrono::{TimeZone, Utc};
    use ezzio_core::index::{FileStamp, Index, IndexedSession};
    use ezzio_core::setup::{check_move, copy_data, data_size};

    fn archived(id: &str, archive: &std::path::Path) -> IndexedSession {
        IndexedSession {
            id: id.into(),
            config_dir: "cfg".into(),
            path: format!("/home/dev/.claude/projects/p/{id}.jsonl"),
            archive_path: Some(archive.join("p").join(format!("{id}.jsonl.gz")).to_string_lossy().into_owned()),
            from_archive: false,
            project: "p".into(),
            cwd: None,
            title: "t".into(),
            title_is_ai: false,
            org_ids: vec![],
            started_at: None,
            last_activity: Some(Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap()),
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
    fn copies_database_and_folders_and_rebases_archive_paths() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join("old");
        let new = base.path().join("new");
        fs::create_dir_all(old.join("archive").join("p")).unwrap();
        fs::write(old.join("archive").join("p").join("s1.jsonl.gz"), "gz").unwrap();
        fs::create_dir_all(old.join("attachments").join("s1")).unwrap();
        fs::write(old.join("attachments").join("s1").join("a.png"), "png").unwrap();
        fs::write(old.join("ezzio.db.bak-1"), "not copied").unwrap();
        let index = Index::open(&old.join("ezzio.db")).unwrap();
        index.upsert_session(&archived("s1", &old.join("archive")), Utc::now()).unwrap();
        assert!(data_size(&old) > 0);

        copy_data(&index, &old, &new).unwrap();

        let moved = Index::open(&new.join("ezzio.db")).unwrap();
        let s = moved.get("s1").unwrap().unwrap();
        assert_eq!(s.archive_path.as_deref(), Some(new.join("archive").join("p").join("s1.jsonl.gz").to_string_lossy().as_ref()));
        assert_eq!(fs::read_to_string(new.join("archive").join("p").join("s1.jsonl.gz")).unwrap(), "gz");
        assert_eq!(fs::read_to_string(new.join("attachments").join("s1").join("a.png")).unwrap(), "png");
        assert!(!new.join("ezzio.db.bak-1").exists());
        // The old folder is left exactly as it was.
        assert_eq!(index.get("s1").unwrap().unwrap().archive_path, archived("s1", &old.join("archive")).archive_path);
        assert!(old.join("archive").join("p").join("s1.jsonl.gz").is_file());
    }

    #[test]
    fn refuses_same_nested_or_occupied_folders() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join("old");
        fs::create_dir_all(&old).unwrap();
        assert!(check_move(&old, &old).is_err());
        assert!(check_move(&old, &old.join("inner")).is_err());
        let taken = base.path().join("taken");
        fs::create_dir_all(&taken).unwrap();
        fs::write(taken.join("ezzio.db"), "x").unwrap();
        assert!(check_move(&old, &taken).is_err());
        assert!(check_move(&old, &base.path().join("fresh")).is_ok());
    }
}
