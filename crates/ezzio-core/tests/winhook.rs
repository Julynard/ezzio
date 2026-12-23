use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{TimeZone, Utc};
use ezzio_core::events::read_new_events;
use ezzio_core::hooks::{
    hex_decode, hex_encode, plan_connect, plan_connect_with, plan_uninstall, unwrap_statusline, win_stop_command,
    wrap_statusline_exe,
};
use ezzio_core::winhook::{config_dir, git_bash, record_stop, save_statusline, stop_line};
use serde_json::Value;

const EXE: &str = "C:/Users/dev/AppData/Local/Ezzio/ezzio-hook.exe";
const OLD_EXE: &str = "C:/dev/ezzio/target/debug/ezzio-hook.exe";

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn settings(text: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, text).unwrap();
    (dir, path)
}

fn connect_win(path: &Path, exe: &str) -> ezzio_core::hooks::InstallPlan {
    plan_connect_with(path, &win_stop_command(exe), &|o| wrap_statusline_exe(exe, o)).unwrap()
}

#[test]
fn hex_round_trips_any_command() {
    for s in ["", "bash ~/sl.sh", r#"powershell -File "C:\x y\sl.ps1" | % { $_ }"#, "it's ünïcode ✓"] {
        assert_eq!(hex_decode(&hex_encode(s)).as_deref(), Some(s));
    }
    assert_eq!(hex_decode("abc"), None);
    assert_eq!(hex_decode("zz"), None);
}

#[test]
fn windows_wrapper_unwraps_to_the_original() {
    let wrapped = wrap_statusline_exe(EXE, Some("bash ~/sl.sh 'a b'"));
    assert!(wrapped.starts_with(&format!("{EXE} statusline ")));
    assert!(!wrapped.contains('\'') && !wrapped.contains('"'), "{wrapped}");
    assert_eq!(unwrap_statusline(&wrapped), Some(Some("bash ~/sl.sh 'a b'".into())));
    assert_eq!(unwrap_statusline(&wrap_statusline_exe(EXE, None)), Some(None));
    assert_eq!(unwrap_statusline("C:/tools/other.exe statusline"), None);
}

#[test]
fn windows_connect_then_disconnect_gives_the_file_back() {
    let original = r#"{"statusLine":{"type":"command","command":"powershell -NoProfile -File C:/Users/dev/sl.ps1"},"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo mine"}]}]}}"#;
    let (_d, path) = settings(original);
    let plan = connect_win(&path, EXE);
    let after = json(&plan.after);
    let stops: Vec<String> = after["hooks"]["Stop"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["hooks"].as_array().unwrap().iter().map(|h| h["command"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(stops, vec!["echo mine".to_string(), format!("{EXE} stop")]);
    fs::write(&path, &plan.after).unwrap();

    let again = connect_win(&path, EXE);
    assert!(again.already_installed);

    let undo = plan_uninstall(&path).unwrap();
    assert_eq!(json(&undo.after), json(original));
}

#[test]
fn connect_points_a_moved_helper_at_its_new_place() {
    let (_d, path) = settings(r#"{"statusLine":{"type":"command","command":"my-line"}}"#);
    fs::write(&path, connect_win(&path, OLD_EXE).after).unwrap();

    let plan = connect_win(&path, EXE);
    assert!(!plan.already_installed);
    let after = json(&plan.after);
    assert_eq!(after["hooks"]["Stop"].as_array().unwrap().len(), 1);
    assert_eq!(after["hooks"]["Stop"][0]["hooks"][0]["command"], format!("{EXE} stop"));
    assert_eq!(after["statusLine"]["command"], Value::String(wrap_statusline_exe(EXE, Some("my-line"))));
}

#[test]
fn wsl_connect_is_unchanged_when_already_connected() {
    let hook = "sh \"/home/dev/.claude/ezzio/ezzio-stop-hook.sh\"";
    let script = "/home/dev/.claude/ezzio/ezzio-statusline.sh";
    let (_d, path) = settings(r#"{"statusLine":{"type":"command","command":"bash ~/sl.sh"}}"#);
    fs::write(&path, plan_connect(&path, hook, script).unwrap().after).unwrap();
    assert!(plan_connect(&path, hook, script).unwrap().already_installed);
}

#[test]
fn stop_line_drops_the_reply_and_keeps_the_rest() {
    let now = Utc.with_ymd_and_hms(2026, 12, 15, 1, 2, 3).unwrap();
    let line = json(&stop_line(r#"{"session_id":"s1","last_assistant_message":"secret","stop_hook_active":false}"#, now));
    assert_eq!(line["ts"], "2026-12-15T01:02:03Z");
    assert_eq!(line["event"]["session_id"], "s1");
    assert_eq!(line["event"]["last_assistant_message"], Value::Null);
    assert_eq!(json(&stop_line("not json", now))["event"], Value::Null);
}

#[test]
fn recorded_stops_are_read_back_as_events() {
    let dir = tempfile::tempdir().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 15, 1, 2, 3).unwrap();
    record_stop(dir.path(), r#"{"session_id":"s1","cwd":"C:\\work"}"#, now).unwrap();
    record_stop(dir.path(), r#"{"session_id":"s2"}"#, now).unwrap();
    let (events, _) = read_new_events(&dir.path().join("ezzio").join("events.jsonl"), 0).unwrap();
    let ids: Vec<&str> = events.iter().map(|e| e.session_id.as_str()).collect();
    assert_eq!(ids, vec!["s1", "s2"]);
}

#[test]
fn status_line_saved_per_session_and_odd_ids_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let input = r#"{"session_id":"abc-123","model":{"id":"m"}}"#;
    save_statusline(dir.path(), input).unwrap();
    let saved = dir.path().join("ezzio").join("statusline").join("abc-123.json");
    assert_eq!(fs::read_to_string(&saved).unwrap(), input);
    save_statusline(dir.path(), r#"{"session_id":"abc-123","model":{"id":"n"}}"#).unwrap();
    assert!(fs::read_to_string(&saved).unwrap().contains("\"n\""));
    save_statusline(dir.path(), r#"{"session_id":"../evil"}"#).unwrap();
    save_statusline(dir.path(), "garbage").unwrap();
    assert_eq!(fs::read_dir(saved.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn config_dir_prefers_the_env_variable() {
    let home = Some(PathBuf::from("/home/dev"));
    assert_eq!(config_dir(Some(OsString::from("/x/.claude-work")), home.clone()), Some(PathBuf::from("/x/.claude-work")));
    assert_eq!(config_dir(Some(OsString::new()), home.clone()), Some(PathBuf::from("/home/dev/.claude")));
    assert_eq!(config_dir(None, None), None);
}

#[test]
fn git_bash_found_from_env_then_path() {
    let have: HashSet<PathBuf> = [PathBuf::from("/opt/git/cmd/git.exe"), PathBuf::from("/opt/git/bin/bash.exe")].into();
    let exists = |p: &Path| have.contains(p);
    // The separator is `;` on Windows.
    let path = std::env::join_paths(["/usr/bin", "/opt/git/cmd"]).unwrap();
    assert_eq!(git_bash(None, Some(path), &exists), Some(PathBuf::from("/opt/git/bin/bash.exe")));
    assert_eq!(git_bash(Some(OsString::from("/opt/git/bin/bash.exe")), None, &exists), Some(PathBuf::from("/opt/git/bin/bash.exe")));
    assert_eq!(git_bash(None, Some(OsString::from("/usr/bin")), &exists), None);
}
