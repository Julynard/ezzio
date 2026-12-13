//! Adding and removing Ezzio's Stop hook in a Claude Code `settings.json`,
//! always as a plan the user sees first, and with a backup when applied.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};

use crate::error::CoreError;

/// Any hook command containing this belongs to Ezzio.
pub const HOOK_MARKER: &str = "ezzio-stop-hook.sh";

#[derive(Debug, Clone, PartialEq)]
pub struct InstallPlan {
    pub settings_path: PathBuf,
    pub before: String,
    pub after: String,
    pub already_installed: bool,
}

pub fn plan_install(settings_path: &Path, hook_command: &str) -> Result<InstallPlan, CoreError> {
    let (before, mut root) = read_settings(settings_path)?;
    if stop_groups(&root).iter().any(group_is_ours) {
        return Ok(unchanged(settings_path, before, true));
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()));
    let hooks = hooks
        .as_object_mut()
        .ok_or_else(|| CoreError::InvalidSettings("\"hooks\" is not an object".into()))?;
    let stop = hooks.entry("Stop").or_insert_with(|| Value::Array(Vec::new()));
    let stop = stop
        .as_array_mut()
        .ok_or_else(|| CoreError::InvalidSettings("\"hooks.Stop\" is not a list".into()))?;
    stop.push(json!({ "hooks": [ { "type": "command", "command": hook_command } ] }));
    Ok(changed(settings_path, before, &root))
}

pub fn plan_uninstall(settings_path: &Path) -> Result<InstallPlan, CoreError> {
    let (before, mut root) = read_settings(settings_path)?;
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(unchanged(settings_path, before, false));
    };
    let Some(stop) = hooks.get_mut("Stop").and_then(Value::as_array_mut) else {
        return Ok(unchanged(settings_path, before, false));
    };
    if !stop.iter().any(group_is_ours) {
        return Ok(unchanged(settings_path, before, false));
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
    Ok(changed(settings_path, before, &root))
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
