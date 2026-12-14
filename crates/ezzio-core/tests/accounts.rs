use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use ezzio_core::accounts::{login_identity, sibling_roots};
use ezzio_core::sources::{find_config_dirs, ConfigDir};

fn oauth(org: &str, name: &str) -> String {
    serde_json::json!({
        "numStartups": 3,
        "oauthAccount": {
            "organizationUuid": org,
            "accountUuid": "acct-1",
            "organizationName": name,
            "emailAddress": "someone@example.com"
        }
    })
    .to_string()
}

#[test]
fn siblings_default_first() {
    let home = tempfile::tempdir().unwrap();
    for d in [".claude-work", ".claude", ".claude-b", ".cache"] {
        fs::create_dir_all(home.path().join(d)).unwrap();
    }
    fs::write(home.path().join(".claude-notes.txt"), "x").unwrap();
    let names: Vec<String> = sibling_roots(home.path())
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec![".claude", ".claude-b", ".claude-work"]);
}

#[test]
fn fresh_dir_with_claude_json_counts() {
    let home = tempfile::tempdir().unwrap();
    let fresh = home.path().join(".claude-work");
    fs::create_dir_all(&fresh).unwrap();
    fs::write(fresh.join(".claude.json"), "{}").unwrap();
    let empty = home.path().join(".claude-empty");
    fs::create_dir_all(&empty).unwrap();
    let found = find_config_dirs(&[fresh.clone(), empty], Duration::from_secs(5));
    assert_eq!(found.iter().map(|d| d.path.clone()).collect::<Vec<PathBuf>>(), vec![fresh]);
}

#[test]
fn identity_from_home_json_for_default_dir() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".claude")).unwrap();
    fs::write(home.path().join(".claude.json"), oauth("org-personal", "Personal")).unwrap();
    let dir = ConfigDir { path: home.path().join(".claude"), label: "x".into() };
    let id = login_identity(&dir).unwrap();
    assert_eq!(id.org, "org-personal");
    assert_eq!(id.org_name.as_deref(), Some("Personal"));
    assert_eq!(id.account_uuid.as_deref(), Some("acct-1"));
}

#[test]
fn identity_from_dir_json_for_other_dirs() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join(".claude-work");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join(".claude.json"), oauth("org-work", "Acme")).unwrap();
    fs::write(home.path().join(".claude.json"), oauth("org-personal", "Personal")).unwrap();
    let id = login_identity(&ConfigDir { path: work, label: "x".into() }).unwrap();
    assert_eq!(id.org, "org-work");
}

#[test]
fn identity_missing_or_unsigned() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join(".claude-work");
    fs::create_dir_all(&work).unwrap();
    let dir = ConfigDir { path: work.clone(), label: "x".into() };
    assert!(login_identity(&dir).is_none(), "no .claude.json");
    fs::write(work.join(".claude.json"), r#"{"numStartups": 1}"#).unwrap();
    assert!(login_identity(&dir).is_none(), "not signed in");
    fs::write(work.join(".claude.json"), r#"{"oauthAccount": {"organiza"#).unwrap();
    assert!(login_identity(&dir).is_none(), "half-written");
}
