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
    connect_options as options_for, connect_steps, join_child, pieces_look, pieces_prompt, pieces_script, ConnectOptions, remote_url, secret_files, url_matches, valid_project_name, HostKind, Step, FIRST_FILES,
    assemble, create_project_dir, next_free_name, parse_probe, parse_prs, place_of, stdin_script, GitAccount, Inputs, PlaceFacts, Project, PRS,
    PROBE,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::with_index;

const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
const PR_TIMEOUT: Duration = Duration::from_secs(20);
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

/// [`run`] that keeps what was printed before a timeout: (finished, output).
fn run_partial(place: &str, script: &str, args: &[String], timeout: Duration) -> Option<(bool, String)> {
    let cmd = command(place, &stdin_script(script))?;
    let input: String = args.iter().map(|a| format!("{a}\n")).collect();
    let (status, out) = ezzio_core::sources::output_partial(cmd, input.into_bytes(), timeout);
    if status.is_none() && out.is_empty() {
        return None;
    }
    Some((status.is_some(), String::from_utf8_lossy(&out).into_owned()))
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
                let out = run_partial(&place, PROBE, &dirs, PROBE_TIMEOUT);
                (place, out)
            }))
            .collect();
        let mut notes = Vec::new();
        for r in runs {
            let Ok((place, out)) = r.join() else { continue };
            match out {
                Some((done, text)) => {
                    if !done {
                        notes.push(format!("Git took too long in {}; some folders show no git details.", if place == "native" { "Windows" } else { place.as_str() }));
                    }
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
            let got = run_partial(&place, PRS, &rs, PR_TIMEOUT).map(|(_, t)| parse_prs(&t)).unwrap_or_default();
            let st = app.state::<Projects>();
            let mut prs = st.prs.lock().unwrap();
            // A repo gh didn't answer for is unknown, never "checking…" for good.
            for r in rs {
                prs.insert(r.clone(), got.get(&r).copied().flatten());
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


/// Where a new project folder would go, or why it can't.
#[tauri::command(async)]
pub fn project_folder_preview(config_dir: String, parent: String, name: String) -> Result<String, String> {
    let (disk, sep) = disk_parent(&config_dir, &parent)?;
    let n = next_free_name(&disk, name.trim()).map_err(|e| e.to_string())?;
    Ok(join_child(&parent, sep, &n))
}

/// Creates the folder (a free name, never an existing one), records it as made
/// by Ezzio and returns its path as the session will see it.
#[tauri::command(async)]
pub fn create_project_folder(app: AppHandle, config_dir: String, parent: String, name: String) -> Result<String, String> {
    let (disk, sep) = disk_parent(&config_dir, &parent)?;
    let n = create_project_dir(&disk, name.trim()).map_err(|e| e.to_string())?;
    let path = join_child(&parent, sep, &n);
    with_index(&app, |i| i.add_made_project(&path, &config_dir))?;
    emit(&app);
    Ok(path)
}

// ---- Part 2: Connect to, Add missing pieces ----

const STEP_TIMEOUT: Duration = Duration::from_secs(90);
const PUSH_TIMEOUT: Duration = Duration::from_secs(300);

/// A listed project that still exists.
fn project(app: &AppHandle, place: &str, path: &str) -> Result<Project, String> {
    list(app)?
        .projects
        .into_iter()
        .find(|p| p.place == place && p.path == path && p.exists)
        .ok_or_else(|| "That folder isn't one of your projects.".to_string())
}

fn host_kind(host: &str) -> Result<HostKind, String> {
    match host {
        "github" => Ok(HostKind::GitHub),
        "gitlab" => Ok(HostKind::GitLab),
        "bitbucket" => Ok(HostKind::Bitbucket),
        _ => Err("Pick GitHub, GitLab or Bitbucket.".into()),
    }
}

#[derive(Serialize)]
pub struct ConnectPlan {
    /// The commands, as they will run.
    steps: Vec<String>,
    /// Files the first commit would hold (the first 200).
    files: Vec<String>,
    file_count: usize,
    /// Why it can't run, when it can't.
    blocked: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct ConnectAsk {
    place: String,
    path: String,
    host: String,
    /// The pasted address; None to create the repo with gh (GitHub).
    url: Option<String>,
    name: String,
    private: bool,
    /// How the new remote signs in: `ssh:<alias>`, `ssh` or `https`.
    via: String,
}

fn plan(app: &AppHandle, a: &ConnectAsk) -> Result<(Vec<Step>, ConnectPlan), String> {
    project(app, &a.place, &a.path)?;
    // Read git again now: a commit or remote made in a terminal since the last
    // read changes the steps.
    let fresh = run(&a.place, PROBE, &[a.path.clone()], PROBE_TIMEOUT).map(|(_, t)| parse_probe(&t)).and_then(|f| f.probes.into_iter().next());
    let Some(p) = fresh.filter(|p| p.exists) else {
        return Err("Couldn't read git in that folder.".into());
    };
    let (git, commits) = (p.top.is_some(), p.commits.is_some());
    if p.url.is_some() {
        return Err("This project already has a remote.".into());
    }
    let kind = host_kind(&a.host)?;
    let facts = app.state::<Projects>().facts.lock().map_err(|e| e.to_string())?.get(&a.place).cloned().unwrap_or_default();
    let (gh_create, url) = match a.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => {
            if !url_matches(u, kind, &facts.ssh) {
                return Err(format!("That isn't the address of a repository on {}.", a.host_label()));
            }
            (None, u.to_string())
        }
        None => {
            let name = a.name.trim();
            if !valid_project_name(name) {
                return Err("Use letters, numbers, dots, dashes or underscores for the repository name.".into());
            }
            let o = options_for(&facts);
            let Some(owner) = o.gh_user.filter(|_| kind == HostKind::GitHub) else {
                return Err("Paste the address of the repository you created.".into());
            };
            let via_ok = a.via == "ssh" || a.via == "https" || a.via.strip_prefix("ssh:").is_some_and(|x| o.aliases.iter().any(|y| y == x));
            if !via_ok {
                return Err("Pick how to push from the list again.".into());
            }
            // Owner and name together, so gh refuses rather than creating it elsewhere.
            (Some((format!("{owner}/{name}"), a.private)), remote_url(kind, &a.via, &owner, name))
        }
    };
    let steps = connect_steps(git, commits, gh_create, &url);
    let mut out = ConnectPlan { steps: steps.iter().map(Step::label).collect(), files: Vec::new(), file_count: 0, blocked: None };
    if steps.contains(&Step::FirstCommit) {
        let Some((true, text)) = run(&a.place, FIRST_FILES, &[a.path.clone()], PROBE_TIMEOUT) else {
            return Err("Couldn't list the folder's files.".into());
        };
        let files: Vec<String> = text.split('\0').filter(|l| !l.is_empty()).map(str::to_string).collect();
        let secrets = secret_files(&files);
        out.file_count = files.len();
        out.files = files.into_iter().take(200).collect();
        if !secrets.is_empty() {
            out.blocked = Some(format!("These would go into the first commit: {}. Add them to .gitignore first.", secrets.join(", ")));
        } else if out.file_count == 0 {
            out.blocked = Some("The folder has nothing to commit yet. Add a file first.".into());
        }
    }
    Ok((steps, out))
}

impl ConnectAsk {
    fn host_label(&self) -> &'static str {
        match self.host.as_str() {
            "github" => "GitHub",
            "gitlab" => "GitLab",
            _ => "Bitbucket",
        }
    }
}

/// How a project in `place` can be put on GitHub.
#[tauri::command(async)]
pub fn connect_options(app: AppHandle, place: String) -> Result<ConnectOptions, String> {
    let facts = app.state::<Projects>().facts.lock().map_err(|e| e.to_string())?.get(&place).cloned().unwrap_or_default();
    Ok(options_for(&facts))
}

#[tauri::command(async)]
pub fn project_connect_preview(app: AppHandle, ask: ConnectAsk) -> Result<ConnectPlan, String> {
    plan(&app, &ask).map(|(_, p)| p)
}

#[derive(Serialize)]
pub struct ConnectResult {
    done: Vec<String>,
    /// The step that failed and what it said.
    failed: Option<(String, String)>,
}

/// Runs the steps one at a time; stops at the first that fails.
#[tauri::command(async)]
pub fn project_connect_run(app: AppHandle, ask: ConnectAsk) -> Result<ConnectResult, String> {
    let (steps, p) = plan(&app, &ask)?;
    if let Some(why) = p.blocked {
        return Err(why);
    }
    let mut r = ConnectResult { done: Vec::new(), failed: None };
    for step in steps {
        let time = if step == Step::Push { PUSH_TIMEOUT } else { STEP_TIMEOUT };
        match run(&ask.place, step.script(), &step.args(&ask.path), time) {
            Some((true, _)) => r.done.push(step.label()),
            Some((false, text)) => {
                r.failed = Some((step.label(), text.trim().chars().take(2000).collect()));
                break;
            }
            None => {
                r.failed = Some((
                    step.label(),
                    if step == Step::Push { "The push didn't finish within 5 minutes. It may still be going: check with git status later.".into() } else { "It didn't finish in time.".into() },
                ));
                break;
            }
        }
    }
    start(app);
    Ok(r)
}

#[derive(Serialize)]
pub struct PiecesPlan {
    /// Written by Ezzio now.
    claude_md: bool,
    ignore_lines: Vec<String>,
    check: bool,
    /// For the Claude session; empty when nothing needs it.
    prompt: String,
}

fn pieces(app: &AppHandle, place: &str, path: &str) -> Result<PiecesPlan, String> {
    let p = project(app, place, path)?;
    let Some((true, text)) = run(place, &pieces_look(), &[path.to_string()], PROBE_TIMEOUT) else {
        return Err("Couldn't look inside the folder.".into());
    };
    let has = |w: &str| text.lines().any(|l| l == w);
    let slug: String = p.name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    Ok(PiecesPlan {
        claude_md: !has("claude"),
        ignore_lines: if p.ai[4] { Vec::new() } else { text.lines().filter_map(|l| l.strip_prefix("ignore ")).map(str::to_string).collect() },
        check: !has("check"),
        prompt: pieces_prompt(p.ai, has("claude"), slug.trim_matches('-')),
    })
}

#[tauri::command(async)]
pub fn pieces_preview(app: AppHandle, place: String, path: String) -> Result<PiecesPlan, String> {
    pieces(&app, &place, &path)
}

/// Writes the simple pieces Ezzio makes itself; returns the files written. A
/// failure says which were written before it.
#[tauri::command(async)]
pub fn add_pieces(app: AppHandle, place: String, path: String) -> Result<Vec<String>, String> {
    let p = pieces(&app, &place, &path)?;
    let flag = |b: bool| if b { "1" } else { "0" }.to_string();
    let args = [path.clone(), flag(p.claude_md), flag(!p.ignore_lines.is_empty()), flag(p.check)];
    let r = run(&place, &pieces_script(), &args, PROBE_TIMEOUT);
    start(app);
    let wrote = |t: &str| t.lines().filter_map(|l| l.strip_prefix("wrote ")).map(str::to_string).collect::<Vec<_>>();
    match r {
        Some((true, text)) => Ok(wrote(&text)),
        Some((false, text)) => {
            let done = wrote(&text);
            let why: Vec<&str> = text.lines().filter(|l| !l.starts_with("wrote ")).collect();
            let before = if done.is_empty() { String::new() } else { format!(" Written before it stopped: {}.", done.join(", ")) };
            Err(format!("{}{before}", why.join(" ").trim()))
        }
        None => Err("Writing the files didn't finish in time.".into()),
    }
}
