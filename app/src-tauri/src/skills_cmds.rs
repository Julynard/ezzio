//! The Skills tab: listing an account's skills, turning them on or off (the
//! exact change is shown first, and a backup is kept), and opening their files.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use ezzio_core::hooks::apply_approved;
use ezzio_core::skills::{list, plan_switch, sessions_using, uses_in, SkillList, Switch};
use ezzio_core::sources::ConfigDir;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::discover::{local_path, skill_places};
use crate::state::AppState;

/// Only folders Ezzio found or the user added.
fn known_dir(app: &AppHandle, config_dir: &str) -> Result<ConfigDir, String> {
    let state = app.state::<AppState>();
    let dirs = state.dirs.lock().map_err(|e| e.to_string())?;
    dirs.iter().find(|d| d.path.to_string_lossy() == config_dir).cloned().ok_or_else(|| "Ezzio doesn't know that Claude Code folder.".into())
}

#[tauri::command(async)]
pub fn list_skills(app: AppHandle, config_dir: String) -> Result<SkillList, String> {
    let dir = known_dir(&app, &config_dir)?;
    let uses = crate::with_index(&app, |i| uses_in(i, &config_dir))?;
    list(&skill_places(&dir), &uses, &|p| local_path(&dir, p)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn skill_sessions(app: AppHandle, config_dir: String, names: Vec<String>) -> Result<Vec<(String, Option<DateTime<Utc>>)>, String> {
    crate::with_index(&app, |i| sessions_using(i, &config_dir, &names))
}

#[derive(Serialize)]
pub struct SwitchPreview {
    path: String,
    before: String,
    after: String,
}

#[tauri::command(async)]
pub fn skill_switch_preview(app: AppHandle, config_dir: String, what: Switch, on: bool) -> Result<SwitchPreview, String> {
    let settings = skill_places(&known_dir(&app, &config_dir)?).settings;
    let plan = plan_switch(&settings, &what, on).map_err(|e| e.to_string())?;
    Ok(SwitchPreview { path: settings.to_string_lossy().into_owned(), before: plan.before, after: plan.after })
}

/// Saves the change if settings.json is still what the preview showed.
#[tauri::command(async)]
pub fn skill_switch_apply(app: AppHandle, config_dir: String, what: Switch, on: bool, approved_before: String) -> Result<(), String> {
    let settings = skill_places(&known_dir(&app, &config_dir)?).settings;
    let plan = plan_switch(&settings, &what, on).map_err(|e| e.to_string())?;
    if plan.already_installed {
        return Ok(());
    }
    apply_approved(&plan, &approved_before, Utc::now()).map(|_| ()).map_err(|e| e.to_string())
}

/// Opens a skill's file in its default program, or shows it in Explorer.
#[tauri::command(async)]
pub fn open_skill_file(path: String, in_folder: bool) -> Result<(), String> {
    let file = PathBuf::from(&path);
    // Only Markdown files that exist: never a program.
    if file.extension().and_then(|e| e.to_str()) != Some("md") || !file.is_file() {
        return Err("That skill file isn't there any more.".into());
    }
    open(&file, in_folder)
}

#[cfg(windows)]
pub(crate) fn open(file: &Path, in_folder: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("explorer.exe");
    // explorer reads its own command line: the quotes go around the path only.
    let select = if in_folder { "/select," } else { "" };
    cmd.raw_arg(format!("{select}\"{}\"", file.display()));
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub(crate) fn open(file: &Path, in_folder: bool) -> Result<(), String> {
    let target = if in_folder { file.parent().unwrap_or(file) } else { file };
    std::process::Command::new("xdg-open").arg(target).spawn().map(|_| ()).map_err(|e| e.to_string())
}
