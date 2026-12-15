use std::fs;
use std::path::Path;
use std::process::Command;

use ezzio_core::projects::{
    classify, email_is_personal, parse_gh_hosts, parse_probe, parse_prs, parse_ssh_config, HostKind, SshHost, PROBE,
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
    let out = Command::new("sh")
        .arg("-c")
        .arg(PROBE)
        .arg("sh")
        .args(&dirs)
        .env("HOME", &home)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("XDG_CONFIG_HOME", "/nonexistent")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains("SECRET"), "token leaked");
    let f = parse_probe(&text);
    assert_eq!(f.probes.len(), 5);
    assert_eq!(f.home.as_deref(), Some(home.to_str().unwrap()));
    assert_eq!(f.ssh[0].alias, "gh-me");
    assert_eq!(f.gh, vec![("github.com".to_string(), "me".to_string())]);

    let r = &f.probes[0];
    assert_eq!(r.dir, repo.join("sub").to_str().unwrap());
    assert!(r.exists);
    assert_eq!(r.top.as_deref(), Some(repo.to_str().unwrap()));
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
