//! Ezzio desktop app (M1): tray, done alerts, session list, Connect screen.

mod discover;
mod state;
mod tray;
mod watch;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};

use ezzio_core::hooks::{apply_approved, plan_install, plan_uninstall};
use ezzio_core::session::{parse_session, session_status, SessionStatus};
use ezzio_core::sources::list_session_files;
use ezzio_core::unread::{NumberedUnread, UnreadStore};

use state::AppState;

const MAX_SESSIONS: usize = 200;

#[derive(Serialize)]
struct SessionRow {
    id: String,
    title: String,
    project: String,
    cwd: Option<String>,
    last_activity: Option<DateTime<Utc>>,
    org_ids: Vec<String>,
    prompts: u32,
    running: bool,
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
    let dirs = state.dirs.lock().map_err(|e| e.to_string())?.clone();
    let unread: HashMap<String, u32> = state
        .store
        .lock()
        .map_err(|e| e.to_string())?
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|n| (n.entry.session_id, n.n))
        .collect();
    let mut cache = state.cache.lock().map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for dir in &dirs {
        for path in list_session_files(dir).into_iter().take(MAX_SESSIONS) {
            let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            let summary = match (cache.get(&path), modified) {
                (Some((t, s)), Some(m)) if *t == m => s.clone(),
                _ => match parse_session(&path) {
                    Ok(s) => {
                        if let Some(m) = modified {
                            cache.insert(path.clone(), (m, s.clone()));
                        }
                        s
                    }
                    Err(_) => continue,
                },
            };
            rows.push(SessionRow {
                unread_n: unread.get(&summary.id).copied(),
                project: summary
                    .cwd
                    .as_deref()
                    .and_then(|c| c.rsplit(['/', '\\']).find(|s| !s.is_empty()))
                    .unwrap_or(&summary.project_dir)
                    .to_string(),
                id: summary.id,
                title: summary.title,
                cwd: summary.cwd,
                last_activity: summary.last_activity,
                org_ids: summary.org_ids,
                prompts: summary.prompts,
                running: session_status(summary.waiting_on_claude, summary.last_activity, Utc::now())
                    == SessionStatus::Running,
            });
        }
    }
    rows.sort_by(|a, b| b.last_activity.cmp(&a.last_activity));
    rows.truncate(MAX_SESSIONS);
    Ok(rows)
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
        let (installed, install_before, install_after, error) =
            match plan_install(&settings, &discover::hook_command(&dir)) {
                Ok(plan) => (plan.already_installed, plan.before, plan.after, None),
                Err(e) => (false, String::new(), String::new(), Some(e.to_string())),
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
    let script = app
        .path()
        .resolve("hook/ezzio-stop-hook.sh", BaseDirectory::Resource)
        .map_err(|e| e.to_string())?;
    let target_dir = dir.path.join("ezzio");
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    fs::copy(&script, target_dir.join(ezzio_core::hooks::HOOK_MARKER)).map_err(|e| e.to_string())?;
    let plan = plan_install(&PathBuf::from(&settings_path), &discover::hook_command(&dir)).map_err(|e| e.to_string())?;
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
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            fs::create_dir_all(&data_dir)?;
            let store = UnreadStore::open(&data_dir.join("ezzio.db"))
                .map_err(|e| Box::new(std::io::Error::other(e.to_string())))?;
            let count = store.list().map(|l| l.len() as u32).unwrap_or(0);
            app.manage(AppState {
                store: Mutex::new(store),
                dirs: Mutex::new(Vec::new()),
                cache: Mutex::new(HashMap::new()),
            });

            tray::create(app.handle())?;
            tray::set_count(app.handle(), count);

            if let Some(window) = app.get_webview_window("main") {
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
                let dirs = discover::config_dirs();
                if let Ok(mut d) = handle.state::<AppState>().dirs.lock() {
                    *d = dirs;
                }
                let _ = handle.emit("dirs-ready", ());
                watch::start(handle);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sessions,
            list_unread,
            mark_read,
            mark_all_read,
            connect_preview,
            connect_apply,
            disconnect_preview,
            disconnect_apply
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ezzio");
}
