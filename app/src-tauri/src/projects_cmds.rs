//! The Projects tab: git facts for each project folder, from one probe per
//! place (a WSL distro, or native), kept in memory and announced with
//! `projects-changed`. See docs/superpowers/specs/2026-12-15-ezzio-projects-design.md.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use ezzio_core::launch::unc_for;
use ezzio_core::projects::{
    assemble, create_project_dir, next_free_name, parse_probe, parse_prs, place_of, stdin_script, GitAccount, Inputs, PlaceFacts, Project, PRS,
    PROBE,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::with_index;

const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
const PR_TIMEOUT: Duration = Duration::from_secs(30);
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Projects {
    facts: Mutex<HashMap<String, PlaceFacts>>,
    prs: Mutex<HashMap<String, Option<u32>>>,
    notes: Mutex<Vec<String>>,
    busy: AtomicBool,
    /// Asked for again while busy: read once more when done.
    again: AtomicBool,
}

#[derive(Serialize)]
pub struct ProjectList {
    projects: Vec<Project>,
    accounts: Vec<GitAccount>,
    busy: bool,
    /// Places git couldn't be read in, in a sentence each.
    notes: Vec<String>,
}

/// Runs `script` with `sh` in a place; `args` reach it as `$1`, `$2`… through
/// stdin (see `stdin_script`). Returns what it printed and whether it exited
/// 0; None when it didn't start or ran out of time.
fn run(place: &str, script: &str, args: &[String], timeout: Duration) -> Option<(bool, String)> {
    if args.iter().any(|a| a.contains(['\n', '\r'])) {
        return None;
    }
    let cmd = command(place, &stdin_script(script))?;
    let input: String = args.iter().map(|a| format!("{a}\n")).collect();
    let out = ezzio_core::sources::output_with_input(cmd, input.into_bytes(), timeout)?;
    Some((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

#[cfg(windows)]
fn command(place: &str, script: &str) -> Option<std::process::Command> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = if place == "native" {
        let mut c = std::process::Command::new(git_sh()?);
        c.arg("-c").arg(script).arg("sh");
        c
    } else {
        let mut c = std::process::Command::new("wsl.exe");
        c.args(["-d", place, "-e", "sh", "-c", script, "sh"]);
        c
    };
    cmd.creation_flags(CREATE_NO_WINDOW);
    Some(cmd)
}

#[cfg(not(windows))]
fn command(place: &str, script: &str) -> Option<std::process::Command> {
    if place != "native" {
        return None;
    }
    let mut c = std::process::Command::new("sh");
    c.arg("-c").arg(script).arg("sh");
    Some(c)
}

/// Git for Windows' `sh.exe`: next to the `git.exe` on the PATH, or in the
/// usual install folders.
#[cfg(windows)]
fn git_sh() -> Option<PathBuf> {
    let mut tries: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            if d.join("git.exe").is_file() {
                if let Some(root) = d.parent() {
                    tries.push(root.join("bin").join("sh.exe"));
                }
            }
        }
    }
    for var in ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            let base = PathBuf::from(base);
            tries.push(base.join("Git").join("bin").join("sh.exe"));
            tries.push(base.join("Programs").join("Git").join("bin").join("sh.exe"));
        }
    }
    tries.into_iter().find(|p| p.is_file())
}

fn emit(app: &AppHandle) {
    let _ = app.emit("projects-changed", ());
}

/// Reads git in every place in the background: the probe first, then open PRs.
/// Asked again while reading, it reads once more when done.
fn start(app: AppHandle) {
    let st = app.state::<Projects>();
    if st.busy.swap(true, Ordering::SeqCst) {
        st.again.store(true, Ordering::SeqCst);
        return;
    }
    emit(&app);
    thread::spawn(move || loop {
        read_all(&app);
        let st = app.state::<Projects>();
        st.busy.store(false, Ordering::SeqCst);
        emit(&app);
        if !st.again.swap(false, Ordering::SeqCst) || st.busy.swap(true, Ordering::SeqCst) {
            break;
        }
    });
}

fn read_all(app: &AppHandle) {
    {
        let folders = with_index(app, |i| i.project_folders()).unwrap_or_default();
        let mut by_place: HashMap<String, Vec<String>> = HashMap::new();
        for f in &folders {
            by_place.entry(place_of(&f.config_dir)).or_default().push(f.cwd.clone());
        }
        let runs: Vec<_> = by_place
            .into_iter()
            .map(|(place, dirs)| thread::spawn(move || {
                let out = run(&place, PROBE, &dirs, PROBE_TIMEOUT);
                (place, out)
            }))
            .collect();
        let mut notes = Vec::new();
        for r in runs {
            let Ok((place, out)) = r.join() else { continue };
            match out {
                Some((_, text)) => {
                    app.state::<Projects>().facts.lock().unwrap().insert(place, parse_probe(&text));
                }
                None if place == "native" => notes.push("Git for Windows isn't installed or didn't answer, so Windows folders show no git details.".to_string()),
                None => notes.push(format!("Couldn't read git in {place}: WSL didn't answer in time.")),
            }
        }
        *app.state::<Projects>().notes.lock().unwrap() = notes;
        emit(app);

        // Open PRs, for GitHub repos, through gh in the place they are in.
        let list = list(app).map(|l| l.projects).unwrap_or_default();
        let mut repos: HashMap<String, Vec<String>> = HashMap::new();
        for p in &list {
            if let Some(r) = p.remote.as_ref().and_then(|r| r.pr_repo.clone()) {
                let v = repos.entry(p.place.clone()).or_default();
                if !v.contains(&r) {
                    v.push(r);
                }
            }
        }
        for (place, rs) in repos {
            if let Some((_, text)) = run(&place, PRS, &rs, PR_TIMEOUT) {
                app.state::<Projects>().prs.lock().unwrap().extend(parse_prs(&text));
            }
        }
    }
}

fn list(app: &AppHandle) -> Result<ProjectList, String> {
    let st = app.state::<Projects>();
    let (folders, labels, ok, made) = with_index(app, |i| Ok((i.project_folders()?, i.git_labels()?, i.email_ok()?, i.made_projects()?)))?;
    let facts = st.facts.lock().map_err(|e| e.to_string())?.clone();
    let prs = st.prs.lock().map_err(|e| e.to_string())?.clone();
    let (projects, accounts) = assemble(&Inputs { folders: &folders, facts: &facts, prs: &prs, labels: &labels, email_ok: &ok, made: &made });
    let notes = st.notes.lock().map_err(|e| e.to_string())?.clone();
    Ok(ProjectList { projects, accounts, busy: st.busy.load(Ordering::SeqCst), notes })
}

#[tauri::command(async)]
pub fn list_projects(app: AppHandle) -> Result<ProjectList, String> {
    list(&app)
}

#[tauri::command(async)]
pub fn refresh_projects(app: AppHandle) {
    start(app);
}

/// Only folders Ezzio lists as projects can be fetched or changed.
fn known(app: &AppHandle, place: &str, path: &str) -> Result<(), String> {
    let l = list(app)?;
    if l.projects.iter().any(|p| p.place == place && p.path == path && p.git) {
        Ok(())
    } else {
        Err("That folder isn't one of your git projects.".into())
    }
}

/// `git fetch --prune` in a project; the error text when it fails.
#[tauri::command(async)]
pub fn fetch_project(app: AppHandle, place: String, path: String) -> Result<(), String> {
    known(&app, &place, &path)?;
    let script = "export GIT_TERMINAL_PROMPT=0; git -C \"$1\" fetch --prune --quiet 2>&1";
    let r = run(&place, script, &[path], FETCH_TIMEOUT);
    start(app);
    match r {
        Some((true, _)) => Ok(()),
        Some((false, text)) => Err(format!("Fetch failed: {}", text.trim())),
        None => Err("Fetch didn't finish within a minute.".into()),
    }
}

fn valid_email(e: &str) -> bool {
    e.len() <= 254 && e.contains('@') && !e.starts_with('@') && !e.ends_with('@') && !e.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// `git config user.email <email>` in that repo only.
#[tauri::command(async)]
pub fn set_repo_email(app: AppHandle, place: String, path: String, email: String) -> Result<(), String> {
    let email = email.trim().to_string();
    if !valid_email(&email) {
        return Err("That doesn't look like an email address.".into());
    }
    known(&app, &place, &path)?;
    let r = run(&place, "git -C \"$1\" config user.email \"$2\" 2>&1", &[path, email], PROBE_TIMEOUT);
    start(app);
    match r {
        Some((true, _)) => Ok(()),
        Some((false, text)) => Err(text.trim().to_string()),
        None => Err("git didn't answer in time.".into()),
    }
}

#[tauri::command(async)]
pub fn set_git_label(app: AppHandle, key: String, label: Option<String>) -> Result<(), String> {
    with_index(&app, |i| i.set_git_label(&key, label.as_deref()))?;
    emit(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn email_is_fine(app: AppHandle, path: String) -> Result<(), String> {
    with_index(&app, |i| i.set_email_ok(&path))?;
    emit(&app);
    Ok(())
}

/// The parent folder on disk, and the separator its sessions' paths use.
fn disk_parent(config_dir: &str, parent: &str) -> Result<(PathBuf, char), String> {
    let parent = parent.trim();
    let (disk, sep) = if place_of(config_dir) == "native" {
        if !PathBuf::from(parent).is_absolute() {
            return Err("Give the full path of the folder to create it in.".into());
        }
        (PathBuf::from(parent), std::path::MAIN_SEPARATOR)
    } else {
        if !parent.starts_with('/') {
            return Err("Give the full path of the folder to create it in, starting with /.".into());
        }
        (PathBuf::from(unc_for(config_dir, parent).ok_or("Not a WSL folder.")?), '/')
    };
    // Said here, with the path as typed, rather than as Windows reaches it.
    if !disk.is_dir() {
        return Err(format!("That folder doesn't exist: {parent}"));
    }
    Ok((disk, sep))
}

fn joined(parent: &str, sep: char, name: &str) -> String {
    format!("{}{sep}{name}", parent.trim().trim_end_matches(['/', '\\']))
}

/// Where a new project folder would go, or why it can't.
#[tauri::command(async)]
pub fn project_folder_preview(config_dir: String, parent: String, name: String) -> Result<String, String> {
    let (disk, sep) = disk_parent(&config_dir, &parent)?;
    let n = next_free_name(&disk, name.trim()).map_err(|e| e.to_string())?;
    Ok(joined(&parent, sep, &n))
}

/// Creates the folder (a free name, never an existing one), records it as made
/// by Ezzio and returns its path as the session will see it.
#[tauri::command(async)]
pub fn create_project_folder(app: AppHandle, config_dir: String, parent: String, name: String) -> Result<String, String> {
    let (disk, sep) = disk_parent(&config_dir, &parent)?;
    let n = create_project_dir(&disk, name.trim()).map_err(|e| e.to_string())?;
    let path = joined(&parent, sep, &n);
    with_index(&app, |i| i.add_made_project(&path, &config_dir))?;
    emit(&app);
    Ok(path)
}
