use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::Utc;
use ezzio_core::archive::{archive_copy, config_key};
use ezzio_core::index::Index;
use ezzio_core::scan::scan_dir;
use ezzio_core::sources::ConfigDir;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sessions").join(name)
}

/// A config dir with one project holding `ids` as copies of a fixture session.
fn config_dir(root: &Path, ids: &[&str]) -> ConfigDir {
    let project = root.join("projects").join("-home-dev-shop-app");
    fs::create_dir_all(&project).unwrap();
    for id in ids {
        fs::copy(fixture("tool-results.jsonl"), project.join(format!("{id}.jsonl"))).unwrap();
    }
    ConfigDir { path: root.to_path_buf(), label: "test".into() }
}

#[test]
fn config_key_is_filesystem_safe() {
    let dir = ConfigDir { path: PathBuf::from(r"\\wsl.localhost\Ubuntu\home\dev\.claude"), label: "x".into() };
    assert_eq!(config_key(&dir), "wsl.localhost-Ubuntu-home-dev-.claude");
}

#[test]
fn archive_copy_is_gzip_and_skips_identical_and_never_writes_source() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("a.jsonl");
    fs::copy(fixture("tool-results.jsonl"), &src).unwrap();
    let before_bytes = fs::read(&src).unwrap();
    let before_mtime = fs::metadata(&src).unwrap().modified().unwrap();
    let root = tmp.path().join("archive");

    let dest = archive_copy(&src, &root, "-home-dev-shop", "a").unwrap();
    assert_eq!(dest, root.join("-home-dev-shop").join("a.jsonl.gz"));
    let mut text = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(&dest).unwrap()).read_to_end(&mut text).unwrap();
    assert_eq!(text, before_bytes);

    // Same source again: the copy is not rewritten.
    let first = fs::metadata(&dest).unwrap().modified().unwrap();
    fs::write(&dest, b"marker").unwrap();
    fs::File::options().write(true).open(&dest).unwrap().set_modified(first).unwrap();
    archive_copy(&src, &root, "-home-dev-shop", "a").unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"marker");

    assert_eq!(fs::read(&src).unwrap(), before_bytes);
    assert_eq!(fs::metadata(&src).unwrap().modified().unwrap(), before_mtime);
}

#[test]
fn second_scan_parses_nothing_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = config_dir(&tmp.path().join("claude"), &["a", "b"]);
    let archive = tmp.path().join("archive");
    let first = scan_dir(&index, &archive, &dir, Utc::now()).unwrap();
    assert_eq!(first.parsed, 2);
    let second = scan_dir(&index, &archive, &dir, Utc::now()).unwrap();
    assert_eq!(second.parsed, 0);
    assert_eq!(index.list().unwrap().len(), 2);
}

#[test]
fn deleted_original_falls_back_to_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = config_dir(&tmp.path().join("claude"), &["a"]);
    let archive = tmp.path().join("archive");
    scan_dir(&index, &archive, &dir, Utc::now()).unwrap();
    fs::remove_file(dir.path.join("projects/-home-dev-shop-app/a.jsonl")).unwrap();

    let report = scan_dir(&index, &archive, &dir, Utc::now()).unwrap();
    assert_eq!(report.missing, 1);
    let rows = index.list().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].from_archive);
    assert!(Path::new(rows[0].archive_path.as_deref().unwrap()).exists());
}

#[test]
fn same_session_in_two_dirs_is_one_row() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let archive = tmp.path().join("archive");
    let one = config_dir(&tmp.path().join("one"), &["a"]);
    let two = config_dir(&tmp.path().join("two"), &["a"]);
    scan_dir(&index, &archive, &one, Utc::now()).unwrap();
    scan_dir(&index, &archive, &two, Utc::now()).unwrap();
    assert_eq!(index.list().unwrap().len(), 1);
    let copies = fs::read_dir(archive.join("-home-dev-shop-app")).unwrap().count();
    assert_eq!(copies, 1, "one archive copy for a session seen through two dirs");
}

#[test]
fn history_read_only_when_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = config_dir(&tmp.path().join("claude"), &[]);
    fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/history/history.jsonl"),
        dir.path.join("history.jsonl"),
    )
    .unwrap();
    let archive = tmp.path().join("archive");
    assert!(scan_dir(&index, &archive, &dir, Utc::now()).unwrap().history_read);
    assert_eq!(index.prompts_only().unwrap().len(), 2);
    assert!(!scan_dir(&index, &archive, &dir, Utc::now()).unwrap().history_read);
}

#[test]
fn scan_makes_prompts_and_replies_searchable() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let root = tmp.path().join("claude");
    let project = root.join("projects").join("-home-dev-shop");
    fs::create_dir_all(&project).unwrap();
    fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transcripts/clean.jsonl"),
        project.join("clean.jsonl"),
    )
    .unwrap();
    let dir = ConfigDir { path: root, label: "t".into() };
    scan_dir(&index, &tmp.path().join("archive"), &dir, Utc::now()).unwrap();
    assert_eq!(index.search("order export", 5).unwrap()[0].session_id, "clean");
    assert_eq!(index.search("Fixed the expor", 5).unwrap()[0].session_id, "clean");
}

#[test]
fn unreachable_config_dir_is_an_error_not_a_mass_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = config_dir(&tmp.path().join("claude"), &["a"]);
    let archive = tmp.path().join("archive");
    scan_dir(&index, &archive, &dir, Utc::now()).unwrap();
    // WSL restarting: the whole share is briefly unreachable.
    fs::rename(&dir.path, tmp.path().join("away")).unwrap();
    assert!(scan_dir(&index, &archive, &dir, Utc::now()).is_err());
    assert!(!index.list().unwrap()[0].from_archive);
}

#[cfg(unix)]
#[test]
fn unreadable_project_folder_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = config_dir(&tmp.path().join("claude"), &["a"]);
    let archive = tmp.path().join("archive");
    scan_dir(&index, &archive, &dir, Utc::now()).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let project = dir.path.join("projects/-home-dev-shop-app");
    fs::set_permissions(&project, fs::Permissions::from_mode(0o000)).unwrap();
    let result = scan_dir(&index, &archive, &dir, Utc::now());
    fs::set_permissions(&project, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err());
    assert!(!index.list().unwrap()[0].from_archive);
}

#[test]
fn config_dir_without_projects_yet_is_fine() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    fs::create_dir_all(tmp.path().join("claude")).unwrap();
    let dir = ConfigDir { path: tmp.path().join("claude"), label: "t".into() };
    assert!(scan_dir(&index, &tmp.path().join("archive"), &dir, Utc::now()).is_ok());
}

#[test]
fn failed_archive_copy_is_retried() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    let dir = config_dir(&tmp.path().join("claude"), &["a"]);
    let archive = tmp.path().join("archive");
    fs::write(&archive, "a file where the archive folder should be").unwrap();
    let now = Utc::now();
    scan_dir(&index, &archive, &dir, now).unwrap();
    assert_eq!(index.list().unwrap().len(), 1, "still listed");

    fs::remove_file(&archive).unwrap();
    let later = now + chrono::Duration::seconds(20);
    assert_eq!(scan_dir(&index, &archive, &dir, later).unwrap().parsed, 1);
    let row = index.list().unwrap().remove(0);
    assert!(Path::new(row.archive_path.as_deref().unwrap()).exists());
}
