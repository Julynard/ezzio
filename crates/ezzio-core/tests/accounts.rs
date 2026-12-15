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
                    skill_uses: Default::default(),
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
    fn pending_name_applies_once_signed_in() {
        let (_t, index) = open();
        index.set_pending_account_name("/h/.claude-work", "Work").unwrap();
        let logins = vec![("/h/.claude".to_string(), id("org-p", "P")), ("/h/.claude-work".to_string(), id("org-w", "Acme Corp"))];
        let w = index.accounts(&logins).unwrap().into_iter().find(|a| a.org == "org-w").unwrap();
        assert_eq!(w.name, "Work");
    }

    #[test]
    fn email_like_org_names_are_not_used() {
        let (_t, index) = open();
        let logins = vec![("/h/.claude".to_string(), id("org-p1234", "someone@example.com's Organization"))];
        let a = index.accounts(&logins).unwrap().remove(0);
        assert_eq!(a.name, "Account org-");
        assert!(!a.name.contains('@'));
    }

    #[test]
    fn pending_name_does_not_rename_an_account_that_already_had_a_login() {
        let (_t, index) = open();
        index.set_pending_account_name("/h/.claude-work", "Work").unwrap();
        // The new folder signed in to the same org as the existing one.
        let logins = vec![("/h/.claude".to_string(), id("org-p", "Home")), ("/h/.claude-work".to_string(), id("org-p", "Home"))];
        assert_eq!(index.accounts(&logins).unwrap()[0].name, "Home");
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

mod add {
    use ezzio_core::accounts::{add_account_plan, AddAccount};

    fn plan(name: &str, setup: bool, sessions: bool, existing: &[&str]) -> ezzio_core::accounts::AddPlan {
        let existing: Vec<String> = existing.iter().map(|s| s.to_string()).collect();
        add_account_plan("/home/dev", "/home/dev/.claude", &existing, &AddAccount { name: name.into(), share_setup: setup, share_sessions: sessions }, &["skills", "CLAUDE.md", "settings.json"]).unwrap()
    }

    #[test]
    fn slug_and_argument_lists_are_safe() {
        let p = plan("Work; rm -rf ~ `x` $(id)", false, false, &[]);
        assert_eq!(p.dir, "/home/dev/.claude-work-rm-rf-x-id");
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.steps[0].argv, vec!["mkdir", "-p", "/home/dev/.claude-work-rm-rf-x-id"]);
        assert!(add_account_plan("/home/dev", "/home/dev/.claude", &[], &AddAccount { name: " ; ".into(), share_setup: false, share_sessions: false }, &[]).is_err());
    }

    #[test]
    fn slug_is_unique() {
        let p = plan("Work", false, false, &["/home/dev/.claude-work", "/home/dev/.claude-work-2"]);
        assert_eq!(p.dir, "/home/dev/.claude-work-3");
    }

    #[test]
    fn sharing_steps_only_when_asked() {
        let p = plan("Work", true, true, &[]);
        let argvs: Vec<Vec<&str>> = p.steps.iter().map(|s| s.argv.iter().map(String::as_str).collect()).collect();
        assert_eq!(
            argvs,
            vec![
                vec!["mkdir", "-p", "/home/dev/.claude-work"],
                vec!["ln", "-s", "/home/dev/.claude/skills", "/home/dev/.claude-work/skills"],
                vec!["ln", "-s", "/home/dev/.claude/CLAUDE.md", "/home/dev/.claude-work/CLAUDE.md"],
                vec!["cp", "-n", "/home/dev/.claude/settings.json", "/home/dev/.claude-work/settings.json"],
                vec!["ln", "-s", "/home/dev/.claude/projects", "/home/dev/.claude-work/projects"],
            ]
        );
        assert!(p.steps.iter().all(|s| !s.label.is_empty()));
    }
}

mod resume {
    use std::fs;

    use ezzio_core::accounts::{copy_for_resume, resume_as, ResumeAs};

    #[test]
    fn direct_when_file_already_there() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("a/projects/-home-dev-shop/s1.jsonl");
        let target = t.path().join("b");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "x").unwrap();
        fs::create_dir_all(target.join("projects/-home-dev-shop")).unwrap();
        fs::write(target.join("projects/-home-dev-shop/s1.jsonl"), "x").unwrap();
        assert_eq!(resume_as(&src, "-home-dev-shop", &target), ResumeAs::Direct);
    }

    #[test]
    fn copy_first_when_not_shared_and_never_overwrite() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("a/projects/-home-dev-shop/s1.jsonl");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "original").unwrap();
        let target = t.path().join("b");
        let plan = resume_as(&src, "-home-dev-shop", &target);
        let to = target.join("projects/-home-dev-shop/s1.jsonl");
        assert_eq!(plan, ResumeAs::CopyFirst { from: src.clone(), to: to.clone() });
        copy_for_resume(&src, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "original");
        assert_eq!(fs::read_to_string(&src).unwrap(), "original", "source untouched");
        fs::write(&src, "changed").unwrap();
        assert!(copy_for_resume(&src, &to).is_err(), "an existing copy is never overwritten");
        assert_eq!(fs::read_to_string(&to).unwrap(), "original");
    }
}

mod copies {
    use std::fs;
    use std::time::{Duration, SystemTime};

    use ezzio_core::accounts::copy_is_stale;

    #[test]
    fn an_older_copy_is_stale() {
        let t = tempfile::tempdir().unwrap();
        let (orig, copy) = (t.path().join("o.jsonl"), t.path().join("c.jsonl"));
        fs::write(&orig, "a").unwrap();
        fs::write(&copy, "a").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options().write(true).open(&copy).unwrap().set_modified(old).unwrap();
        assert!(copy_is_stale(&orig, &copy));
        fs::File::options().write(true).open(&orig).unwrap().set_modified(old - Duration::from_secs(60)).unwrap();
        assert!(!copy_is_stale(&orig, &copy));
    }
}

mod folder_rules {
    use ezzio_core::accounts::{normalize_folder, Identity};
    use ezzio_core::index::Index;

    fn open() -> (tempfile::TempDir, Index) {
        let tmp = tempfile::tempdir().unwrap();
        let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
        (tmp, index)
    }

    fn logins() -> Vec<(String, Identity)> {
        let id = |org: &str| Identity { org: org.into(), account_uuid: None, org_name: None };
        vec![("/home/dev/.claude".to_string(), id("org-personal")), ("/home/dev/.claude-work".to_string(), id("org-work"))]
    }

    const HOME: Option<&str> = Some("/home/dev");

    #[test]
    fn normalize_expands_home_and_drops_trailing_slash() {
        assert_eq!(normalize_folder("~/repos/", HOME).as_deref(), Some("/home/dev/repos"));
        assert_eq!(normalize_folder("  /srv/x  ", HOME).as_deref(), Some("/srv/x"));
        assert_eq!(normalize_folder("~", HOME).as_deref(), Some("/home/dev"));
        assert_eq!(normalize_folder("~/repos", None), None, "no home to expand");
        assert_eq!(normalize_folder("repos", HOME), None, "relative");
        assert_eq!(normalize_folder("/", HOME), None, "the whole disk");
        assert_eq!(normalize_folder("", HOME), None);
    }

    #[test]
    fn folders_under_the_rule_use_its_account() {
        let (_t, index) = open();
        index.set_folder_rule("~/repos", "org-work", &logins(), HOME).unwrap();
        let rules = index.folder_rules().unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].folder, "/home/dev/repos");
        let pick = |cwd: &str| index.account_for_folder(cwd, &logins(), HOME).unwrap();
        assert_eq!(pick("/home/dev/repos").as_deref(), Some("org-work"));
        assert_eq!(pick("/home/dev/repos/site/app").as_deref(), Some("org-work"));
        assert_eq!(pick("~/repos/site").as_deref(), Some("org-work"));
        assert_eq!(pick("/home/dev/repos-old"), None, "a sibling name is not under it");
        assert_eq!(pick("/home/dev/personal/x"), None);
        assert_eq!(pick(""), None, "blank = home folder");
    }

    #[test]
    fn longest_rule_wins() {
        let (_t, index) = open();
        index.set_folder_rule("/home/dev/repos", "org-work", &logins(), HOME).unwrap();
        index.set_folder_rule("/home/dev/repos/mine", "org-personal", &logins(), HOME).unwrap();
        let pick = |cwd: &str| index.account_for_folder(cwd, &logins(), HOME).unwrap();
        assert_eq!(pick("/home/dev/repos/mine/x").as_deref(), Some("org-personal"));
        assert_eq!(pick("/home/dev/repos/theirs").as_deref(), Some("org-work"));
    }

    #[test]
    fn rule_for_an_account_without_login_is_refused_and_ignored() {
        let (_t, index) = open();
        assert!(index.set_folder_rule("/home/dev/repos", "org-gone", &logins(), HOME).is_err());
        index.set_folder_rule("/home/dev/repos", "org-work", &logins(), HOME).unwrap();
        // The work folder signs out: its rule stays but no longer applies.
        let only_personal = vec![logins().remove(0)];
        assert_eq!(index.account_for_folder("/home/dev/repos/x", &only_personal, HOME).unwrap(), None);
    }

    #[test]
    fn setting_again_replaces_and_remove_deletes() {
        let (_t, index) = open();
        assert!(index.set_folder_rule("repos", "org-work", &logins(), HOME).is_err());
        index.set_folder_rule("/home/dev/repos", "org-work", &logins(), HOME).unwrap();
        index.set_folder_rule("~/repos/", "org-personal", &logins(), HOME).unwrap();
        let rules = index.folder_rules().unwrap();
        assert_eq!((rules.len(), rules[0].org.as_str()), (1, "org-personal"));
        index.remove_folder_rule("/home/dev/repos").unwrap();
        assert!(index.folder_rules().unwrap().is_empty());
    }
}
