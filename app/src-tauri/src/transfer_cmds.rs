//! Export setup / Import setup (Settings): the Tauri side of
//! ezzio_core::transfer.

use std::path::PathBuf;

use chrono::Utc;
use ezzio_core::accounts::login_identity;
use ezzio_core::sources::{label_for, wsl_linux_path, ConfigDir};
use ezzio_core::transfer::{self, claude_in, Dir, Exported, Home, ImportPlan, Imported, Inventory};
use ezzio_core::trash::wsl_distro;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::discover;
use crate::machine_cmds::PluginQueue;
use crate::state::AppState;
use crate::with_index;

/// The home folder a setup is taken from or put into: the first WSL one, else
/// the first found. Also returns one of its folders, for asking WSL.
fn home(app: &AppHandle) -> Result<(Home, ConfigDir), String> {
    let state = app.state::<AppState>();
    let all = state.dirs.lock().map_err(|e| e.to_string())?.clone();
    let linked = state.linked.lock().map_err(|e| e.to_string())?.clone();
    let first = all
        .iter()
        .find(|d| wsl_distro(&d.path).is_some())
        .or_else(|| all.first())
        .ok_or("Ezzio found no Claude Code folder yet. Sign in to Claude Code once, then try again.")?
        .clone();
    let local = first.path.parent().ok_or("Can't find the home folder.")?.to_path_buf();
    let shown = local.to_string_lossy().into_owned();
    let dirs = all
        .iter()
        .filter(|d| d.path.parent() == Some(local.as_path()))
        .filter_map(|d| {
            Some(Dir {
                name: d.path.file_name()?.to_str().filter(|n| *n == ".claude" || n.starts_with(".claude-"))?.to_string(),
                org: login_identity(d).map(|i| i.org),
                shared_sessions: linked.contains(&d.path),
            })
        })
        .collect();
    Ok((Home { text: wsl_linux_path(&shown).unwrap_or(shown), local, dirs }, first))
}

#[tauri::command(async)]
pub fn transfer_inventory(app: AppHandle) -> Result<Inventory, String> {
    let (home, dir) = home(&app)?;
    let orgs = every_org(&app)?;
    let (rules, ezzio) = with_index(&app, |i| Ok((i.folder_rules()?, i.saved_setup(&orgs)?)))?;
    Ok(transfer::inventory(&home, &rules, &ezzio, &|p| discover::real_paths(&dir, p)))
}

fn every_org(app: &AppHandle) -> Result<Vec<String>, String> {
    let logins = crate::logins(app)?;
    with_index(app, |i| Ok(i.accounts(&logins)?.into_iter().map(|a| a.org).collect()))
}

/// `orgs`: the accounts whose names, colours and folder rules may be included.
#[tauri::command(async)]
pub fn transfer_export(app: AppHandle, path: String, items: Vec<String>, orgs: Vec<String>) -> Result<Exported, String> {
    let to = zip_path(&path)?;
    let (home, dir) = home(&app)?;
    let ezzio = with_index(&app, |i| i.saved_setup(&orgs))?;
    transfer::export(&home, &items, &ezzio, &|p| discover::real_paths(&dir, p), &to, Utc::now()).map_err(|e| e.to_string())
}

fn zip_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let zip = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if zip && p.is_absolute() { Ok(p) } else { Err("Pick a file whose name ends in .zip.".into()) }
}

#[tauri::command(async)]
pub fn transfer_plan(app: AppHandle, path: String) -> Result<ImportPlan, String> {
    let (home, _) = home(&app)?;
    transfer::plan_import(&zip_path(&path)?, &home).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct ImportDone {
    #[serde(flatten)]
    done: Imported,
    /// How many names, rules and groups were new to Ezzio.
    added: usize,
    /// Folders nobody has signed in to yet, and the command that does it.
    sign_in: Vec<(String, String)>,
    /// The plugin commands can run in an Ezzio tab (see machine_cmds.rs).
    can_install_plugins: bool,
    /// Something that didn't work but lost nothing.
    note: Option<String>,
}

#[tauri::command(async)]
pub fn transfer_import(app: AppHandle, path: String, items: Vec<(String, String)>) -> Result<ImportDone, String> {
    let (home, first) = home(&app)?;
    let done = transfer::apply_import(&zip_path(&path)?, &home, &items, Utc::now()).map_err(|e| e.to_string())?;
    // The files are in place by now: a failure from here on is told, not
    // returned as if nothing had happened.
    let mut note = make_runnable(&first, &done.runnable).err();
    let added = with_index(&app, |i| i.add_saved_setup(&done.ezzio)).unwrap_or_else(|e| {
        note = Some(format!("The files were imported, but Ezzio's own names and rules weren't: {e}"));
        0
    });
    let queue = wsl_distro(&first.path).filter(|_| !done.plugin_commands.is_empty()).map(|d| (d, done.plugin_commands.clone()));
    let can_install_plugins = queue.is_some();
    if let Ok(mut q) = app.state::<PluginQueue>().0.lock() {
        *q = queue;
    }
    let mut sign_in = Vec::new();
    for name in &done.dirs {
        let dir = home.local.join(name);
        let dir = ConfigDir { label: label_for(&dir), path: dir };
        if login_identity(&dir).is_none() {
            sign_in.push((format!("~/{name}"), claude_in(name)));
        }
        // A folder the import made: known now, not only after a restart.
        if let Ok(mut dirs) = app.state::<AppState>().dirs.lock() {
            if dir.path.is_dir() && !dirs.iter().any(|d| d.path == dir.path) {
                dirs.push(dir);
            }
        }
    }
    let _ = app.emit("dirs-ready", ());
    let _ = app.emit("accounts-changed", ());
    Ok(ImportDone { done, added, sign_in, can_install_plugins, note })
}

/// Files written from Windows aren't runnable in WSL until WSL says so.
#[cfg(windows)]
fn make_runnable(dir: &ConfigDir, files: &[PathBuf]) -> Result<(), String> {
    let Some(distro) = wsl_distro(&dir.path) else { return Ok(()) };
    let linux: Vec<String> = files.iter().filter_map(|f| wsl_linux_path(&f.to_string_lossy())).collect();
    for some in linux.chunks(100) {
        let mut args = vec!["-d", distro.as_str(), "-e", "chmod", "+x", "--"];
        args.extend(some.iter().map(String::as_str));
        if !discover::wsl(&args).is_some_and(|o| o.status.success()) {
            return Err("The files were imported, but some scripts couldn't be made runnable. If one doesn't start, run chmod +x on it in WSL.".into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn make_runnable(_dir: &ConfigDir, _files: &[PathBuf]) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn only_full_zip_paths_are_used() {
        let full = std::env::temp_dir().join("setup.zip");
        assert_eq!(zip_path(&full.to_string_lossy()).as_deref(), Ok(Path::new(&full)));
        assert!(zip_path("setup.zip").is_err());
        assert!(zip_path(&std::env::temp_dir().join("settings.json").to_string_lossy()).is_err());
    }
}
