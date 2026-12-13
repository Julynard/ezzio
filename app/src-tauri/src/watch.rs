//! Polls each folder's `ezzio/events.jsonl` and raises done alerts.

use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;

use ezzio_core::alerts::process_events;
use ezzio_core::events::read_new_events;

use crate::state::AppState;
use crate::tray;

const POLL: Duration = Duration::from_secs(1);

pub fn start<R: Runtime>(app: AppHandle<R>) {
    thread::spawn(move || loop {
        poll_once(&app);
        thread::sleep(POLL);
    });
}

fn poll_once<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let dirs = state.dirs.lock().map(|d| d.clone()).unwrap_or_default();
    for dir in dirs {
        let events_path = dir.path.join("ezzio").join("events.jsonl");
        let key = events_path.to_string_lossy().into_owned();
        let Ok(store) = state.store.lock() else { return };
        let offset = store.get_offset(&key).unwrap_or(0);
        let Ok((events, next)) = read_new_events(&events_path, offset) else { continue };
        if next == offset && events.is_empty() {
            continue;
        }
        let events: Vec<_> = events
            .into_iter()
            .map(|mut e| {
                // Paths in WSL events are Linux paths; read them through \\wsl.localhost.
                e.transcript_path = e.transcript_path.map(|p| to_host_path(&dir.path, &p));
                e
            })
            .collect();
        let alerts = process_events(&store, &events).unwrap_or_default();
        let _ = store.set_offset(&key, next);
        let all = store.list().unwrap_or_default();
        drop(store);

        for a in &alerts {
            let _ = app
                .notification()
                .builder()
                .title("Ezzio")
                .body(format!("{} · {} is done", a.n, a.entry.title))
                .show();
        }
        tray::set_count(app, all.len() as u32);
        let _ = app.emit("unread-changed", &all);
    }
}

/// Maps a Linux path from inside WSL to the host path under the same distro
/// root, e.g. `/home/dev/.claude/projects/x.jsonl` with config dir
/// `\\wsl.localhost\Ubuntu\home\dev\.claude` -> `\\wsl.localhost\Ubuntu\home\dev\.claude\projects\x.jsonl`.
fn to_host_path(config_dir: &std::path::Path, linux_path: &str) -> String {
    let dir = config_dir.to_string_lossy();
    let Some(prefix) = dir
        .strip_prefix(r"\\wsl.localhost\")
        .or_else(|| dir.strip_prefix(r"\\wsl$\"))
        .and_then(|rest| rest.split('\\').next())
    else {
        return linux_path.to_string();
    };
    format!(r"\\wsl.localhost\{prefix}{}", linux_path.replace('/', "\\"))
}
