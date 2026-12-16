use ezzio_core::index::Index;
use ezzio_core::trust::{Choice, Watch};

const DIALOG: &str = include_str!("fixtures/trust/conpty-dialog.txt");
// Hand-made in the same ConPTY style: the question that must never be answered.
const BYPASS: &str = include_str!("fixtures/trust/conpty-bypass.txt");

#[test]
fn finds_the_question_and_its_folder_in_conpty_output() {
    let mut w = Watch::default();
    // Output arrives in pieces, sometimes in the middle of an escape sequence.
    let mut found = None;
    let bytes: Vec<char> = DIALOG.chars().collect();
    for chunk in bytes.chunks(37) {
        if let Some(f) = w.feed(&chunk.iter().collect::<String>()) {
            assert!(found.is_none(), "reported once");
            found = Some(f);
        }
    }
    assert_eq!(found.as_deref(), Some("/home/me/shop-web"));
    assert_eq!(w.asked(), Some("/home/me/shop-web"));
}

#[test]
fn follows_the_selection() {
    // Before Down is pressed, "No, exit" is selected.
    let first = &DIALOG[..DIALOG.find("\x1b[14;2H \x1b[1CNo, exit").unwrap()];
    let mut w = Watch::default();
    w.feed(first);
    assert_eq!(w.selected(), Some(Choice::No));
    w.feed(&DIALOG[first.len()..]);
    assert_eq!(w.selected(), Some(Choice::Yes));
    w.done();
    assert_eq!(w.selected(), None);
    assert_eq!(w.feed(DIALOG), None, "never again once done");
}

#[test]
fn bypass_warning_is_never_matched() {
    let mut w = Watch::default();
    assert_eq!(w.feed(BYPASS), None);
    assert_eq!(w.asked(), None);
    assert_eq!(w.selected(), None);
}

#[test]
fn stops_looking_after_the_start() {
    let mut w = Watch::default();
    w.feed(&"x".repeat(300 * 1024));
    assert_eq!(w.feed(DIALOG), None);
}

#[test]
fn trusted_folders_are_kept_per_config_folder() {
    let dir = tempfile::tempdir().unwrap();
    let i = Index::open(&dir.path().join("t.db")).unwrap();
    assert!(!i.is_trusted("/w", "/home/me").unwrap());
    i.trust_folder("/w", "/home/me").unwrap();
    i.trust_folder("/w", "/home/me").unwrap();
    assert!(i.is_trusted("/w", "/home/me").unwrap());
    assert!(!i.is_trusted("/p", "/home/me").unwrap());
    i.forget_trusted("/w", "/home/me").unwrap();
    assert!(!i.is_trusted("/w", "/home/me").unwrap());
}
