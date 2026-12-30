//! Answers Claude Code's "Do you trust this folder?" for folders the person
//! already said Yes to (see ezzio_core::trust). Ezzio remembers a folder
//! only when the person picked Yes themselves and Claude Code kept running.

use std::collections::HashMap;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use ezzio_core::trust::{Choice, Watch, ANSWER_YES};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::state::AppState;

#[derive(Default)]
pub struct Watches(Mutex<HashMap<u32, Watch>>);

#[derive(Clone, Serialize)]
struct Trusted {
    id: u32,
    config_dir: String,
    folder: String,
}

fn config_dir<R: Runtime>(app: &AppHandle<R>, id: u32) -> Option<String> {
    app.state::<AppState>().ptys.list().into_iter().find(|t| t.id == id && !t.tool).map(|t| t.config_dir)
}

fn alive<R: Runtime>(app: &AppHandle<R>, id: u32) -> bool {
    app.state::<AppState>().ptys.list().iter().any(|t| t.id == id && t.alive)
}

/// Each piece of a tab's output, before it goes to the window.
pub fn output<R: Runtime>(app: &AppHandle<R>, id: u32, data: &str) {
    let watches = app.state::<Watches>();
    let Ok(mut all) = watches.0.lock() else { return };
    let watch = all.entry(id).or_default();
    let Some(folder) = watch.feed(data) else { return };
    let Some(dir) = config_dir(app, id) else { return };
    let trusted = app.state::<AppState>().index.lock().ok().and_then(|i| i.is_trusted(&dir, &folder).ok()).unwrap_or(false);
    if !trusted {
        // The person answers; `input` sees which answer they pick.
        return;
    }
    // Stop watching first, so nothing answers twice.
    watch.done();
    drop(all);
    let app = app.clone();
    thread::spawn(move || {
        // Give the question a moment to start reading keys.
        thread::sleep(Duration::from_millis(400));
        for key in ANSWER_YES {
            if app.state::<AppState>().ptys.write(id, key).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(150));
        }
        let _ = app.emit("trust-answered", Trusted { id, config_dir: dir, folder });
    });
}

/// What the person types into a tab, after it was sent.
pub fn input<R: Runtime>(app: &AppHandle<R>, id: u32, data: &str) {
    if !data.contains('\r') {
        return;
    }
    let (folder, choice) = {
        let watches = app.state::<Watches>();
        let Ok(mut all) = watches.0.lock() else { return };
        let Some(watch) = all.get_mut(&id) else { return };
        let Some(folder) = watch.asked().map(str::to_string) else { return };
        let choice = watch.selected();
        watch.done();
        (folder, choice)
    };
    if choice != Some(Choice::Yes) {
        return;
    }
    let Some(dir) = config_dir(app, id) else { return };
    let app = app.clone();
    thread::spawn(move || {
        // "No, exit" ends the session; still running means Yes was taken.
        thread::sleep(Duration::from_secs(3));
        if !alive(&app, id) {
            return;
        }
        let saved = app.state::<AppState>().index.lock().ok().map(|i| i.trust_folder(&dir, &folder).is_ok()).unwrap_or(false);
        if saved {
            let _ = app.emit("trust-remembered", Trusted { id, config_dir: dir, folder });
        }
    });
}

pub fn closed<R: Runtime>(app: &AppHandle<R>, id: u32) {
    if let Ok(mut all) = app.state::<Watches>().0.lock() {
        all.remove(&id);
    }
}

#[tauri::command(async)]
pub fn forget_trusted(app: AppHandle, config_dir: String, folder: String) -> Result<(), String> {
    crate::with_index(&app, |i| i.forget_trusted(&config_dir, &folder))
}
