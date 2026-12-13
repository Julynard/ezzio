use std::fs;
use std::path::{Path, PathBuf};

use chrono::{TimeZone, Utc};
use ezzio_core::error::CoreError;
use ezzio_core::hooks::{apply, apply_approved, plan_install, plan_uninstall};
use serde_json::Value;

const CMD: &str = "sh \"/home/dev/.claude/ezzio/ezzio-stop-hook.sh\"";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings").join(name)
}

/// Copies a fixture into a temp dir as settings.json and returns (tempdir, path).
fn temp_settings(fixture_name: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    if let Some(name) = fixture_name {
        fs::copy(fixture(name), &path).unwrap();
    }
    (dir, path)
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn stop_commands(v: &Value) -> Vec<String> {
    v["hooks"]["Stop"]
        .as_array()
        .map(|groups| {
            groups
                .iter()
                .flat_map(|g| g["hooks"].as_array().cloned().unwrap_or_default())
                .filter_map(|h| h["command"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn adds_stop_hook_to_empty() {
    let (_d, path) = temp_settings(None);
    let plan = plan_install(&path, CMD).unwrap();
    assert!(!plan.already_installed);
    assert_eq!(json(&plan.after)["hooks"]["Stop"][0]["hooks"][0]["command"], CMD);
}

#[test]
fn keeps_existing_hooks() {
    let (_d, path) = temp_settings(Some("with-other-hooks.json"));
    let before = json(&fs::read_to_string(&path).unwrap());
    let after = json(&plan_install(&path, CMD).unwrap().after);
    for key in ["permissions", "statusLine", "enabledPlugins"] {
        assert_eq!(after[key], before[key], "{key} changed");
    }
    assert_eq!(after["hooks"]["SessionStart"], before["hooks"]["SessionStart"]);
    assert_eq!(after["hooks"]["UserPromptSubmit"], before["hooks"]["UserPromptSubmit"]);
    assert_eq!(stop_commands(&after), vec![CMD.to_string()]);
}

#[test]
fn install_is_idempotent() {
    let (_d, path) = temp_settings(Some("with-ours-and-other-stop.json"));
    let plan = plan_install(&path, CMD).unwrap();
    assert!(plan.already_installed);
    assert_eq!(plan.after, plan.before);
}

#[test]
fn invalid_json_refused() {
    let (_d, path) = temp_settings(Some("invalid.json"));
    let before = fs::read_to_string(&path).unwrap();
    assert!(matches!(plan_install(&path, CMD), Err(CoreError::InvalidSettings(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn uninstall_removes_only_ours() {
    let (_d, path) = temp_settings(Some("with-ours-and-other-stop.json"));
    let after = json(&plan_uninstall(&path).unwrap().after);
    assert_eq!(stop_commands(&after), vec!["afplay done.wav".to_string()]);
}

#[test]
fn apply_writes_backup_first() {
    let (_d, path) = temp_settings(Some("with-other-hooks.json"));
    let plan = plan_install(&path, CMD).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 13, 9, 30, 0).unwrap();
    let backup = apply(&plan, now).unwrap();
    assert_eq!(backup.file_name().unwrap(), "settings.json.ezzio-backup-20261213T093000.000Z");
    assert_eq!(fs::read_to_string(&backup).unwrap(), plan.before);
    assert_eq!(fs::read_to_string(&path).unwrap(), plan.after);
}

#[test]
fn apply_refuses_if_changed() {
    let (_d, path) = temp_settings(Some("with-other-hooks.json"));
    let plan = plan_install(&path, CMD).unwrap();
    fs::write(&path, "{\"edited\": true}\n").unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 13, 9, 30, 0).unwrap();
    assert!(matches!(apply(&plan, now), Err(CoreError::Changed)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{\"edited\": true}\n");
}

#[cfg(unix)]
#[test]
fn script_appends_one_line() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = tempfile::tempdir().unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hook/ezzio-stop-hook.sh");
    let mut child = Command::new("sh")
        .arg(&script)
        .env("CLAUDE_CONFIG_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"session_id\": \"abc\",\n \"hook_event_name\": \"Stop\"}\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty());

    let log = fs::read_to_string(dir.path().join("ezzio/events.jsonl")).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1);
    let v = json(lines[0]);
    assert_eq!(v["event"]["session_id"], "abc");
    assert!(v["ts"].as_str().unwrap().ends_with('Z'));
}

#[test]
fn apply_approved_refuses_when_preview_is_stale() {
    let (_d, path) = temp_settings(Some("with-other-hooks.json"));
    let approved = plan_install(&path, CMD).unwrap().before;
    let mut text = fs::read_to_string(&path).unwrap();
    text = text.replacen('{', "{\"model\": \"opus\",", 1);
    fs::write(&path, &text).unwrap();
    let plan = plan_install(&path, CMD).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 13, 10, 0, 0).unwrap();
    assert!(matches!(apply_approved(&plan, &approved, now), Err(CoreError::Changed)));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert!(apply_approved(&plan, &plan.before, now).is_ok());
}

#[test]
fn uninstall_keeps_user_command_in_shared_group() {
    let (_d, path) = temp_settings(None);
    fs::write(
        &path,
        format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":"notify-send done"}},{{"type":"command","command":{}}}]}}]}}}}"#,
            serde_json::to_string(CMD).unwrap()),
    )
    .unwrap();
    let after = json(&plan_uninstall(&path).unwrap().after);
    assert_eq!(stop_commands(&after), vec!["notify-send done".to_string()]);
}

#[test]
fn backup_names_differ_within_one_second() {
    let (_d, path) = temp_settings(Some("with-other-hooks.json"));
    let t = Utc.with_ymd_and_hms(2026, 12, 13, 10, 0, 0).unwrap();
    let b1 = apply(&plan_install(&path, CMD).unwrap(), t).unwrap();
    let b2 = apply(&plan_uninstall(&path).unwrap(), t + chrono::Duration::milliseconds(300)).unwrap();
    assert_ne!(b1, b2);
    assert!(b1.exists() && b2.exists());
}

#[cfg(unix)]
#[test]
fn concurrent_big_stops_stay_valid_lines() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = tempfile::tempdir().unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hook/ezzio-stop-hook.sh");
    let big = "x\\\"y".repeat(7000);
    let mut children = Vec::new();
    for i in 0..40 {
        let mut c = Command::new("sh")
            .arg(&script)
            .env("CLAUDE_CONFIG_DIR", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let payload = format!(
            r#"{{"session_id":"s{i}","hook_event_name":"Stop","last_assistant_message":"{big}","background_tasks":[]}}"#
        );
        c.stdin.take().unwrap().write_all(payload.as_bytes()).unwrap();
        children.push(c);
    }
    for c in children {
        assert!(c.wait_with_output().unwrap().status.success());
    }
    let log = fs::read_to_string(dir.path().join("ezzio/events.jsonl")).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 40);
    for l in lines {
        let v = json(l);
        assert!(v["event"]["session_id"].as_str().unwrap().starts_with('s'));
        assert!(v["event"]["last_assistant_message"].is_null(), "reply text must not be stored");
    }
}
