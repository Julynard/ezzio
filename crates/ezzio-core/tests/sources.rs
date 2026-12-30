use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use ezzio_core::sources::{
    find_config_dirs, list_session_files, parse_wsl_list, wsl_candidate_roots, ConfigDir,
};

fn utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

#[test]
fn parses_utf16_list() {
    let raw = utf16le("\u{feff}Ubuntu\r\nDebian\r\n\r\n");
    assert_eq!(parse_wsl_list(&raw), vec!["Ubuntu", "Debian"]);
}

#[test]
fn candidate_root_path() {
    let users = HashMap::from([("Ubuntu".to_string(), "dev".to_string())]);
    let roots = wsl_candidate_roots(&["Ubuntu".to_string(), "NoUser".to_string()], &users);
    assert_eq!(roots, vec![PathBuf::from(r"\\wsl.localhost\Ubuntu\home\dev\.claude")]);
}

#[test]
fn finds_dirs_with_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    fs::create_dir_all(a.join("projects")).unwrap();
    fs::create_dir_all(&b).unwrap();
    let found = find_config_dirs(&[a.clone(), b], Duration::from_secs(2));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, a);
}

#[test]
fn missing_root_returns_empty_fast() {
    let start = Instant::now();
    let found = find_config_dirs(&[PathBuf::from("/definitely/not/here")], Duration::from_secs(2));
    assert!(found.is_empty());
    assert!(start.elapsed() < Duration::from_millis(2500));
}

#[test]
fn sessions_newest_first() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("projects").join("-home-dev-app");
    fs::create_dir_all(&proj).unwrap();
    let old = proj.join("old.jsonl");
    let new = proj.join("new.jsonl");
    fs::write(&old, "{}\n").unwrap();
    fs::write(&new, "{}\n").unwrap();
    fs::write(proj.join("notes.txt"), "x").unwrap();
    let t0 = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(t0))
        .unwrap();
    let dir = ConfigDir { path: tmp.path().to_path_buf(), label: "test".into() };
    assert_eq!(list_session_files(&dir), vec![new, old]);
}

#[test]
fn wsl_path_to_linux() {
    use ezzio_core::sources::wsl_linux_path;
    assert_eq!(
        wsl_linux_path(r"\\wsl.localhost\Ubuntu\home\dev\.claude").as_deref(),
        Some("/home/dev/.claude")
    );
    assert_eq!(wsl_linux_path(r"\\wsl$\Debian\root\.claude").as_deref(), Some("/root/.claude"));
    assert_eq!(wsl_linux_path(r"C:\Users\dev\.claude"), None);
}

#[test]
fn wsl_list_skips_docker_desktop() {
    use ezzio_core::sources::parse_wsl_list;
    assert_eq!(
        parse_wsl_list(&utf16le("Ubuntu\r\ndocker-desktop\r\ndocker-desktop-data\r\n")),
        vec!["Ubuntu".to_string()]
    );
}

#[cfg(unix)]
#[test]
fn command_timeout_kills_slow_child() {
    use ezzio_core::sources::output_with_timeout;
    use std::process::Command;
    let t = std::time::Instant::now();
    let mut slow = Command::new("sleep");
    slow.arg("5");
    assert!(output_with_timeout(slow, Duration::from_millis(300)).is_none());
    assert!(t.elapsed() < Duration::from_secs(2));
    let mut fast = Command::new("echo");
    fast.arg("hi");
    let out = output_with_timeout(fast, Duration::from_secs(2)).unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hi");
}

#[test]
fn subagent_files_are_not_sessions() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("projects").join("-home-dev-shop");
    let sub = project.join("abc").join("subagents");
    fs::create_dir_all(&sub).unwrap();
    fs::write(project.join("abc.jsonl"), "{}\n").unwrap();
    fs::write(sub.join("agent-x.jsonl"), "{}\n").unwrap();
    fs::write(sub.join("agent-x.meta.json"), "{}").unwrap();
    let dir = ConfigDir { path: tmp.path().to_path_buf(), label: "test".into() };
    assert_eq!(list_session_files(&dir), vec![project.join("abc.jsonl")]);
}

#[test]
fn folder_labels() {
    use ezzio_core::sources::label_for;
    use std::path::Path;
    assert_eq!(label_for(Path::new(r"\\wsl.localhost\Ubuntu\home\dev\.claude-work")), "WSL Ubuntu ~/.claude-work");
    assert_eq!(label_for(Path::new(r"C:\Users\dev\.claude")), r"Windows ~\.claude");
    assert_eq!(label_for(Path::new(r"D:\tools\claude")), r"D:\tools\claude");
}

#[test]
fn a_fresh_sign_in_is_found_before_any_session() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".claude");
    std::fs::create_dir(&dir).unwrap();
    let find = || ezzio_core::sources::find_config_dirs(&[dir.clone()], std::time::Duration::from_secs(3)).len();
    assert_eq!(find(), 0);
    // For the default folder, Claude Code keeps the sign-in next to it.
    std::fs::write(tmp.path().join(".claude.json"), "{}").unwrap();
    assert_eq!(find(), 1);
}
