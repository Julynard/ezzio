//! Adding and removing Ezzio's Stop hook and status line wrapper in a Claude
//! Code `settings.json`, always as a plan the user sees first, and with a
//! backup when applied.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};

use crate::error::CoreError;

/// Any hook command containing this belongs to Ezzio.
pub const HOOK_MARKER: &str = "ezzio-stop-hook.sh";
/// A status line command containing this is Ezzio's wrapper.
pub const STATUSLINE_MARKER: &str = "ezzio-statusline.sh";

/// The wrapper command: `sh "<script>"`, plus the user's own status line
/// command as one single-quoted argument when there was one.
pub fn wrap_statusline(script_path: &str, original: Option<&str>) -> String {
    match original {
        Some(o) => format!("sh \"{script_path}\" '{}'", o.replace('\'', r"'\''")),
        None => format!("sh \"{script_path}\""),
    }
}

/// For Ezzio's wrapper: `Some(the user's command)` or `Some(None)` when there
/// was none. None when the command isn't Ezzio's wrapper.
pub fn unwrap_statusline(command: &str) -> Option<Option<String>> {
    let rest = command.strip_prefix("sh \"")?;
    let (script, after) = rest.split_once('"')?;
    if !script.ends_with(STATUSLINE_MARKER) {
        return None;
    }
    let arg = after.trim_start();
    if arg.is_empty() {
        return Some(None);
    }
    // Undo the single-quoting: '...' pieces joined by \' for each quote.
    let inner = arg.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(Some(inner.replace(r"'\''", "'")))
}

fn add_stop_hook(root: &mut Map<String, Value>, hook_command: &str) -> Result<bool, CoreError> {
    if stop_groups(root).iter().any(group_is_ours) {
        return Ok(false);
    }
    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    let hooks = hooks
        .as_object_mut()
        .ok_or_else(|| CoreError::InvalidSettings("\"hooks\" is not an object".into()))?;
    let stop = hooks.entry("Stop").or_insert_with(|| Value::Array(Vec::new()));
    let stop = stop
        .as_array_mut()
        .ok_or_else(|| CoreError::InvalidSettings("\"hooks.Stop\" is not a list".into()))?;
    stop.push(json!({ "hooks": [ { "type": "command", "command": hook_command } ] }));
    Ok(true)
}

fn wrap_status(root: &mut Map<String, Value>, script_path: &str) -> Result<bool, CoreError> {
    let current = root.get("statusLine").cloned();
    match current {
        Some(Value::Object(mut sl)) if sl.get("type").and_then(Value::as_str) == Some("command") => {
            let cmd = sl.get("command").and_then(Value::as_str).unwrap_or("").to_string();
            if unwrap_statusline(&cmd).is_some() {
                return Ok(false);
            }
            let original = Some(cmd.as_str()).filter(|c| !c.trim().is_empty());
            sl.insert("command".into(), Value::String(wrap_statusline(script_path, original)));
            root.insert("statusLine".into(), Value::Object(sl));
        }
        Some(Value::Object(_)) | Some(_) => {
            // A status line Ezzio can't wrap (not a command): leave it alone.
            return Ok(false);
        }
        None => {
            root.insert("statusLine".into(), json!({ "type": "command", "command": wrap_statusline(script_path, None) }));
        }
    }
    Ok(true)
}

fn unwrap_status(root: &mut Map<String, Value>) -> bool {
    let Some(Value::Object(sl)) = root.get("statusLine").cloned() else { return false };
    let Some(cmd) = sl.get("command").and_then(Value::as_str) else { return false };
    match unwrap_statusline(cmd) {
        None => false,
        Some(None) => {
            root.remove("statusLine");
            true
        }
        Some(Some(original)) => {
            let mut sl = sl.clone();
            sl.insert("command".into(), Value::String(original));
            root.insert("statusLine".into(), Value::Object(sl));
            true
        }
    }
}

/// Connect: the Stop hook plus the status line wrapper, as one plan.
pub fn plan_connect(settings_path: &Path, hook_command: &str, statusline_script: &str) -> Result<InstallPlan, CoreError> {
    let (before, mut root) = read_settings(settings_path)?;
    let a = add_stop_hook(&mut root, hook_command)?;
    let b = wrap_status(&mut root, statusline_script)?;
    if !a && !b {
        return Ok(unchanged(settings_path, before, true));
    }
    Ok(changed(settings_path, before, &root))
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstallPlan {
    pub settings_path: PathBuf,
    pub before: String,
    pub after: String,
    pub already_installed: bool,
}

pub fn plan_install(settings_path: &Path, hook_command: &str) -> Result<InstallPlan, CoreError> {
    let (before, mut root) = read_settings(settings_path)?;
    if !add_stop_hook(&mut root, hook_command)? {
        return Ok(unchanged(settings_path, before, true));
    }
    Ok(changed(settings_path, before, &root))
}

/// Disconnect: removes Ezzio's Stop hook entries and gives back the user's
/// own status line command.
pub fn plan_uninstall(settings_path: &Path) -> Result<InstallPlan, CoreError> {
    let (before, mut root) = read_settings(settings_path)?;
    let a = remove_stop_hook(&mut root);
    let b = unwrap_status(&mut root);
    if !a && !b {
        return Ok(unchanged(settings_path, before, false));
    }
    Ok(changed(settings_path, before, &root))
}

fn remove_stop_hook(root: &mut Map<String, Value>) -> bool {
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return false };
    let Some(stop) = hooks.get_mut("Stop").and_then(Value::as_array_mut) else { return false };
    if !stop.iter().any(group_is_ours) {
        return false;
    }
    // Remove only Ezzio's own entries; keep the user's commands in a shared group.
    for group in stop.iter_mut() {
        if let Some(hs) = group.get_mut("hooks").and_then(Value::as_array_mut) {
            hs.retain(|h| !is_ours(h));
        }
    }
    stop.retain(|g| g.get("hooks").and_then(Value::as_array).map_or(true, |hs| !hs.is_empty()));
    if stop.is_empty() {
        hooks.remove("Stop");
    }
    true
}

/// Like [`apply`], but also refuses unless the plan starts from exactly the
/// text the user approved in the preview.
pub fn apply_approved(plan: &InstallPlan, approved_before: &str, now: DateTime<Utc>) -> Result<PathBuf, CoreError> {
    if plan.before != approved_before {
        return Err(CoreError::Changed);
    }
    apply(plan, now)
}

/// Writes `settings.json.ezzio-backup-<UTC time>` with the old content, then
/// the new content. Refuses if the file changed since the plan was made.
pub fn apply(plan: &InstallPlan, now: DateTime<Utc>) -> Result<PathBuf, CoreError> {
    let current = match fs::read_to_string(&plan.settings_path) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if current != plan.before {
        return Err(CoreError::Changed);
    }
    let file_name = plan
        .settings_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.json".into());
    let backup = plan
        .settings_path
        .with_file_name(format!("{file_name}.ezzio-backup-{}", now.format("%Y%m%dT%H%M%S%.3fZ")));
    fs::write(&backup, &plan.before)?;
    fs::write(&plan.settings_path, &plan.after)?;
    Ok(backup)
}

fn read_settings(path: &Path) -> Result<(String, Map<String, Value>), CoreError> {
    let text = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if text.trim().is_empty() {
        return Ok((text, Map::new()));
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => Ok((text, map)),
        Ok(_) => Err(CoreError::InvalidSettings("top level is not an object".into())),
        Err(e) => Err(CoreError::InvalidSettings(e.to_string())),
    }
}

fn stop_groups(root: &Map<String, Value>) -> Vec<Value> {
    root.get("hooks")
        .and_then(|h| h.get("Stop"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn group_is_ours(group: &Value) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hs| {
            hs.iter().any(is_ours)
        })
}

fn is_ours(hook: &Value) -> bool {
    hook.get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| c.contains(HOOK_MARKER))
}

fn unchanged(path: &Path, before: String, already_installed: bool) -> InstallPlan {
    InstallPlan {
        settings_path: path.to_path_buf(),
        after: before.clone(),
        before,
        already_installed,
    }
}

fn changed(path: &Path, before: String, root: &Map<String, Value>) -> InstallPlan {
    let mut after = serde_json::to_string_pretty(root).unwrap_or_default();
    after.push('\n');
    InstallPlan {
        settings_path: path.to_path_buf(),
        before,
        after,
        already_installed: false,
    }
}
