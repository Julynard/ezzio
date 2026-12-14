use std::fs;

use ezzio_core::paste::save_image;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nmade-up image bytes";

#[test]
fn same_image_stored_once() {
    let tmp = tempfile::tempdir().unwrap();
    let a = save_image(tmp.path(), Some("s1"), PNG, "png").unwrap();
    let b = save_image(tmp.path(), Some("s1"), PNG, "png").unwrap();
    assert_eq!(a, b);
    assert_eq!(fs::read_dir(a.parent().unwrap()).unwrap().count(), 1);
    assert_eq!(fs::read(&a).unwrap(), PNG);
}

#[test]
fn goes_under_session_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let p = save_image(tmp.path(), Some("s1"), PNG, "png").unwrap();
    assert!(p.starts_with(tmp.path().join("attachments").join("s1")));
    let name = p.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(name.len(), 16 + 4, "{name}");
    assert!(name.ends_with(".png"));
    let none = save_image(tmp.path(), None, PNG, "png").unwrap();
    assert!(none.starts_with(tmp.path().join("attachments").join("unsorted")));
}

#[test]
fn rejects_unknown_extension() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(save_image(tmp.path(), None, PNG, "exe").is_err());
    assert!(save_image(tmp.path(), Some("../escape"), PNG, "png").is_err());
}
