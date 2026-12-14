use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use ezzio_core::hooks::{plan_connect, plan_uninstall, unwrap_statusline, wrap_statusline};
use serde_json::Value;

const HOOK: &str = "sh \"/home/dev/.claude/ezzio/ezzio-stop-hook.sh\"";
const SCRIPT: &str = "/home/dev/.claude/ezzio/ezzio-statusline.sh";

fn settings(text: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, text).unwrap();
    (dir, path)
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn wrap_unwrap_round_trips_hostile_commands() {
    for original in ["bash ~/sl.sh", r#"bash ~/sl.sh | tr a b && echo "$X 'y'""#, "it's `here`"] {
        let wrapped = wrap_statusline(SCRIPT, Some(original));
        assert!(wrapped.starts_with(&format!("sh \"{SCRIPT}\" '")), "{wrapped}");
        assert_eq!(unwrap_statusline(&wrapped), Some(Some(original.to_string())));
    }
    assert_eq!(unwrap_statusline(&wrap_statusline(SCRIPT, None)), Some(None));
    assert_eq!(unwrap_statusline("bash ~/sl.sh"), None);
}

#[test]
fn connect_wraps_existing_status_line_and_adds_stop_hook() {
    let (_d, path) = settings(r#"{"model":"opus","statusLine":{"type":"command","command":"bash ~/sl.sh","padding":0}}"#);
    let plan = plan_connect(&path, HOOK, SCRIPT).unwrap();
    let after = json(&plan.after);
    assert_eq!(after["statusLine"]["command"], Value::String(wrap_statusline(SCRIPT, Some("bash ~/sl.sh"))));
    assert_eq!(after["statusLine"]["padding"], 0);
    assert_eq!(after["model"], "opus");
    assert!(plan.after.contains("ezzio-stop-hook.sh"));
}

#[test]
fn connect_is_idempotent() {
    let (_d, path) = settings(r#"{"statusLine":{"type":"command","command":"bash ~/sl.sh"}}"#);
    let first = plan_connect(&path, HOOK, SCRIPT).unwrap();
    fs::write(&path, &first.after).unwrap();
    let second = plan_connect(&path, HOOK, SCRIPT).unwrap();
    assert_eq!(second.after, second.before);
    assert!(second.already_installed);
}

#[test]
fn no_status_line_gets_bare_wrapper_and_is_removed_on_disconnect() {
    let (_d, path) = settings(r#"{"model":"opus"}"#);
    let plan = plan_connect(&path, HOOK, SCRIPT).unwrap();
    let after = json(&plan.after);
    assert_eq!(after["statusLine"]["type"], "command");
    assert_eq!(after["statusLine"]["command"], Value::String(wrap_statusline(SCRIPT, None)));
    fs::write(&path, &plan.after).unwrap();
    let back = json(&plan_uninstall(&path).unwrap().after);
    assert!(back.get("statusLine").is_none());
    assert_eq!(back["model"], "opus");
}

#[test]
fn disconnect_restores_original_exactly() {
    let original = r#"bash ~/sl.sh | tr a b && echo "$X 'y'""#;
    let start = serde_json::json!({"statusLine": {"type": "command", "command": original, "padding": 2}});
    let (_d, path) = settings(&start.to_string());
    fs::write(&path, plan_connect(&path, HOOK, SCRIPT).unwrap().after).unwrap();
    let back = json(&plan_uninstall(&path).unwrap().after);
    assert_eq!(back["statusLine"], start["statusLine"]);
}

fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../hook/ezzio-statusline.sh")
}

fn run(config: &std::path::Path, input: &str, original: Option<&str>) -> String {
    let mut cmd = Command::new("sh");
    cmd.arg(script());
    if let Some(o) = original {
        cmd.arg(o);
    }
    let mut child = cmd
        .env("CLAUDE_CONFIG_DIR", config)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn wrapper_writes_atomically_per_session() {
    let dir = tempfile::tempdir().unwrap();
    let a = r#"{"session_id":"aaa-1","model":{"display_name":"Opus"}}"#;
    let b = r#"{ "session_id" : "bbb-2", "model": {} }"#;
    assert_eq!(run(dir.path(), a, None), "", "no status line of its own");
    run(dir.path(), b, None);
    let saved = dir.path().join("ezzio/statusline");
    assert_eq!(fs::read_to_string(saved.join("aaa-1.json")).unwrap(), a);
    assert_eq!(fs::read_to_string(saved.join("bbb-2.json")).unwrap(), b);
    assert_eq!(fs::read_dir(&saved).unwrap().count(), 2, "no temp files left");
}

#[test]
fn wrapper_passes_output_through() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), r#"{"session_id":"s1"}"#, Some(r#"printf 'line:'; cat; printf ' ok'"#));
    assert_eq!(out, r#"line:{"session_id":"s1"} ok"#);
}
