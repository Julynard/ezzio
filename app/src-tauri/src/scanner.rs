//! Keeps Ezzio's session index current: every few seconds, stat every session
//! file and index the new or changed ones. Runs on its own thread and its own
//! database connection, so the window never waits on a slow WSL share.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use ezzio_core::index::Index;
use ezzio_core::scan::{scan_dir_with, scan_history_only, scan_statuslines};

use crate::state::AppState;

const POLL: Duration = Duration::from_secs(5);
/// During a long first scan, tell the window about new rows this often.
const PROGRESS_EVERY: Duration = Duration::from_secs(2);

pub fn start<R: Runtime>(app: AppHandle<R>, db: PathBuf, archive_root: PathBuf) {
    thread::spawn(move || {
        let index = match Index::open(&db) {
            Ok(i) => i,
            Err(_) => return set_live(&app, false),
        };
        loop {
            let ok = scan_once(&app, &index, &archive_root);
            set_live(&app, ok);
            thread::sleep(POLL);
        }
    });
}

fn scan_once<R: Runtime>(app: &AppHandle<R>, index: &Index, archive_root: &PathBuf) -> bool {
    let dirs = app.state::<AppState>().dirs.lock().map(|d| d.clone()).unwrap_or_default();
    let mut ok = true;
    let mut last_emit = Instant::now();
    let mut pending = false;
    let linked = app.state::<AppState>().linked.lock().map(|l| l.clone()).unwrap_or_default();
    for dir in &dirs {
        if linked.contains(&dir.path) {
            // Its sessions are the linked folder's; only its own history is read.
            if scan_history_only(index, dir).unwrap_or(false) {
                pending = true;
            }
            continue;
        }
        let mut on_parsed = || {
            pending = true;
            if last_emit.elapsed() >= PROGRESS_EVERY {
                let _ = app.emit("index-changed", ());
                last_emit = Instant::now();
                pending = false;
            }
        };
        match scan_dir_with(index, archive_root, dir, Utc::now(), &mut on_parsed) {
            Ok(report) if report.missing > 0 || report.history_read => pending = true,
            Ok(_) => {}
            Err(_) => ok = false,
        }
    }
    if pending {
        let _ = app.emit("index-changed", ());
    }
    // Status lines saved by Ezzio's wrapper become usage samples.
    let mut usage = 0;
    for dir in &dirs {
        usage += scan_statuslines(index, dir).unwrap_or(0);
    }
    if usage > 0 {
        let _ = app.emit("usage-changed", ());
    }
    // Tabs started as "new session" learn which session Claude Code created.
    if let Ok(sessions) = index.list() {
        if app.state::<AppState>().ptys.adopt(&sessions) {
            let _ = app.emit("tabs-changed", ());
        }
    }
    ok
}

fn set_live<R: Runtime>(app: &AppHandle<R>, live: bool) {
    let state = app.state::<AppState>();
    if state.live.swap(live, Ordering::SeqCst) != live {
        let _ = app.emit("live-changed", live);
    }
}
