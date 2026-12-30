//! Ezzio desktop app (M1): tray, done alerts, session list, Connect screen.

mod autostart;
mod batch;
mod browser;
mod clipboard;
mod discover;
mod files_cmds;
mod machine_cmds;
mod ocr;
mod projects_cmds;
mod pty;
mod scanner;
mod setup_cmds;
mod skills_cmds;
mod state;
mod transfer_cmds;
mod tray;
mod trust_cmds;
mod vault_cmds;
mod watch;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};

use ezzio_core::hooks::{apply_approved, plan_uninstall};
use ezzio_core::session::{background_visible, session_status, BackgroundTask, SessionStatus};
use ezzio_core::history::HistoryPrompt;
use ezzio_core::accounts::{add_account_plan, copy_for_resume, copy_is_stale, login_identity, resume_as, Account, AddAccount, AddPlan, FolderRule, Identity, ResumeAs};
use ezzio_core::commands::SlashCommand;
use ezzio_core::error::CoreError;
use ezzio_core::index::{Index, IndexedSession, SearchHit};
use ezzio_core::git::git_branch;
use ezzio_core::usage::{AccountUsage, Window};
use ezzio_core::launch::{unc_for, is_default_linux_config_dir, launch_command, shell_quote, skip_permissions_allowed, to_wsl_path, typed_paths, LaunchSpec};
use ezzio_core::organize::{resume_command, Group};
use ezzio_core::sources::wsl_linux_path;
use ezzio_core::trash::{deletable, move_to_trash, wsl_distro};
use ezzio_core::transcript::{read_subagent, read_transcript, subagent_runs, SubagentRun, Turn};
use ezzio_core::unread::{NumberedUnread, UnreadStore};

use pty::TabInfo;
use state::AppState;

#[derive(Serialize)]
struct SessionRow {
    id: String,
    title: String,
    project: String,
    cwd: Option<String>,
    last_activity: Option<DateTime<Utc>>,
    started_at: Option<DateTime<Utc>>,
    org_ids: Vec<String>,
    prompts: u32,
    running: bool,
    from_archive: bool,
    /// Known only from history.jsonl: Claude Code deleted the transcript.
    gone: bool,
    /// The AI title when the user renamed the session (shown as a second line).
    ai_title: Option<String>,
    archived: bool,
    pinned: bool,
    hidden: bool,
    group_ids: Vec<i64>,
    /// Background tasks still running (see session::background_visible).
    background: Vec<BackgroundTask>,
    unread_n: Option<u32>,
}

#[derive(Serialize)]
struct ConnectItem {
    label: String,
    settings_path: String,
    supported: bool,
    installed: bool,
    install_before: String,
    install_after: String,
    /// Why this folder can't be connected right now (e.g. invalid settings.json).
    error: Option<String>,
}

// Commands use `async` so Tauri runs them off the main thread: reading over
// \\wsl.localhost can be slow, and the window and tray must stay responsive.
#[tauri::command(async)]
fn list_sessions(app: AppHandle) -> Result<Vec<SessionRow>, String> {
    let state = app.state::<AppState>();
    let unread: HashMap<String, u32> = state
        .store
        .lock()
        .map_err(|e| e.to_string())?
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|n| (n.entry.session_id, n.n))
        .collect();
    let index = state.index.lock().map_err(|e| e.to_string())?;
    let sessions = index.list().map_err(|e| e.to_string())?;
    let gone = index.prompts_only().map_err(|e| e.to_string())?;
    let meta = index.meta().map_err(|e| e.to_string())?;
    drop(index);
    let now = Utc::now();
    let live_tabs = state.ptys.alive_sessions();
    let exited_tabs = state.ptys.exited_sessions();
    let row = |s: IndexedSession, gone: bool| {
        let m = meta.get(&s.id).cloned().unwrap_or_default();
        let (title, ai_title) = match m.name {
            Some(n) => (n, Some(s.title)),
            None => (s.title, None),
        };
        let bg_shown = background_visible(s.last_activity, now, live_tabs.contains(&s.id), exited_tabs.contains(&s.id));
        SessionRow {
        background: if bg_shown && !gone { s.background.clone() } else { Vec::new() },
        unread_n: unread.get(&s.id).copied(),
        ai_title,
        archived: m.archived,
        pinned: m.pinned,
        hidden: m.hidden,
        group_ids: m.group_ids,
        project: project_name(s.cwd.as_deref(), &s.project),
        running: !s.from_archive
            && !gone
            && session_status(s.waiting_on_claude, s.last_activity, now) == SessionStatus::Running,
        from_archive: s.from_archive,
        gone,
        prompts: s.prompts,
        id: s.id,
        title,
        cwd: s.cwd,
        last_activity: s.last_activity,
        started_at: s.started_at,
        org_ids: s.org_ids,
    }
    };
    let mut rows: Vec<SessionRow> = sessions.into_iter().map(|s| row(s, false)).collect();
    rows.extend(gone.into_iter().map(|s| row(s, true)));
    rows.sort_by(|a, b| b.last_activity.cmp(&a.last_activity));
    Ok(rows)
}

#[derive(Serialize)]
struct SessionDetail {
    turns: Vec<Turn>,
    subagents: Vec<SubagentRun>,
    /// Read from Ezzio's archive copy: Claude Code deleted the original.
    archived: bool,
}

fn session_file(app: &AppHandle, id: &str) -> Result<(PathBuf, bool), String> {
    let state = app.state::<AppState>();
    let s = state
        .index
        .lock()
        .map_err(|e| e.to_string())?
        .get(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "This session is no longer in Ezzio.".to_string())?;
    match (s.from_archive, s.archive_path) {
        (true, Some(a)) => Ok((PathBuf::from(a), true)),
        _ => Ok((PathBuf::from(s.path), false)),
    }
}

/// The clean transcript of one session, from its file or Ezzio's copy.
#[tauri::command(async)]
fn get_session(app: AppHandle, id: String) -> Result<SessionDetail, String> {
    let (path, archived) = session_file(&app, &id)?;
    let turns = masked(&app, read_transcript(&path).map_err(|e| e.to_string())?)?;
    let subagents = if archived { Vec::new() } else { subagent_runs(&path) };
    Ok(SessionDetail { turns, subagents, archived })
}

/// Turns as shown: secrets Ezzio knows are replaced by their label. The live
/// file is Claude Code's and keeps them.
fn masked(app: &AppHandle, turns: Vec<Turn>) -> Result<Vec<Turn>, String> {
    let Some(guard) = with_index(app, |i| i.guard())? else { return Ok(turns) };
    let mut v = serde_json::to_value(&turns).map_err(|e| e.to_string())?;
    if !guard.mask_json(&mut v, "session", &mut Default::default()) {
        return Ok(turns);
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// The transcript of the n-th sub-agent run of a session (as listed by get_session).
#[tauri::command(async)]
fn get_subagent(app: AppHandle, id: String, n: usize) -> Result<Vec<Turn>, String> {
    let (path, _) = session_file(&app, &id)?;
    let run = subagent_runs(&path).into_iter().nth(n).ok_or_else(|| "That sub-agent run is gone.".to_string())?;
    masked(&app, read_subagent(&run.path).map_err(|e| e.to_string())?)
}

pub(crate) fn with_index<T>(app: &AppHandle, f: impl FnOnce(&Index) -> Result<T, CoreError>) -> Result<T, String> {
    let state = app.state::<AppState>();
    let index = state.index.lock().map_err(|e| e.to_string())?;
    f(&index).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn rename_session(app: AppHandle, id: String, name: Option<String>) -> Result<(), String> {
    with_index(&app, |i| i.rename(&id, name.as_deref()))
}

#[tauri::command(async)]
fn set_archived(app: AppHandle, ids: Vec<String>, on: bool) -> Result<(), String> {
    with_index(&app, |i| i.set_archived(&ids, on))
}

#[tauri::command(async)]
fn set_pinned(app: AppHandle, ids: Vec<String>, on: bool) -> Result<(), String> {
    with_index(&app, |i| i.set_pinned(&ids, on))
}

#[tauri::command(async)]
fn set_hidden(app: AppHandle, ids: Vec<String>, on: bool) -> Result<(), String> {
    with_index(&app, |i| i.set_hidden(&ids, on))
}

#[tauri::command(async)]
fn list_groups(app: AppHandle) -> Result<Vec<Group>, String> {
    with_index(&app, |i| i.groups())
}

#[tauri::command(async)]
fn create_group(app: AppHandle, name: String, color: String) -> Result<i64, String> {
    with_index(&app, |i| i.create_group(&name, &color))
}

#[tauri::command(async)]
fn rename_group(app: AppHandle, id: i64, name: String) -> Result<(), String> {
    with_index(&app, |i| i.rename_group(id, &name))
}

#[tauri::command(async)]
fn delete_group(app: AppHandle, id: i64) -> Result<(), String> {
    with_index(&app, |i| i.delete_group(id))
}

#[tauri::command(async)]
fn add_to_group(app: AppHandle, group: i64, ids: Vec<String>) -> Result<(), String> {
    with_index(&app, |i| i.add_to_group(group, &ids))
}

#[tauri::command(async)]
fn remove_from_group(app: AppHandle, group: i64, ids: Vec<String>) -> Result<(), String> {
    with_index(&app, |i| i.remove_from_group(group, &ids))
}

/// `cd '<folder>' && claude --resume <id>`, naming the config dir when it isn't
/// the default one (Claude Code lists sessions per folder and config dir).
#[tauri::command(async)]
fn resume_command_for(app: AppHandle, id: String) -> Result<String, String> {
    let s = with_index(&app, |i| i.get(&id))?.ok_or_else(|| "This session is no longer in Ezzio.".to_string())?;
    if s.from_archive {
        return Err("Claude Code deleted this transcript, so it can't be resumed.".into());
    }
    let linux = wsl_linux_path(&s.config_dir);
    let default_dir = linux.as_deref().is_some_and(is_default_linux_config_dir);
    let config = if default_dir { None } else { linux };
    Ok(resume_command(s.cwd.as_deref(), &s.id, config.as_deref()))
}

#[derive(Serialize)]
struct DeletePreview {
    /// WSL distros whose Linux trash will receive files.
    linux_distros: Vec<String>,
    recycle_bin: bool,
    /// Titles of selected sessions that are running and won't be deleted.
    running: Vec<String>,
    /// Sessions that exist only as Ezzio's archive copy: deleted for good.
    archive_only: u32,
    /// Files Ezzio saved from these sessions (kept unless asked).
    files: usize,
}

#[derive(Serialize)]
struct DeleteReport {
    deleted: Vec<String>,
    refused_running: Vec<String>,
    failed: Vec<(String, String)>,
}

/// Running: Claude is working on it, or it is open in a live Ezzio tab.
fn is_running(s: &IndexedSession, in_tabs: &std::collections::HashSet<String>) -> bool {
    in_tabs.contains(&s.id) || (!s.from_archive && !deletable(session_status(s.waiting_on_claude, s.last_activity, Utc::now())))
}

#[tauri::command(async)]
fn delete_preview(app: AppHandle, ids: Vec<String>) -> Result<DeletePreview, String> {
    let mut out = DeletePreview { linux_distros: Vec::new(), recycle_bin: false, running: Vec::new(), archive_only: 0, files: with_index(&app, |i| i.file_ids_of(&ids))?.len() };
    let in_tabs = app.state::<AppState>().ptys.alive_sessions();
    for id in &ids {
        let Some(s) = with_index(&app, |i| i.get(id))? else { continue };
        if is_running(&s, &in_tabs) {
            out.running.push(s.title.clone());
            continue;
        }
        if s.from_archive {
            out.archive_only += 1;
            continue;
        }
        match wsl_distro(Path::new(&s.path)) {
            Some(d) if !out.linux_distros.contains(&d) => out.linux_distros.push(d),
            Some(_) => {}
            None => out.recycle_bin = true,
        }
    }
    Ok(out)
}

/// Moves session files to the trash (Linux trash for WSL files, Recycle Bin for
/// Windows files) and removes them from Ezzio. Running sessions are refused.
#[tauri::command(async)]
fn delete_sessions(app: AppHandle, ids: Vec<String>, with_files: bool) -> Result<DeleteReport, String> {
    let mut report = DeleteReport { deleted: Vec::new(), refused_running: Vec::new(), failed: Vec::new() };
    let mut gone = Vec::new();
    let in_tabs = app.state::<AppState>().ptys.alive_sessions();
    for id in ids {
        if in_tabs.contains(&id) {
            report.refused_running.push(id);
            continue;
        }
        match with_index(&app, |i| i.get(&id))? {
            Some(s) if is_running(&s, &in_tabs) => report.refused_running.push(id),
            Some(s) if !s.from_archive => {
                // Every copy (Resume as makes one per account), or it comes back.
                let paths = with_index(&app, |i| i.paths_for(&s.id))?;
                let failed = paths.iter().find_map(|p| move_to_trash(Path::new(p), Utc::now()).err());
                match failed {
                    None => gone.push(id),
                    Some(e) => report.failed.push((id, e.to_string())),
                }
            }
            // Already only in Ezzio (archived copy or history prompts).
            _ => gone.push(id),
        }
    }
    with_index(&app, |i| i.forget(&gone))?;
    if let (true, Some(dir)) = (with_files, setup_cmds::data_dir(&app)) {
        with_index(&app, |i| {
            i.delete_files(&dir, &i.file_ids_of(&gone)?)?;
            i.delete_links_of(&gone)
        })?;
        let _ = app.emit("files-changed", ());
    }
    {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|e| e.to_string())?;
        for id in &gone {
            let _ = store.mark_read(id);
        }
        let all = store.list().map_err(|e| e.to_string())?;
        drop(store);
        publish(&app, &all);
    }
    let _ = app.emit("index-changed", ());
    report.deleted = gone;
    Ok(report)
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind")]
enum TabTarget {
    Resume { session_id: String },
    /// Resume in another account's folder (after Resume as copied it there).
    ResumeIn { session_id: String, config_dir: String },
    /// `prompt`: a first message for the new session (Add missing pieces).
    New {
        config_dir: String,
        cwd: Option<String>,
        #[serde(default)]
        prompt: Option<String>,
    },
}

struct WindowSink<R: Runtime>(AppHandle<R>);

#[derive(Clone, Serialize)]
struct PtyOutput {
    id: u32,
    data: String,
}

#[derive(Clone, Serialize)]
struct PtyExit {
    id: u32,
    code: Option<u32>,
}

impl<R: Runtime> pty::Sink for WindowSink<R> {
    fn output(&self, id: u32, data: String) {
        trust_cmds::output(&self.0, id, &data);
        let _ = self.0.emit("pty-output", PtyOutput { id, data });
    }
    fn exit(&self, id: u32, code: Option<u32>) {
        let _ = self.0.emit("pty-exit", PtyExit { id, code });
    }
}

/// Opens a terminal tab running Claude Code: resuming a session, or new in a folder.
#[tauri::command(async)]
fn open_tab(app: AppHandle, target: TabTarget, cols: u16, rows: u16) -> Result<TabInfo, String> {
    let state = app.state::<AppState>();
    let (mut spec, session_id, title, claimed) = match target {
        TabTarget::Resume { session_id } => {
            if let Some(open) = state.ptys.claim(&session_id)? {
                return Ok(open);
            }
            let found = with_index(&app, |i| i.get(&session_id));
            let s = match found {
                Ok(Some(s)) if !s.from_archive => s,
                Ok(Some(_)) => {
                    state.ptys.release(&session_id);
                    return Err("Claude Code deleted this transcript, so it can't be resumed.".into());
                }
                Ok(None) => {
                    state.ptys.release(&session_id);
                    return Err("This session is no longer in Ezzio.".into());
                }
                Err(e) => {
                    state.ptys.release(&session_id);
                    return Err(e);
                }
            };
            let title = s.title.clone();
            // Open it in the folder of the account that last owned it (a shared
            // sessions folder indexes every account's sessions under one folder).
            let owner_dir = s
                .org_ids
                .last()
                .and_then(|o| logins(&app).ok()?.into_iter().find(|(_, i)| &i.org == o).map(|(d, _)| d))
                .unwrap_or(s.config_dir.clone());
            let spec = LaunchSpec { config_dir: owner_dir, cwd: s.cwd, resume: Some(s.id), new_session_id: None, extra_flags: Vec::new(), prompt: None };
            (spec, Some(session_id.clone()), title, Some(session_id))
        }
        TabTarget::ResumeIn { session_id, config_dir } => {
            let known = state.dirs.lock().map_err(|e| e.to_string())?.iter().any(|d| d.path.to_string_lossy() == config_dir);
            if !known {
                return Err("Ezzio doesn't know that Claude Code folder.".into());
            }
            if let Some(open) = state.ptys.claim(&session_id)? {
                return Ok(open);
            }
            let s = match with_index(&app, |i| i.get(&session_id)) {
                Ok(Some(s)) => s,
                other => {
                    state.ptys.release(&session_id);
                    return Err(other.err().unwrap_or_else(|| "This session is no longer in Ezzio.".into()));
                }
            };
            let title = s.title.clone();
            let spec = LaunchSpec { config_dir, cwd: s.cwd, resume: Some(s.id), new_session_id: None, extra_flags: Vec::new(), prompt: None };
            (spec, Some(session_id.clone()), title, Some(session_id))
        }
        TabTarget::New { config_dir, cwd, prompt } => {
            // Only folders Ezzio found can start sessions.
            let known = state.dirs.lock().map_err(|e| e.to_string())?.iter().any(|d| d.path.to_string_lossy() == config_dir);
            if !known {
                return Err("Ezzio doesn't know that Claude Code folder.".into());
            }
            let cwd = cwd.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
            let title = project_name(cwd.as_deref(), "New session");
            // The tab names the session itself, so it knows its id from the start.
            let id = uuid::Uuid::new_v4().to_string();
            let prompt = prompt.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
            if prompt.as_ref().is_some_and(|p| p.len() > 8000) {
                return Err("That first prompt is too long.".into());
            }
            let spec = LaunchSpec { config_dir, cwd, resume: None, new_session_id: Some(id.clone()), extra_flags: Vec::new(), prompt };
            (spec, Some(id), title, None)
        }
    };
    let result = start_tab(&app, &mut spec, session_id, title, cols, rows);
    if let Some(id) = claimed {
        state.ptys.release(&id);
    }
    // Every window learns of the new tab (one opened from a session's own
    // window shows in the main strip).
    if result.is_ok() {
        let _ = app.emit("tabs-changed", ());
    }
    result
}

fn start_tab(app: &AppHandle, spec: &mut LaunchSpec, session_id: Option<String>, title: String, cols: u16, rows: u16) -> Result<TabInfo, String> {
    let state = app.state::<AppState>();
    // Claude Code refuses --dangerously-skip-permissions as root.
    let skip = with_index(app, |i| i.skip_permissions())? && skip_permissions_allowed(&spec.config_dir);
    if skip {
        spec.extra_flags.push("--dangerously-skip-permissions".into());
    }
    let launch = launch_command(&spec).map_err(|e| e.to_string())?;
    // Native Windows Claude Code reads its config dir from the environment.
    let env = if launch.program == "claude" { vec![("CLAUDE_CONFIG_DIR".to_string(), spec.config_dir.clone())] } else { Vec::new() };
    let info = TabInfo {
        id: 0,
        session_id,
        title,
        cwd: spec.cwd.clone(),
        config_dir: spec.config_dir.clone(),
        alive: true,
        exit_code: None,
        started_at: Utc::now(),
        skip_permissions: skip,
        popped: false,
        tool: false,
    };
    state.ptys.open(&launch, &env, info, cols, rows, Arc::new(WindowSink(app.clone())))
}

#[tauri::command(async)]
fn write_tab(app: AppHandle, id: u32, data: String) -> Result<(), String> {
    app.state::<AppState>().ptys.write(id, &data)?;
    trust_cmds::input(&app, id, &data);
    Ok(())
}

#[tauri::command(async)]
fn resize_tab(app: AppHandle, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    app.state::<AppState>().ptys.resize(id, cols, rows)
}

#[tauri::command(async)]
fn close_tab(app: AppHandle, id: u32) {
    app.state::<AppState>().ptys.close(id);
    trust_cmds::closed(&app, id);
}

#[tauri::command(async)]
fn list_tabs(app: AppHandle) -> Vec<TabInfo> {
    app.state::<AppState>().ptys.list()
}

/// A tab's latest output, for a window that shows it from now on.
#[tauri::command(async)]
fn tab_backlog(app: AppHandle, id: u32) -> String {
    app.state::<AppState>().ptys.backlog(id)
}

/// Shows a tab in its own window (at `x`, `y` on screen when given). Closing
/// that window puts the tab back in the main window's strip, still running.
#[tauri::command(async)]
fn popout_tab(app: AppHandle, id: u32, x: Option<f64>, y: Option<f64>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let tab = state.ptys.list().into_iter().find(|t| t.id == id).ok_or("That tab is closed.")?;
    let label = format!("tab-{id}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.set_focus();
        return Ok(());
    }
    let mut b = tauri::WebviewWindowBuilder::new(&app, &label, tauri::WebviewUrl::App(format!("index.html?window=tab&id={id}").into()))
        .title(format!("{} · Ezzio", tab.title))
        .inner_size(1000.0, 700.0)
        .min_inner_size(520.0, 320.0);
    if let (Some(x), Some(y)) = (x, y) {
        b = b.position(x, y);
    }
    let w = b.build().map_err(|e| e.to_string())?;
    state.ptys.set_popped(id, true);
    let a = app.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::Destroyed = e {
            a.state::<AppState>().ptys.set_popped(id, false);
            let _ = a.emit("tabs-changed", ());
        }
    });
    let _ = app.emit("tabs-changed", ());
    Ok(())
}

/// Folders Claude Code can start in: the most recent session folders per config dir.
#[tauri::command(async)]
fn recent_folders(app: AppHandle) -> Result<Vec<(String, String)>, String> {
    let sessions = with_index(&app, |i| i.list())?;
    let mut out: Vec<(String, String)> = Vec::new();
    for s in sessions {
        if s.from_archive {
            continue;
        }
        let Some(cwd) = s.cwd else { continue };
        if !out.iter().any(|(d, c)| *d == s.config_dir && *c == cwd) {
            out.push((s.config_dir, cwd));
        }
        if out.len() >= 10 {
            break;
        }
    }
    Ok(out)
}

#[derive(Serialize)]
struct ConfigDirInfo {
    path: String,
    label: String,
}

#[tauri::command(async)]
fn config_dirs(app: AppHandle) -> Result<Vec<ConfigDirInfo>, String> {
    let dirs = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.clone();
    Ok(dirs.into_iter().map(|d| ConfigDirInfo { path: d.path.to_string_lossy().into_owned(), label: d.label }).collect())
}

/// Slash commands for a tab's config dir (built-ins, then the user's own).
#[tauri::command(async)]
fn list_commands(app: AppHandle, config_dir: String) -> Result<Vec<SlashCommand>, String> {
    let known = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.iter().any(|d| d.path.to_string_lossy() == config_dir);
    if !known {
        return Err("Ezzio doesn't know that Claude Code folder.".into());
    }
    Ok(ezzio_core::commands::list_commands(Path::new(&config_dir)))
}

/// Saves a pasted image and returns the text to type into the tab: its path
/// as the tab's side sees it (`/mnt/c/...` for WSL), then a space.
#[tauri::command(async)]
fn save_pasted_image(app: AppHandle, tab_id: u32, bytes: Vec<u8>, mime: String) -> Result<String, String> {
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        other => return Err(format!("Can't paste a {other} image.")),
    };
    let state = app.state::<AppState>();
    let tab = state.ptys.list().into_iter().find(|t| t.id == tab_id).ok_or("That tab is closed.")?;
    let root = setup_cmds::data_dir(&app).ok_or("Finish setup first: Ezzio has no data folder yet.")?;
    let saved = ezzio_core::paste::save_image(&root, tab.session_id.as_deref(), &bytes, ext).map_err(|e| e.to_string())?;
    let windows = saved.to_string_lossy().into_owned();
    let wsl = wsl_distro(Path::new(&tab.config_dir)).is_some();
    let path = if wsl { to_wsl_path(&windows).ok_or("Can't name that file for WSL.")? } else { windows };
    let typed = if path.contains(' ') { shell_quote(&path) } else { path };
    Ok(format!("{typed} "))
}

/// Files dropped on a tab: types their paths (as the tab's side sees them).
#[tauri::command(async)]
fn type_dropped_paths(app: AppHandle, tab_id: u32, paths: Vec<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let tab = state.ptys.list().into_iter().find(|t| t.id == tab_id).ok_or("That tab is closed.")?;
    let wsl = wsl_distro(Path::new(&tab.config_dir)).is_some();
    let text = typed_paths(&paths, wsl).ok_or("Those files can't be named for this tab.")?;
    state.ptys.write(tab_id, &text)
}

#[tauri::command(async)]
fn get_skip_permissions(app: AppHandle) -> Result<bool, String> {
    with_index(&app, |i| i.skip_permissions())
}

#[tauri::command(async)]
fn set_skip_permissions(app: AppHandle, on: bool) -> Result<(), String> {
    with_index(&app, |i| i.set_skip_permissions(on))
}

#[derive(Serialize)]
struct TabStatus {
    folder: Option<String>,
    branch: Option<String>,
    model: Option<String>,
    context_pct: Option<u8>,
    five_hour: Option<Window>,
    seven_day: Option<Window>,
    minutes_left: Option<u32>,
    resets_first: bool,
    skill: Option<(String, DateTime<Utc>)>,
    background: usize,
    as_of: Option<DateTime<Utc>>,
    org: Option<String>,
    share: Option<u8>,
}

/// What a terminal tab's status bar shows, from the session's status line.
#[tauri::command(async)]
fn tab_status(app: AppHandle, id: u32) -> Result<TabStatus, String> {
    let state = app.state::<AppState>();
    let tab = state.ptys.list().into_iter().find(|t| t.id == id).ok_or("That tab is closed.")?;
    let session = match &tab.session_id {
        Some(sid) => with_index(&app, |i| i.get(sid))?,
        None => None,
    };
    let snap = match &tab.session_id {
        Some(sid) => with_index(&app, |i| i.latest_snapshot(sid))?,
        None => None,
    };
    let org = session.as_ref().and_then(|s| s.org_ids.first().cloned());
    let usage = match &org {
        Some(o) => with_index(&app, |i| i.account_usage(Utc::now()))?.into_iter().find(|u| &u.org == o),
        None => None,
    };
    let cwd = snap.as_ref().and_then(|s| s.cwd.clone()).or_else(|| tab.cwd.clone());
    let branch = cwd.as_deref().and_then(|c| {
        let dir = unc_for(&tab.config_dir, c).unwrap_or_else(|| c.to_string());
        git_branch(Path::new(&dir))
    });
    let share = match &tab.session_id {
        Some(sid) => with_index(&app, |i| i.session_share(sid))?,
        None => None,
    };
    Ok(TabStatus {
        folder: cwd.map(|c| match home_prefix(&c) {
            Some(h) => c.replacen(&h, "~", 1),
            None => c,
        }),
        branch,
        model: snap.as_ref().and_then(|s| s.model.clone()),
        context_pct: snap.as_ref().and_then(|s| s.context_pct),
        five_hour: usage.as_ref().and_then(|u| u.five_hour.clone()).or_else(|| snap.as_ref().and_then(|s| s.five_hour.clone())),
        seven_day: usage.as_ref().and_then(|u| u.seven_day.clone()).or_else(|| snap.as_ref().and_then(|s| s.seven_day.clone())),
        minutes_left: usage.as_ref().and_then(|u| u.minutes_left),
        resets_first: usage.as_ref().is_some_and(|u| u.resets_first),
        skill: session.as_ref().and_then(|s| s.current_skill.clone()),
        background: session.as_ref().map_or(0, |s| s.background.len()),
        as_of: snap.as_ref().map(|s| s.at),
        org,
        share,
    })
}

/// `/home/<user>` (or `/root`) of a Linux path, for showing it as `~`.
fn home_prefix(p: &str) -> Option<String> {
    let mut parts = p.splitn(4, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(""), Some("home"), Some(user)) if !user.is_empty() => Some(format!("/home/{user}")),
        (Some(""), Some("root"), _) => Some("/root".into()),
        _ => None,
    }
}

#[derive(Serialize)]
struct AccountUsageRow {
    #[serde(flatten)]
    usage: AccountUsage,
    /// Weekly points gained since local midnight.
    used_today: Option<u8>,
}

#[tauri::command(async)]
fn account_usage(app: AppHandle) -> Result<Vec<AccountUsageRow>, String> {
    let now = Utc::now();
    let midnight = chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).single())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now);
    let all = with_index(&app, |i| i.account_usage(now))?;
    all.into_iter()
        .map(|u| {
            let used_today = with_index(&app, |i| i.week_gain_since(&u.org, midnight))?;
            Ok(AccountUsageRow { usage: u, used_today })
        })
        .collect()
}

#[derive(Serialize)]
struct SessionUsage {
    share: Option<u8>,
    range: Option<(u8, u8)>,
    skills_used: Vec<String>,
}

#[tauri::command(async)]
fn session_usage(app: AppHandle, id: String) -> Result<SessionUsage, String> {
    let s = with_index(&app, |i| i.get(&id))?;
    let share = with_index(&app, |i| i.session_share(&id))?;
    let range = match s.as_ref().and_then(|s| s.cwd.clone()) {
        Some(cwd) => with_index(&app, |i| i.project_range(&cwd))?,
        None => None,
    };
    Ok(SessionUsage { share, range, skills_used: s.map(|s| s.skills_used).unwrap_or_default() })
}

/// The slash commands typed most recently, newest first (for the quick-command bar).
#[tauri::command(async)]
fn recent_commands(app: AppHandle) -> Result<Vec<String>, String> {
    with_index(&app, |i| i.recent_commands(6))
}

/// Each discovered folder and who it is signed in as.
pub(crate) fn logins(app: &AppHandle) -> Result<Vec<(String, Identity)>, String> {
    let dirs = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.clone();
    Ok(dirs
        .iter()
        .filter_map(|d| login_identity(d).map(|i| (d.path.to_string_lossy().into_owned(), i)))
        .collect())
}

#[tauri::command(async)]
fn list_accounts(app: AppHandle) -> Result<Vec<Account>, String> {
    let l = logins(&app)?;
    with_index(&app, |i| i.accounts(&l))
}

#[tauri::command(async)]
fn set_account(app: AppHandle, org: String, name: String, color: String) -> Result<(), String> {
    with_index(&app, |i| i.set_account(&org, &name, &color))?;
    let _ = app.emit("accounts-changed", ());
    Ok(())
}

#[tauri::command(async)]
fn set_default_account(app: AppHandle, org: String) -> Result<(), String> {
    let l = logins(&app)?;
    with_index(&app, |i| i.set_default_account(&org, &l))?;
    // The tray popover and the main window each show the default.
    let _ = app.emit("accounts-changed", ());
    Ok(())
}

/// The WSL home folder (the parent of the first WSL config folder), used to
/// expand `~` in folder rules.
fn linux_home(app: &AppHandle) -> Option<String> {
    let dirs = app.state::<AppState>().dirs.lock().ok()?.clone();
    let first = dirs.iter().find(|d| wsl_distro(&d.path).is_some())?;
    let linux = wsl_linux_path(&first.path.to_string_lossy())?;
    linux.rsplit_once('/').map(|(h, _)| h.to_string())
}

#[tauri::command(async)]
fn list_folder_rules(app: AppHandle) -> Result<Vec<FolderRule>, String> {
    with_index(&app, |i| i.folder_rules())
}

#[tauri::command(async)]
fn set_folder_rule(app: AppHandle, folder: String, org: String) -> Result<(), String> {
    let l = logins(&app)?;
    let home = linux_home(&app);
    with_index(&app, |i| i.set_folder_rule(&folder, &org, &l, home.as_deref()))?;
    let _ = app.emit("accounts-changed", ());
    Ok(())
}

#[tauri::command(async)]
fn remove_folder_rule(app: AppHandle, folder: String) -> Result<(), String> {
    with_index(&app, |i| i.remove_folder_rule(&folder))?;
    let _ = app.emit("accounts-changed", ());
    Ok(())
}

/// The account a folder rule picks for a new session in `cwd`, if any.
#[tauri::command(async)]
fn account_for_folder(app: AppHandle, cwd: String) -> Result<Option<String>, String> {
    let l = logins(&app)?;
    let home = linux_home(&app);
    with_index(&app, |i| i.account_for_folder(&cwd, &l, home.as_deref()))
}

/// Where a new account goes: next to the first WSL account's folder.
fn add_account_context(app: &AppHandle) -> Result<(String, String, String, Vec<String>, Vec<&'static str>), String> {
    let dirs = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.clone();
    let first = dirs
        .iter()
        .find(|d| wsl_distro(&d.path).is_some())
        .ok_or("Adding an account needs Claude Code in WSL (native Windows comes later).")?;
    let distro = wsl_distro(&first.path).unwrap_or_default();
    let first_linux = wsl_linux_path(&first.path.to_string_lossy()).ok_or("Can't name that folder in WSL.")?;
    let home = first_linux.rsplit_once('/').map(|(h, _)| h.to_string()).ok_or("Can't find the home folder.")?;
    let unc_home = first.path.parent().ok_or("Can't find the home folder.")?.to_path_buf();
    let existing: Vec<String> = ezzio_core::accounts::sibling_roots(&unc_home)
        .iter()
        .filter(|p| p.exists())
        .filter_map(|p| wsl_linux_path(&p.to_string_lossy()))
        .collect();
    let present: Vec<&'static str> = ezzio_core::accounts::SHAREABLE.iter().copied().filter(|w| first.path.join(w).exists()).collect();
    Ok((distro, home, first_linux, existing, present))
}

#[tauri::command(async)]
fn add_account_preview(app: AppHandle, account: AddAccount) -> Result<AddPlan, String> {
    let (_, home, first, existing, present) = add_account_context(&app)?;
    add_account_plan(&home, &first, &existing, &account, &present).map_err(|e| e.to_string())
}

/// Creates the account folder (and links, if asked) inside WSL, then adds it
/// to Ezzio's folders. Returns the folder for opening its sign-in tab.
#[tauri::command(async)]
fn add_account_apply(app: AppHandle, account: AddAccount) -> Result<String, String> {
    let (distro, home, first, existing, present) = add_account_context(&app)?;
    let plan = add_account_plan(&home, &first, &existing, &account, &present).map_err(|e| e.to_string())?;
    for step in &plan.steps {
        let mut args: Vec<&str> = vec!["-d", &distro, "-e"];
        args.extend(step.argv.iter().map(String::as_str));
        let out = discover::wsl(&args).ok_or_else(|| format!("{}: WSL didn't answer.", step.label))?;
        if !out.status.success() {
            return Err(format!("{} failed: {}", step.label, String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    let unc = unc_for(&format!(r"\\wsl.localhost\{distro}\x"), &plan.dir).ok_or("Can't name the new folder.")?;
    let path = PathBuf::from(&unc);
    {
        let state = app.state::<AppState>();
        let mut dirs = state.dirs.lock().map_err(|e| e.to_string())?;
        if !dirs.iter().any(|d| d.path == path) {
            dirs.push(ezzio_core::sources::ConfigDir { label: format!("WSL {distro} ~/{}", plan.dir.rsplit('/').next().unwrap_or("")), path });
        }
    }
    if account.share_sessions {
        app.state::<AppState>().linked.lock().map_err(|e| e.to_string())?.insert(PathBuf::from(&unc));
    }
    with_index(&app, |i| i.set_pending_account_name(&unc, &account.name))?;
    let _ = app.emit("dirs-ready", ());
    let _ = app.emit("accounts-changed", ());
    Ok(unc)
}

#[derive(Serialize)]
struct ResumeAsResult {
    tab: TabInfo,
    /// Shown to the user, e.g. that a copy was made (§11.1).
    note: Option<String>,
}

/// Resume as another account: copies the transcript into that account's
/// folder when needed (never overwriting), then opens it there.
#[tauri::command(async)]
fn resume_as_account(app: AppHandle, session_id: String, org: String, cols: u16, rows: u16) -> Result<ResumeAsResult, String> {
    let l = logins(&app)?;
    let target = l.iter().find(|(_, i)| i.org == org).map(|(d, _)| d.clone()).ok_or("That account has no signed-in folder.")?;
    let name = with_index(&app, |i| i.accounts(&l))?.into_iter().find(|a| a.org == org).map(|a| a.name).unwrap_or_default();
    let s = with_index(&app, |i| i.get(&session_id))?.ok_or("This session is no longer in Ezzio.")?;
    if s.from_archive {
        return Err("Claude Code deleted this transcript, so it can't be resumed.".into());
    }
    let linked = app.state::<AppState>().linked.lock().map_err(|e| e.to_string())?.contains(&PathBuf::from(&target));
    let mut note = None;
    // A shared (linked) sessions folder already has the file; Claude Code then
    // offers "Copy to <account> and continue" itself.
    if !linked {
        match resume_as(Path::new(&s.path), &s.project, Path::new(&target)) {
            ResumeAs::CopyFirst { from, to } => {
                copy_for_resume(&from, &to).map_err(|e| e.to_string())?;
                note = Some(format!("Copied this session into {name}'s folder to resume it there. The original is unchanged."));
            }
            ResumeAs::Direct => {
                let copy = Path::new(&target).join("projects").join(&s.project).join(format!("{}.jsonl", s.id));
                if copy_is_stale(Path::new(&s.path), &copy) {
                    return Err(format!(
                        "{name} already has an earlier copy of this session, without the turns made since. Ezzio won't overwrite it; open that copy from {name}'s sessions, or continue here."
                    ));
                }
            }
        }
    }
    let tab = open_tab(app, TabTarget::ResumeIn { session_id, config_dir: target }, cols, rows)?;
    Ok(ResumeAsResult { tab, note })
}

/// Looks for Claude Code folders again (after an account was added).
#[tauri::command(async)]
fn rediscover(app: AppHandle) -> Result<(), String> {
    setup_cmds::refresh_dirs(&app)
}

/// From the tray popover: brings the main window forward and hides the popover.
#[tauri::command]
fn show_main_window(app: AppHandle) {
    if let Some(p) = app.get_webview_window(tray::POPOVER) {
        let _ = p.hide();
    }
    tray::show_main(&app);
}

/// Tray Quit: asks the window first while Claude Code runs in any tab.
pub(crate) fn request_quit<R: Runtime>(app: &AppHandle<R>) {
    if app.state::<AppState>().ptys.running() > 0 {
        tray::show_main(app);
        let _ = app.emit("quit-requested", ());
    } else {
        app.exit(0);
    }
}

/// Stops every tab and quits (after the user confirmed).
#[tauri::command]
fn quit_app(app: AppHandle) {
    app.state::<AppState>().ptys.close_all();
    app.exit(0);
}

/// Sessions matching a search, best first.
#[tauri::command(async)]
fn search(app: AppHandle, q: String) -> Result<Vec<SearchHit>, String> {
    let state = app.state::<AppState>();
    let index = state.index.lock().map_err(|e| e.to_string())?;
    index.search(&q, 200).map_err(|e| e.to_string())
}

/// The prompts Claude Code kept in history.jsonl for one session.
#[tauri::command(async)]
fn session_history(app: AppHandle, id: String) -> Result<Vec<HistoryPrompt>, String> {
    let state = app.state::<AppState>();
    let index = state.index.lock().map_err(|e| e.to_string())?;
    index.history_prompts(&id).map_err(|e| e.to_string())
}

/// The last folder of the session's working directory, else Claude Code's
/// encoded project folder name.
fn project_name(cwd: Option<&str>, project_dir: &str) -> String {
    cwd.and_then(|c| c.rsplit(['/', '\\']).find(|s| !s.is_empty()))
        .unwrap_or(project_dir)
        .to_string()
}

#[tauri::command(async)]
fn is_live(app: AppHandle) -> bool {
    app.state::<AppState>().live.load(std::sync::atomic::Ordering::SeqCst)
}

#[tauri::command(async)]
fn list_unread(app: AppHandle) -> Result<Vec<NumberedUnread>, String> {
    app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.list().map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn mark_read(app: AppHandle, session_id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|e| e.to_string())?;
    store.mark_read(&session_id).map_err(|e| e.to_string())?;
    let all = store.list().map_err(|e| e.to_string())?;
    drop(store);
    publish(&app, &all);
    Ok(())
}

#[tauri::command(async)]
fn mark_all_read(app: AppHandle) -> Result<(), String> {
    mark_all_read_inner(&app);
    Ok(())
}

pub(crate) fn mark_all_read_inner<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let Ok(store) = state.store.lock() else { return };
    let _ = store.clear_all();
    drop(store);
    publish(app, &[]);
}

fn publish<R: Runtime>(app: &AppHandle<R>, all: &[NumberedUnread]) {
    tray::set_count(app, all.len() as u32);
    let _ = app.emit("unread-changed", all);
}

#[tauri::command(async)]
fn connect_preview(app: AppHandle) -> Result<Vec<ConnectItem>, String> {
    let dirs = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.clone();
    let mut items = Vec::new();
    for dir in dirs {
        let settings = dir.path.join("settings.json");
        let supported = discover::hook_supported(&dir);
        // One unreadable settings.json must not hide the other folders.
        let (installed, install_before, install_after, error) = match discover::plan_connect(&dir) {
            Ok(plan) => (plan.already_installed, plan.before, plan.after, None),
            Err(e) => (false, String::new(), String::new(), Some(e)),
        };
        items.push(ConnectItem {
            label: dir.label.clone(),
            settings_path: settings.to_string_lossy().into_owned(),
            supported,
            installed,
            install_before,
            install_after,
            error,
        });
    }
    Ok(items)
}

/// Copies the hook script into `<dir>/ezzio/` and adds it to settings.json.
/// `approved_before` is the settings text the user saw in the preview; if the
/// file changed since, nothing is written. Returns the backup file path.
#[tauri::command(async)]
fn connect_apply(app: AppHandle, settings_path: String, approved_before: String) -> Result<String, String> {
    let dir = find_dir(&app, &settings_path)?;
    let target_dir = dir.path.join("ezzio");
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    if discover::uses_scripts(&dir) {
        for (resource, name) in [
            ("hook/ezzio-stop-hook.sh", ezzio_core::hooks::HOOK_MARKER),
            ("hook/ezzio-statusline.sh", ezzio_core::hooks::STATUSLINE_MARKER),
        ] {
            let script = app.path().resolve(resource, BaseDirectory::Resource).map_err(|e| e.to_string())?;
            fs::copy(&script, target_dir.join(name)).map_err(|e| e.to_string())?;
        }
    }
    let plan = discover::plan_connect(&dir)?;
    if plan.already_installed {
        return Ok(String::new());
    }
    apply_approved(&plan, &approved_before, Utc::now()).map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn disconnect_preview(settings_path: String) -> Result<(String, String), String> {
    let plan = plan_uninstall(&PathBuf::from(settings_path)).map_err(|e| e.to_string())?;
    Ok((plan.before, plan.after))
}

#[tauri::command(async)]
fn disconnect_apply(settings_path: String, approved_before: String) -> Result<String, String> {
    let plan = plan_uninstall(&PathBuf::from(settings_path)).map_err(|e| e.to_string())?;
    if plan.after == plan.before {
        return Ok(String::new());
    }
    apply_approved(&plan, &approved_before, Utc::now())
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| e.to_string())
}

fn find_dir(app: &AppHandle, settings_path: &str) -> Result<ezzio_core::sources::ConfigDir, String> {
    let state = app.state::<AppState>();
    let dirs = state.dirs.lock().map_err(|e| e.to_string())?;
    dirs.iter()
        .find(|d| d.path.join("settings.json").to_string_lossy() == settings_path)
        .filter(|d| discover::hook_supported(d))
        .cloned()
        .ok_or_else(|| "This folder can't be connected yet.".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // A second start (Start menu, shortcut) shows the running Ezzio instead
        // of opening another copy on the same data.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)))
        .register_asynchronous_uri_scheme_protocol(files_cmds::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || responder.respond(files_cmds::serve(&app, &request)));
        })
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // config.json first: it says where the data folder is. Before
            // setup picks one, the window reads from in-memory stores.
            let root = setup_cmds::root(app.handle())?;
            fs::create_dir_all(&root)?;
            let config = ezzio_core::setup::load(&root, &root).map_err(|e| Box::new(std::io::Error::other(e.to_string())))?;
            let db = match &config.data_dir {
                Some(d) => {
                    fs::create_dir_all(d)?;
                    PathBuf::from(d).join("ezzio.db")
                }
                None => PathBuf::from(":memory:"),
            };
            app.manage(setup_cmds::Setup::new(root, config));
            app.manage(vault_cmds::Session::default());
            app.manage(projects_cmds::Projects::default());
            app.manage(clipboard::Clips::default());
            app.manage(trust_cmds::Watches::default());
            app.manage(machine_cmds::PluginQueue::default());
            clipboard::start(app.handle().clone());
            let store = UnreadStore::open(&db).map_err(|e| Box::new(std::io::Error::other(e.to_string())))?;
            let index = Index::open(&db).map_err(|e| Box::new(std::io::Error::other(e.to_string())))?;
            let count = store.list().map(|l| l.len() as u32).unwrap_or(0);
            app.manage(AppState {
                store: Mutex::new(store),
                index: Mutex::new(index),
                dirs: Mutex::new(Vec::new()),
                live: std::sync::atomic::AtomicBool::new(false),
                ptys: pty::PtyManager::default(),
                linked: Mutex::new(std::collections::HashSet::new()),
            });

            tray::create(app.handle())?;
            tray::create_popover(app.handle())?;
            tray::set_count(app.handle(), count);

            if let Some(window) = app.get_webview_window("main") {
                // Started with Windows: stay in the tray until clicked.
                if !std::env::args().any(|a| a == autostart::BACKGROUND_ARG) {
                    let _ = window.show();
                }
                let w = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        // Minimize, not hide: the taskbar button and its
                        // unread count stay, like Teams. Quit is in the tray menu.
                        api.prevent_close();
                        let _ = w.minimize();
                    }
                });
            }

            // Discovery can wait on WSL, so it runs off the main thread.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let dirs = discover::config_dirs(&setup_cmds::extra_folders(&handle));
                let linked = discover::linked_projects(&dirs);
                if let Ok(mut l) = handle.state::<AppState>().linked.lock() {
                    *l = linked;
                }
                if let Ok(mut d) = handle.state::<AppState>().dirs.lock() {
                    *d = dirs;
                }
                let _ = handle.emit("dirs-ready", ());
                setup_cmds::start_background(&handle);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sessions,
            is_live,
            session_history,
            get_session,
            search,
            rename_session,
            set_archived,
            set_pinned,
            set_hidden,
            list_groups,
            create_group,
            rename_group,
            delete_group,
            add_to_group,
            remove_from_group,
            resume_command_for,
            delete_preview,
            delete_sessions,
            open_tab,
            write_tab,
            resize_tab,
            close_tab,
            list_tabs,
            tab_backlog,
            popout_tab,
            recent_folders,
            config_dirs,
            quit_app,
            get_skip_permissions,
            list_commands,
            save_pasted_image,
            type_dropped_paths,
            tab_status,
            account_usage,
            session_usage,
            show_main_window,
            recent_commands,
            rediscover,
            list_accounts,
            set_account,
            set_default_account,
            list_folder_rules,
            browser::open_url,
            clipboard::clipboard_recent,
            clipboard::clipboard_now,
            clipboard::clipboard_copy,
            clipboard::clipboard_text,
            clipboard::copy_secret,
            trust_cmds::forget_trusted,
            setup_cmds::setup_state,
            setup_cmds::choose_data_dir,
            setup_cmds::add_source_folder,
            setup_cmds::remove_source_folder,
            setup_cmds::finish_setup,
            setup_cmds::storage_info,
            setup_cmds::move_data_dir,
            set_folder_rule,
            remove_folder_rule,
            account_for_folder,
            add_account_preview,
            add_account_apply,
            resume_as_account,
            set_skip_permissions,
            get_subagent,
            list_unread,
            mark_read,
            mark_all_read,
            connect_preview,
            connect_apply,
            disconnect_preview,
            disconnect_apply,
            files_cmds::list_files,
            files_cmds::list_links,
            files_cmds::can_read_photos,
            files_cmds::file_text,
            files_cmds::file_bytes,
            files_cmds::open_file,
            files_cmds::rename_file,
            files_cmds::delete_files,
            files_cmds::attach_to_session,
            files_cmds::attach_files,
            files_cmds::add_files_to_group,
            files_cmds::clean_up_preview,
            files_cmds::clean_up,
            files_cmds::open_link,
            projects_cmds::list_projects,
            projects_cmds::refresh_projects,
            projects_cmds::fetch_project,
            projects_cmds::set_repo_email,
            projects_cmds::set_git_label,
            projects_cmds::email_is_fine,
            projects_cmds::project_folder_preview,
            projects_cmds::create_project_folder,
            projects_cmds::project_connect_preview,
            projects_cmds::connect_options,
            projects_cmds::project_connect_run,
            projects_cmds::pieces_preview,
            projects_cmds::add_pieces,
            skills_cmds::list_skills,
            skills_cmds::skill_sessions,
            skills_cmds::skill_switch_preview,
            skills_cmds::skill_switch_apply,
            skills_cmds::open_skill_file,
            autostart::get_autostart,
            autostart::set_autostart,
            machine_cmds::check_machine,
            machine_cmds::install_wsl,
            machine_cmds::open_setup_tab,
            transfer_cmds::transfer_inventory,
            transfer_cmds::transfer_export,
            transfer_cmds::transfer_plan,
            transfer_cmds::transfer_import,
            vault_cmds::vault_status,
            vault_cmds::set_pin,
            vault_cmds::unlock_vault,
            vault_cmds::lock_vault,
            vault_cmds::change_pin,
            vault_cmds::erase_protected,
            vault_cmds::list_secrets,
            vault_cmds::reveal_secret,
            vault_cmds::not_a_secret,
            vault_cmds::protect_text,
            vault_cmds::protect_file,
            vault_cmds::unprotect_file
        ])
        .build(tauri::generate_context!())
        .expect("error while building Ezzio")
        .run(|app, event| {
            // However Ezzio ends, no Claude Code process is left behind.
            if let tauri::RunEvent::Exit = event {
                app.state::<AppState>().ptys.close_all();
            }
        });
}
