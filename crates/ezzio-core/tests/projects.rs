use std::fs;
use std::path::Path;
use std::process::Command;

use ezzio_core::projects::{
    classify, email_is_personal, parse_gh_hosts, parse_probe, parse_prs, parse_ssh_config, stdin_script, HostKind, SshHost, PROBE,
};

fn lines(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

fn ssh() -> Vec<SshHost> {
    parse_ssh_config(&lines(
        "Host github-personal\n  HostName github.com\n  IdentityFile ~/.ssh/id_ed25519_github_personal\n\
         Host company-git\n  HostName git.example.com\n  Port 7999\n\
         Host *\n  AddKeysToAgent yes\n\
         Host gitlab-personal gl\n  HostName gitlab.com\n",
    ))
}

#[test]
fn ssh_config_keeps_exact_names_only() {
    let s = ssh();
    let names: Vec<&str> = s.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(names, ["github-personal", "company-git", "gitlab-personal", "gl"]);
    assert_eq!(s[0].hostname.as_deref(), Some("github.com"));
    assert_eq!(s[0].identity.as_deref(), Some("~/.ssh/id_ed25519_github_personal"));
    assert_eq!(s[1].port, Some(7999));
}

#[test]
fn gh_hosts_skips_token_lines() {
    let g = parse_gh_hosts(&lines(
        "github.com:\n    users:\n        work-user:\n            oauth_token: x\n    user: work-user\n    oauth_token: y\n    git_protocol: ssh\n",
    ));
    assert_eq!(g, vec![("github.com".to_string(), "work-user".to_string())]);
}

#[test]
fn classify_ssh_alias() {
    let r = classify("git@github-personal:personal-user/shop-app.git", &ssh(), &[]).unwrap();
    assert_eq!(r.kind, HostKind::GitHub);
    assert_eq!(r.hostname, "github.com");
    assert_eq!(r.path, "personal-user/shop-app");
    assert_eq!(r.account_key, "ssh:github-personal");
    assert_eq!(r.account_name, "github-personal");
    assert!(r.how.contains("SSH alias github-personal"), "{}", r.how);
    assert!(r.how.contains("id_ed25519_github_personal"), "{}", r.how);
    assert_eq!(r.web_url.as_deref(), Some("https://github.com/personal-user/shop-app"));
    assert_eq!(r.pr_repo.as_deref(), Some("github.com/personal-user/shop-app"));
}

#[test]
fn classify_default_key_with_gh_login() {
    let gh = vec![("github.com".to_string(), "work-user".to_string())];
    let r = classify("git@github.com:acme-org/inventory-web.git", &ssh(), &gh).unwrap();
    assert_eq!(r.account_key, "default:github.com");
    assert_eq!(r.account_name, "work-user");
    assert!(r.how.contains("default github.com"), "{}", r.how);
}

#[test]
fn classify_bitbucket_server() {
    let r = classify("ssh://git@company-git:7999/cp/client-portal.git", &ssh(), &[]).unwrap();
    assert_eq!(r.kind, HostKind::BitbucketServer);
    assert_eq!(r.account_key, "ssh:company-git");
    assert_eq!(r.web_url.as_deref(), Some("https://git.example.com/projects/CP/repos/client-portal"));
    assert_eq!(r.pr_repo, None);
}

#[test]
fn classify_https_and_gitlab() {
    let r = classify("https://someone@gitlab.com/group/sub/app", &[], &[]).unwrap();
    assert_eq!(r.kind, HostKind::GitLab);
    assert_eq!(r.path, "group/sub/app");
    assert_eq!(r.account_key, "default:gitlab.com");
    assert!(r.how.contains("HTTPS"), "{}", r.how);
    assert_eq!(r.web_url.as_deref(), Some("https://gitlab.com/group/sub/app"));
    let b = classify("https://bitbucket.org/team/site.git", &[], &[]).unwrap();
    assert_eq!(b.kind, HostKind::Bitbucket);
}

#[test]
fn classify_local_path_is_none() {
    assert!(classify("/srv/git/thing.git", &[], &[]).is_none());
    assert!(classify("file:///srv/git/thing.git", &[], &[]).is_none());
    assert!(classify("", &[], &[]).is_none());
}

#[test]
fn personal_email_domains() {
    assert!(email_is_personal("me@gmail.com"));
    assert!(email_is_personal("12+me@users.noreply.github.com"));
    assert!(email_is_personal("me@yahoo.co.uk"));
    assert!(!email_is_personal("me@company.com"));
}

#[test]
fn prs_output() {
    let p = parse_prs("github.com/a/b\t2\ngithub.com/c/d\t?\n");
    assert_eq!(p["github.com/a/b"], Some(2));
    assert_eq!(p["github.com/c/d"], None);
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@company.com", "-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("XDG_CONFIG_HOME", "/nonexistent")
        .output()
        .unwrap();
    assert!(ok.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&ok.stderr));
}

/// Runs PROBE with the folders on stdin, one per line, as the app does.
fn run_probe(dirs: &[std::path::PathBuf], home: &Path) -> String {
    use std::io::Write;
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(stdin_script(PROBE))
        .env("HOME", home)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("XDG_CONFIG_HOME", "/nonexistent")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let input: String = dirs.iter().map(|d| format!("{}\n", d.display())).collect();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn probe_hides_credentials_in_remote_urls() {
    let f = parse_probe("@/r\nexists 1\ntop /r\nurl https://x-access-token:hunter2@github.com/o/r.git\n@/s\nexists 1\ntop /s\nurl https://me@gitlab.com/o/s\n");
    assert_eq!(f.probes[0].url.as_deref(), Some("https://github.com/o/r.git"));
    assert_eq!(f.probes[1].url.as_deref(), Some("https://me@gitlab.com/o/s"), "a user name alone is kept");
}

#[test]
fn probe_real_repos() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/config"), "Host gh-me\n  HostName github.com\n").unwrap();
    fs::create_dir_all(home.join(".config/gh")).unwrap();
    fs::write(home.join(".config/gh/hosts.yml"), "github.com:\n    oauth_token: SECRET\n    user: me\n").unwrap();

    // A bare "remote", and a clone of it that is one commit ahead with one change.
    let origin = t.path().join("origin.git");
    fs::create_dir(&origin).unwrap();
    git(&origin, &["init", "--bare", "-q"]);
    let repo = t.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("AGENTS.md"), "x").unwrap();
    fs::write(repo.join("CLAUDE.md"), "@AGENTS.md\n").unwrap();
    fs::write(repo.join(".gitignore"), ".env\n.audit/\n.claude/settings.local.json\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    git(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    fs::write(repo.join("b"), "b").unwrap();
    git(&repo, &["add", "b"]);
    git(&repo, &["commit", "-qm", "two"]);
    fs::write(repo.join("c"), "c").unwrap();
    git(&repo, &["config", "user.email", "me@gmail.com"]);
    fs::create_dir(repo.join("sub")).unwrap();

    let empty = t.path().join("empty");
    fs::create_dir(&empty).unwrap();
    git(&empty, &["init", "-q"]);

    let detached = t.path().join("detached");
    fs::create_dir(&detached).unwrap();
    git(&detached, &["init", "-q"]);
    git(&detached, &["commit", "-q", "--allow-empty", "-m", "x"]);
    git(&detached, &["checkout", "-q", "--detach"]);

    let plain = t.path().join("a b'c");
    fs::create_dir(&plain).unwrap();
    let missing = t.path().join("gone");

    let dirs = [repo.join("sub"), empty.clone(), detached.clone(), plain.clone(), missing.clone()];
    // A stale index entry: git status would rewrite the index unless told not to.
    let index = repo.join(".git/index");
    let before = fs::metadata(&index).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(repo.join("b"), "b").unwrap();
    let text = run_probe(&dirs, &home);
    assert_eq!(fs::metadata(&index).unwrap().modified().unwrap(), before, "the probe must not write the index");
    assert!(!text.contains("SECRET"), "token leaked");
    let f = parse_probe(&text);
    assert_eq!(f.probes.len(), 5);
    // Git Bash on Windows writes the same folder its own way (`/tmp/…/home`).
    #[cfg(unix)]
    assert_eq!(f.home.as_deref(), Some(home.to_str().unwrap()));
    #[cfg(windows)]
    assert!(f.home.as_deref().is_some_and(|h| h.ends_with("/home")), "{:?}", f.home);
    assert_eq!(f.ssh[0].alias, "gh-me");
    assert_eq!(f.gh, vec![("github.com".to_string(), "me".to_string())]);

    let r = &f.probes[0];
    assert_eq!(r.dir, repo.join("sub").to_str().unwrap());
    assert!(r.exists);
    // Compared as real folders: git on Windows prints `C:/…` and long names.
    assert_eq!(fs::canonicalize(r.top.as_deref().unwrap()).unwrap(), fs::canonicalize(&repo).unwrap());
    assert_eq!(r.url.as_deref(), Some(origin.to_str().unwrap()));
    assert_eq!(r.email.as_deref(), Some("me@gmail.com"));
    assert_eq!(r.branch.as_deref(), Some("main"));
    assert!(r.upstream);
    assert_eq!((r.ahead, r.behind, r.changed), (1, 0, 1));
    assert_eq!(r.commits, Some(2));
    assert_eq!(r.ai, [true, true, false, false, true]);

    let e = &f.probes[1];
    assert!(e.top.is_some());
    assert_eq!(e.commits, None);
    assert_eq!(e.branch.as_deref(), Some("main"));
    assert!(!e.upstream);

    let d = &f.probes[2];
    assert_eq!(d.branch.as_deref().map(str::len), Some(7), "short hash when detached");

    let p = &f.probes[3];
    assert_eq!(p.dir, plain.to_str().unwrap());
    assert!(p.exists);
    assert!(p.top.is_none());

    assert!(!f.probes[4].exists);
}

// ---- Task 2: assembly, database, new folders ----

use chrono::{TimeZone, Utc};
use ezzio_core::index::{FileStamp, Index, IndexedSession};
use ezzio_core::projects::{assemble, create_project_dir, next_free_name, valid_project_name, Folder, Inputs, PlaceFacts, Probe};
use std::collections::{HashMap, HashSet};

const WSL: &str = r"\\wsl.localhost\Ubuntu\home\me\.claude";

fn folder(cwd: &str) -> Folder {
    Folder { cwd: cwd.into(), config_dir: WSL.into(), last: None }
}

fn probe(dir: &str, top: Option<&str>, url: Option<&str>, email: Option<&str>) -> Probe {
    Probe {
        dir: dir.into(),
        exists: true,
        top: top.map(Into::into),
        url: url.map(Into::into),
        email: email.map(Into::into),
        branch: Some("main".into()),
        ..Default::default()
    }
}

fn facts(probes: Vec<Probe>) -> HashMap<String, PlaceFacts> {
    let ssh = parse_ssh_config(&lines("Host gh-me\n HostName github.com\nHost gh-work\n HostName github.com\nHost box\n HostName 10.0.0.2\n"));
    let gh = vec![("github.com".to_string(), "worker".to_string())];
    HashMap::from([("Ubuntu".to_string(), PlaceFacts { probes, home: Some("/home/me".into()), ssh, gh })])
}

struct Setup {
    folders: Vec<Folder>,
    facts: HashMap<String, PlaceFacts>,
    labels: HashMap<String, String>,
    ok: HashSet<String>,
}

impl Setup {
    fn run(&self) -> (Vec<ezzio_core::projects::Project>, Vec<ezzio_core::projects::GitAccount>) {
        let (prs, made) = (HashMap::new(), HashSet::from(["/home/me/new".to_string()]));
        assemble(&Inputs { folders: &self.folders, facts: &self.facts, prs: &prs, labels: &self.labels, email_ok: &self.ok, made: &made })
    }
}

fn setup() -> Setup {
    Setup {
        folders: vec![folder("/home/me/shop/web"), folder("/home/me/shop"), folder("/home/me/work"), folder("/home/me/work2"), folder("/home/me/new")],
        facts: facts(vec![
            probe("/home/me/shop/web", Some("/home/me/shop"), Some("git@gh-me:me/shop.git"), Some("me@gmail.com")),
            probe("/home/me/shop", Some("/home/me/shop"), Some("git@gh-me:me/shop.git"), Some("me@gmail.com")),
            probe("/home/me/work", Some("/home/me/work"), Some("git@gh-work:acme/work.git"), Some("me@gmail.com")),
            probe("/home/me/work2", Some("/home/me/work2"), Some("git@gh-work:acme/work2.git"), Some("me@acme.com")),
            probe("/home/me/new", None, None, None),
        ]),
        labels: HashMap::from([("ssh:gh-me".to_string(), "personal".to_string()), ("ssh:gh-work".to_string(), "work".to_string())]),
        ok: HashSet::new(),
    }
}

#[test]
fn folders_in_one_repo_merge() {
    let (p, _) = setup().run();
    let paths: Vec<&str> = p.iter().map(|x| x.path.as_str()).collect();
    assert_eq!(paths, ["/home/me/shop", "/home/me/work", "/home/me/work2", "/home/me/new"]);
    assert_eq!(p[0].name, "shop");
    assert_eq!(p[0].folders, ["/home/me/shop/web", "/home/me/shop"]);
    assert_eq!(p[0].place, "Ubuntu");
    assert!(p[0].probed && p[0].git);
    assert!(p[3].made && !p[3].git);
}

#[test]
fn email_mismatch_both_ways_and_suggestion() {
    let mut s = setup();
    let (p, _) = s.run();
    assert_eq!(p[0].mismatch, None, "personal repo, personal email");
    assert_eq!(p[1].mismatch.as_deref(), Some("work-personal"));
    assert_eq!(p[1].suggest_email.as_deref(), Some("me@acme.com"));
    assert_eq!(p[2].mismatch, None);
    s.labels.insert("ssh:gh-me".into(), "work".into());
    s.labels.insert("ssh:gh-work".into(), "personal".into());
    let (p, _) = s.run();
    assert_eq!(p[2].mismatch.as_deref(), Some("personal-work"));
    assert_eq!(p[2].suggest_email.as_deref(), Some("me@gmail.com"));
    s.ok.insert("/home/me/work2".into());
    assert_eq!(s.run().0[2].mismatch, None, "It's fine hides it");
}

#[test]
fn accounts_found() {
    let (_, a) = setup().run();
    let keys: Vec<(&str, Option<&str>)> = a.iter().map(|x| (x.key.as_str(), x.label.as_deref())).collect();
    assert!(keys.contains(&("ssh:gh-me", Some("personal"))), "{keys:?}");
    assert!(keys.contains(&("ssh:gh-work", Some("work"))), "{keys:?}");
    assert!(keys.contains(&("default:github.com", None)), "gh login: {keys:?}");
    assert!(!keys.iter().any(|(k, _)| *k == "ssh:box"), "not a git host");
    let login = a.iter().find(|x| x.key == "default:github.com").unwrap();
    assert_eq!(login.name, "worker");
    assert_eq!(login.via, "gh login");
}

#[test]
fn unprobed_project_still_listed() {
    let mut s = setup();
    s.facts.clear();
    let (p, _) = s.run();
    assert_eq!(p.len(), 5);
    assert!(!p[0].probed);
}

#[test]
fn new_folder_names() {
    assert!(valid_project_name("ezzio-project"));
    assert!(valid_project_name("a.b_c-1"));
    for bad in ["", ".", "..", "a/b", "a\\b", "a b", &"x".repeat(101)] {
        assert!(!valid_project_name(bad), "{bad}");
    }
    let t = tempfile::tempdir().unwrap();
    fs::create_dir(t.path().join("ezzio-project")).unwrap();
    fs::create_dir(t.path().join("ezzio-project-2")).unwrap();
    assert_eq!(next_free_name(t.path(), "ezzio-project").unwrap(), "ezzio-project-3");
    assert_eq!(create_project_dir(t.path(), "ezzio-project").unwrap(), "ezzio-project-3");
    assert!(t.path().join("ezzio-project-3").is_dir());
    assert_eq!(create_project_dir(t.path(), "fresh").unwrap(), "fresh");
    assert!(create_project_dir(&t.path().join("nope"), "x").is_err());
    assert!(create_project_dir(t.path(), "../x").is_err());
}

fn session(id: &str, cwd: &str, dir: &str, hour: u32) -> IndexedSession {
    IndexedSession {
        id: id.into(),
        config_dir: dir.into(),
        path: format!("/s/{id}.jsonl"),
        archive_path: None,
        from_archive: false,
        project: "p".into(),
        cwd: Some(cwd.into()),
        title: "t".into(),
        title_is_ai: false,
        org_ids: vec![],
        started_at: None,
        last_activity: Some(Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).unwrap()),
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
fn db_folders_once_each_newest_first() {
    let t = tempfile::tempdir().unwrap();
    let i = Index::open(&t.path().join("e.db")).unwrap();
    let now = Utc::now();
    i.upsert_session(&session("a", "/home/me/repo", "work-dir", 9), now).unwrap();
    i.upsert_session(&session("b", "/home/me/repo", "personal-dir", 11), now).unwrap();
    i.upsert_session(&session("c", "/home/me/other", "work-dir", 10), now).unwrap();
    i.upsert_session(&session("d", "/tmp/claude-1000/x", "work-dir", 12), now).unwrap();
    i.upsert_session(&session("e", "/tmp", "work-dir", 12), now).unwrap();
    i.upsert_session(&session("f", r"C:\Users\me\AppData\Local\Temp\x", "w", 12), now).unwrap();
    let f = i.project_folders().unwrap();
    let got: Vec<(&str, &str)> = f.iter().map(|x| (x.cwd.as_str(), x.config_dir.as_str())).collect();
    assert_eq!(got, [("/home/me/repo", "personal-dir"), ("/home/me/other", "work-dir")]);
}

#[test]
fn db_labels_ok_and_made() {
    let t = tempfile::tempdir().unwrap();
    let i = Index::open(&t.path().join("e.db")).unwrap();
    i.set_git_label("ssh:a", Some("work")).unwrap();
    i.set_git_label("ssh:b", Some("personal")).unwrap();
    i.set_git_label("ssh:b", None).unwrap();
    assert!(i.set_git_label("ssh:c", Some("boss")).is_err());
    assert_eq!(i.git_labels().unwrap(), HashMap::from([("ssh:a".to_string(), "work".to_string())]));
    i.set_email_ok("/home/me/w").unwrap();
    assert!(i.email_ok().unwrap().contains("/home/me/w"));
    i.add_made_project("/home/me/new", WSL).unwrap();
    assert!(i.made_projects().unwrap().contains("/home/me/new"));
}

#[test]
fn stdin_script_gives_lines_as_arguments() {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(stdin_script(r#"printf '[%s]' "$@"; printf '%s' "$#""#));
    let out = ezzio_core::sources::output_with_input(cmd, b"/a b/it's\n[x]*\n".to_vec(), std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "[/a b/it's][[x]*]2");
}

// ---- Part 2: Connect to ----

use ezzio_core::projects::{connect_steps, new_repo_page, remote_url, secret_files, url_matches, Step, FIRST_FILES};

fn sh_run(script: &str, args: &[String]) -> (bool, String) {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(stdin_script(script))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("XDG_CONFIG_HOME", "/nonexistent")
        .env("GIT_AUTHOR_NAME", "T").env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T").env("GIT_COMMITTER_EMAIL", "t@example.com");
    let input: String = args.iter().map(|a| format!("{a}\n")).collect();
    let out = ezzio_core::sources::output_with_input(cmd, input.into_bytes(), std::time::Duration::from_secs(20)).unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn steps_depend_on_what_is_there() {
    let labels = |s: Vec<Step>| s.iter().map(|x| x.label()).collect::<Vec<_>>();
    assert_eq!(
        labels(connect_steps(false, false, Some(("me/shop".into(), true)), "git@gh-me:me/shop.git")),
        ["git init -b main", "git add -A && git commit -m \"First commit\"", "gh repo create me/shop --private", "git remote add origin git@gh-me:me/shop.git", "git push -u origin HEAD"]
    );
    assert_eq!(labels(connect_steps(true, false, None, "u")), ["git add -A && git commit -m \"First commit\"", "git remote add origin u", "git push -u origin HEAD"]);
    assert_eq!(labels(connect_steps(true, true, Some(("x".into(), false)), "u")), ["gh repo create x --public", "git remote add origin u", "git push -u origin HEAD"]);
}

#[test]
fn first_files_lists_without_changing_the_folder() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("plain");
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(d.join("src/main.rs"), "x").unwrap();
    fs::write(d.join(".gitignore"), "target/\n").unwrap();
    fs::create_dir(d.join("target")).unwrap();
    fs::write(d.join("target/out"), "x").unwrap();
    let (ok, out) = sh_run(FIRST_FILES, &[d.display().to_string()]);
    assert!(ok, "{out}");
    let mut files: Vec<&str> = out.split('\0').filter(|x| !x.is_empty()).collect();
    files.sort();
    assert_eq!(files, [".gitignore", "src/main.rs"]);
    assert!(!d.join(".git").exists(), "nothing created");

    let r = t.path().join("repo");
    fs::create_dir(&r).unwrap();
    git(&r, &["init", "-q"]);
    fs::write(r.join("a"), "a").unwrap();
    let (_, out) = sh_run(FIRST_FILES, &[r.display().to_string()]);
    assert_eq!(out.split('\0').filter(|x| !x.is_empty()).collect::<Vec<_>>(), ["a"]);

    // Names git would escape come out as they are, so the secret check sees them.
    let n = t.path().join("odd");
    fs::create_dir_all(n.join("données")).unwrap();
    fs::write(n.join("données/.env"), "S=1").unwrap();
    // Windows doesn't allow `"` in a file name.
    #[cfg(unix)]
    fs::write(n.join("say \"hi\".txt"), "x").unwrap();
    let (_, out) = sh_run(FIRST_FILES, &[n.display().to_string()]);
    let files: Vec<String> = out.split('\0').filter(|x| !x.is_empty()).map(str::to_string).collect();
    #[cfg(unix)]
    assert!(files.contains(&"say \"hi\".txt".to_string()), "{files:?}");
    assert_eq!(secret_files(&files), ["données/.env"]);
}

#[test]
fn secrets_block_the_first_commit() {
    let f = |v: &[&str]| secret_files(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(f(&[".env", "a/.env.local", "k.pem", "ssh/id_ed25519", "x.key"]), [".env", "a/.env.local", "k.pem", "ssh/id_ed25519", "x.key"]);
    assert!(f(&[".env.example", ".env.sample", "id_ed25519.pub", "src/env.rs", "keys.md"]).is_empty());
}

#[test]
fn remote_urls_and_pages() {
    assert_eq!(remote_url(HostKind::GitHub, "ssh:github-personal", "me", "shop"), "git@github-personal:me/shop.git");
    assert_eq!(remote_url(HostKind::GitHub, "ssh", "me", "shop"), "git@github.com:me/shop.git");
    assert_eq!(remote_url(HostKind::GitHub, "https", "me", "shop"), "https://github.com/me/shop.git");
    assert_eq!(new_repo_page(HostKind::GitLab), "https://gitlab.com/projects/new");
    let s = ssh();
    assert!(url_matches("git@gitlab-personal:me/x.git", HostKind::GitLab, &s));
    assert!(!url_matches("git@github-personal:me/x.git", HostKind::GitLab, &s));
    assert!(url_matches("https://bitbucket.org/me/x.git", HostKind::Bitbucket, &s));
    assert!(url_matches("ssh://git@company-git:7999/cp/x.git", HostKind::Bitbucket, &s));
    assert!(!url_matches("/srv/x.git", HostKind::GitHub, &s));
    // The host itself, not a name that only contains it.
    assert!(!url_matches("https://github.com.evil.example/me/x.git", HostKind::GitHub, &s));
    assert!(!url_matches("https://any.example/scm/p/r.git", HostKind::Bitbucket, &s));
    assert!(!url_matches("-tgithub:a/b", HostKind::GitHub, &s));
    assert!(url_matches("https://github.com/me/x.git", HostKind::GitHub, &s));
}

#[test]
fn connect_steps_run_on_a_folder_with_odd_name() {
    let t = tempfile::tempdir().unwrap();
    let remote = t.path().join("remote.git");
    fs::create_dir(&remote).unwrap();
    git(&remote, &["init", "--bare", "-q"]);
    let d = t.path().join("a b'c");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("README.md"), "hi").unwrap();
    for step in connect_steps(false, false, None, remote.to_str().unwrap()) {
        let (ok, out) = sh_run(step.script(), &step.args(d.to_str().unwrap()));
        assert!(ok, "{}: {out}", step.label());
    }
    let log = Command::new("git").args(["--git-dir", remote.to_str().unwrap(), "log", "--oneline", "main"]).output().unwrap();
    assert!(String::from_utf8_lossy(&log.stdout).contains("First commit"));
}

// ---- Part 2: Add missing pieces ----

use ezzio_core::projects::{pieces_prompt, pieces_script};

#[test]
fn pieces_on_an_empty_folder() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("a b'c");
    fs::create_dir(&d).unwrap();
    let (ok, out) = sh_run(&pieces_script(), &[d.display().to_string(), "1".into(), "1".into(), "1".into()]);
    assert!(ok, "{out}");
    assert_eq!(fs::read_to_string(d.join("CLAUDE.md")).unwrap(), "@AGENTS.md\n");
    assert_eq!(fs::read_to_string(d.join(".gitignore")).unwrap(), ".env\n.audit/\n.claude/settings.local.json\n");
    let check = d.join("scripts/check");
    assert!(fs::read_to_string(&check).unwrap().starts_with("#!/bin/sh\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert!(fs::metadata(&check).unwrap().permissions().mode() & 0o111 != 0, "executable");
    }
}

#[test]
fn pieces_never_replace_files() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::write(d.join("CLAUDE.md"), "mine\n").unwrap();
    fs::create_dir(d.join("scripts")).unwrap();
    fs::write(d.join("scripts/check"), "mine\n").unwrap();
    fs::write(d.join(".gitignore"), "node_modules/\n.env").unwrap();
    let (ok, out) = sh_run(&pieces_script(), &[d.display().to_string(), "1".into(), "1".into(), "1".into()]);
    assert!(ok, "{out}");
    assert_eq!(fs::read_to_string(d.join("CLAUDE.md")).unwrap(), "mine\n");
    assert_eq!(fs::read_to_string(d.join("scripts/check")).unwrap(), "mine\n");
    assert_eq!(fs::read_to_string(d.join(".gitignore")).unwrap(), "node_modules/\n.env\n.audit/\n.claude/settings.local.json\n");
    // Only what was asked for.
    let e = tempfile::tempdir().unwrap();
    sh_run(&pieces_script(), &[e.path().display().to_string(), "0".into(), "1".into(), "0".into()]);
    assert!(!e.path().join("CLAUDE.md").exists() && !e.path().join("scripts").exists());
}

#[test]
fn prompt_names_only_missing_pieces() {
    let p = pieces_prompt([false, false, false, true, true], true, "shop");
    assert!(p.contains("AGENTS.md") && p.contains("verify-shop") && p.contains("@AGENTS.md") && p.contains("pstack"), "{p}");
    assert!(!p.contains('\n'), "one line");
    let only_skill = pieces_prompt([true, true, false, true, true], true, "shop");
    assert!(!only_skill.contains("Write AGENTS.md"), "{only_skill}");
    assert!(only_skill.contains("verify-shop"));
    assert_eq!(pieces_prompt([true, true, true, false, false], true, "shop"), "");
    assert!(!pieces_prompt([true, false, true, true, true], false, "shop").contains("CLAUDE.md"), "no CLAUDE.md yet: the template writes it");
}

// ---- Small fixes from the reviews ----

use ezzio_core::projects::{connect_options, join_child, pieces_look};

fn probe_with(env: &[(&str, &std::path::Path)], dirs: &[std::path::PathBuf]) -> PlaceFacts {
    use std::io::Write;
    let mut c = Command::new("sh");
    c.arg("-c").arg(stdin_script(PROBE)).env("GIT_CONFIG_GLOBAL", "/dev/null").env("XDG_CONFIG_HOME", "/nonexistent")
        .env_remove("GH_CONFIG_DIR").env_remove("APPDATA")
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
    for (k, v) in env {
        c.env(k, v);
    }
    let mut child = c.spawn().unwrap();
    let input: String = dirs.iter().map(|d| format!("{}\n", d.display())).collect();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    parse_probe(&String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap())
}

#[test]
fn gh_login_found_where_gh_keeps_it_on_windows() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let app = t.path().join("appdata");
    fs::create_dir_all(app.join("GitHub CLI")).unwrap();
    fs::write(app.join("GitHub CLI/hosts.yml"), "github.com:\n    oauth_token: SECRET\n    user: winuser\n").unwrap();
    let f = probe_with(&[("HOME", &home), ("APPDATA", &app)], &[]);
    assert_eq!(f.gh, vec![("github.com".to_string(), "winuser".to_string())]);
}

#[test]
fn ssh_include_is_followed() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    fs::create_dir_all(home.join(".ssh/conf.d")).unwrap();
    fs::write(home.join(".ssh/config"), "Include conf.d/*\nHost gh-a\n  HostName github.com\n").unwrap();
    fs::write(home.join(".ssh/conf.d/work"), "Host gl-w\n  HostName gitlab.com\n").unwrap();
    let f = probe_with(&[("HOME", &home)], &[]);
    let names: Vec<&str> = f.ssh.iter().map(|h| h.alias.as_str()).collect();
    assert!(names.contains(&"gh-a") && names.contains(&"gl-w"), "{names:?}");
    assert_eq!(f.ssh.iter().find(|h| h.alias == "gl-w").unwrap().hostname.as_deref(), Some("gitlab.com"));
}

#[test]
fn web_page_keeps_scheme_and_port_of_web_remotes() {
    let r = classify("http://h.example:7990/scm/p/r.git", &[], &[]).unwrap();
    assert_eq!(r.web_url.as_deref(), Some("http://h.example:7990/projects/P/repos/r"));
    let g = classify("https://gitlab.example.com:8443/g/r.git", &[], &[]).unwrap();
    assert_eq!(g.web_url.as_deref(), Some("https://gitlab.example.com:8443/g/r"));
    let s = classify("ssh://git@h.example:7999/p/r.git", &[], &[]).unwrap();
    assert_eq!(s.web_url.as_deref(), Some("https://h.example/projects/P/repos/r"));
}

#[test]
fn windows_reserved_names_refused() {
    for bad in ["con", "NUL", "com1", "lpt9", "aux.txt", "name.", "name "] {
        assert!(!valid_project_name(bad), "{bad}");
    }
    assert!(valid_project_name("console") && valid_project_name("com10"));
}

#[test]
fn native_repo_top_uses_backslashes() {
    let folders = vec![Folder { cwd: r"C:\dev\shop".into(), config_dir: r"C:\Users\me\.claude".into(), last: None }];
    let mut pr = probe(r"C:\dev\shop", Some("C:/dev/shop"), None, None);
    pr.commits = Some(1);
    let facts = HashMap::from([("native".to_string(), PlaceFacts { probes: vec![pr], ..Default::default() })]);
    let made = HashSet::from([r"C:\dev\shop".to_string()]);
    let (p, _) = assemble(&Inputs { folders: &folders, facts: &facts, prs: &HashMap::new(), labels: &HashMap::new(), email_ok: &HashSet::new(), made: &made });
    assert_eq!(p[0].path, r"C:\dev\shop");
    assert!(p[0].made);
}

#[test]
fn connect_options_per_place() {
    let f = PlaceFacts {
        ssh: parse_ssh_config(&lines("Host gh-me\n HostName github.com\nHost gl\n HostName gitlab.com\n")),
        gh: vec![("github.com".into(), "me".into())],
        ..Default::default()
    };
    let o = connect_options(&f);
    assert_eq!(o.gh_user.as_deref(), Some("me"));
    assert_eq!(o.aliases, ["gh-me"]);
    assert_eq!(connect_options(&PlaceFacts::default()).gh_user, None);
}

#[test]
fn join_child_keeps_the_separator() {
    assert_eq!(join_child("/home/me/personal/", '/', "x"), "/home/me/personal/x");
    assert_eq!(join_child(r"C:\dev", '\\', "x"), r"C:\dev\x");
}

#[test]
fn pieces_see_gitignore_patterns_and_crlf() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fs::write(d.join(".gitignore"), "/.env\r\n.audit/*\r\n").unwrap();
    let (_, look) = sh_run(&pieces_look(), &[d.display().to_string()]);
    let missing: Vec<&str> = look.lines().filter_map(|l| l.strip_prefix("ignore ")).collect();
    assert_eq!(missing, [".claude/settings.local.json"], "{look}");
    let (ok, out) = sh_run(&pieces_script(), &[d.display().to_string(), "0".into(), "1".into(), "0".into()]);
    assert!(ok, "{out}");
    assert_eq!(fs::read_to_string(d.join(".gitignore")).unwrap(), "/.env\r\n.audit/*\r\n.claude/settings.local.json\n");
    assert!(out.contains("wrote .gitignore"), "{out}");
}

#[cfg(unix)]
#[test]
fn pieces_refuse_links_out_of_the_folder() {
    let t = tempfile::tempdir().unwrap();
    let outside = t.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let d = t.path().join("proj");
    fs::create_dir(&d).unwrap();
    std::os::unix::fs::symlink(&outside, d.join("scripts")).unwrap();
    let (ok, out) = sh_run(&pieces_script(), &[d.display().to_string(), "1".into(), "0".into(), "1".into()]);
    assert!(!ok, "{out}");
    assert!(!outside.join("check").exists());
    assert!(out.contains("wrote CLAUDE.md"), "what was done before the stop is said: {out}");
}

#[test]
fn partial_output_kept_on_timeout() {
    let mut c = Command::new("sh");
    c.arg("-c").arg("echo first; sleep 5; echo second");
    let (status, out) = ezzio_core::sources::output_partial(c, Vec::new(), std::time::Duration::from_millis(800));
    assert!(status.is_none(), "timed out");
    assert_eq!(String::from_utf8(out).unwrap(), "first\n");
}
