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

mod store {
    use chrono::Utc;
    use ezzio_core::accounts::Identity;
    use ezzio_core::index::{FileStamp, Index, IndexedSession};

    fn open() -> (tempfile::TempDir, Index) {
        let tmp = tempfile::tempdir().unwrap();
        let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
        (tmp, index)
    }

    fn id(org: &str, name: &str) -> Identity {
        Identity { org: org.into(), account_uuid: None, org_name: Some(name.into()) }
    }

    fn session_with_org(index: &Index, sid: &str, org: &str) {
        index
            .upsert_session(
                &IndexedSession {
                    id: sid.into(),
                    config_dir: "cfg".into(),
                    path: format!("/p/{sid}.jsonl"),
                    archive_path: None,
                    from_archive: false,
                    project: "p".into(),
                    cwd: None,
                    title: "t".into(),
                    title_is_ai: false,
                    org_ids: vec![org.into()],
                    started_at: None,
                    last_activity: None,
                    prompts: 1,
                    waiting_on_claude: false,
                    background: vec![],
                    current_skill: None,
                    skills_used: vec![],
                    stamp: FileStamp { mtime_ms: 1, size: 1 },
                },
                Utc::now(),
            )
            .unwrap();
    }

    #[test]
    fn two_logins_same_org_make_one_account() {
        let (_t, index) = open();
        let logins = vec![("/h/.claude".to_string(), id("org-p", "Personal")), ("/h/.claude-spike".to_string(), id("org-p", "Personal"))];
        let all = index.accounts(&logins).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].login_dir.as_deref(), Some("/h/.claude"));
        assert_eq!(all[0].extra_dirs, vec!["/h/.claude-spike".to_string()]);
    }

    #[test]
    fn identity_without_login_cannot_be_default() {
        let (_t, index) = open();
        session_with_org(&index, "s1", "org-w");
        let logins = vec![("/h/.claude".to_string(), id("org-p", "Personal"))];
        assert!(index.set_default_account("org-w", &logins).is_err());
        let all = index.accounts(&logins).unwrap();
        let w = all.iter().find(|a| a.org == "org-w").unwrap();
        assert!(w.login_dir.is_none() && !w.is_default);
        assert!(all.iter().find(|a| a.org == "org-p").unwrap().is_default, "the first account with a login");
    }

    #[test]
    fn names_from_store_then_org_name_then_id() {
        let (_t, index) = open();
        session_with_org(&index, "s1", "abcd1234-x");
        let logins = vec![("/h/.claude".to_string(), id("org-p", "Personal Org"))];
        let all = index.accounts(&logins).unwrap();
        assert_eq!(all.iter().find(|a| a.org == "org-p").unwrap().name, "Personal Org");
        assert_eq!(all.iter().find(|a| a.org == "abcd1234-x").unwrap().name, "Account abcd");
        index.set_account("org-p", "Home", "#4CC38A").unwrap();
        let p = index.accounts(&logins).unwrap().into_iter().find(|a| a.org == "org-p").unwrap();
        assert_eq!((p.name.as_str(), p.color.as_str(), p.letter.as_str()), ("Home", "#4CC38A", "H"));
    }

    #[test]
    fn default_falls_back_when_its_login_is_gone() {
        let (_t, index) = open();
        let both = vec![("/h/.claude".to_string(), id("org-p", "P")), ("/h/.claude-work".to_string(), id("org-w", "W"))];
        index.set_default_account("org-w", &both).unwrap();
        assert!(index.accounts(&both).unwrap().iter().find(|a| a.org == "org-w").unwrap().is_default);
        let only_p = vec![("/h/.claude".to_string(), id("org-p", "P"))];
        assert!(index.accounts(&only_p).unwrap().iter().find(|a| a.org == "org-p").unwrap().is_default);
    }
}
