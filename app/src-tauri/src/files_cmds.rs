//! Files, photos & links: the background worker that collects them, the
//! pictures the window shows, and what can be done with each file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use ezzio_core::error::CoreError;
use ezzio_core::files::{FileRow, LinkRow};
use ezzio_core::index::Index;
use serde::Serialize;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::setup_cmds::data_dir;
use crate::skills_cmds::open;
use crate::state::AppState;
use crate::with_index;

const POLL: Duration = Duration::from_secs(10);
/// Tell the window about new files this often during a long first read.
const PROGRESS_EVERY: Duration = Duration::from_secs(3);
/// Pictures are served under this scheme, by file number only.
pub const SCHEME: &str = "ezzio-file";
/// Types that open in a viewer. Anything else (scripts, programs) is shown in
/// its folder instead, so a click never runs something.
const VIEWABLE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "pdf", "txt", "md", "log", "csv", "tsv", "json", "xml", "yml", "yaml", "toml", "doc", "docx", "xls",
    "xlsx", "ppt", "pptx", "odt", "ods", "rtf",
];

/// Whether Windows can read text in photos (known once the worker starts).
static CAN_READ: AtomicBool = AtomicBool::new(true);

/// Collects files and links on its own thread and database connection, so
/// neither the window nor the session list waits for it.
pub fn start<R: Runtime>(app: AppHandle<R>, data: PathBuf) {
    thread::spawn(move || {
        let Ok(index) = Index::open(&data.join("ezzio.db")) else { return };
        let reader = crate::ocr::Reader::new();
        CAN_READ.store(reader.is_some(), Ordering::Relaxed);
        loop {
            let mut told = Instant::now();
            let mut pending = false;
            let mut tell = |now: bool, pending: &mut bool| {
                if *pending && (now || told.elapsed() >= PROGRESS_EVERY) {
                    let _ = app.emit("files-changed", ());
                    told = Instant::now();
                    *pending = false;
                }
            };
            while index.scan_files(&data, 1, Utc::now()).unwrap_or(0) > 0 {
                pending = true;
                tell(false, &mut pending);
            }
            let dirs = app.state::<AppState>().dirs.lock().map(|d| d.clone()).unwrap_or_default();
            for d in &dirs {
                pending |= index.scan_pastes(&data, &d.path, Utc::now()).unwrap_or(false);
            }
            tell(true, &mut pending);
            if let Some(reader) = &reader {
                while let Ok(Some((key, path))) = index.next_unread_photo(&data) {
                    // A picture Windows can't read counts as one without text.
                    let text = fs::read(&path).ok().and_then(|b| reader.read(&b).ok()).unwrap_or_default();
                    if index.set_photo_text(&data, &key, &text).is_err() {
                        break;
                    }
                    pending = true;
                    tell(false, &mut pending);
                }
                tell(true, &mut pending);
            }
            thread::sleep(POLL);
        }
    });
}

fn data<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    data_dir(app).ok_or_else(|| "Finish setup first: Ezzio has no data folder yet.".into())
}

/// `ezzio-file://localhost/<id>`: one saved photo.
pub fn serve(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let photo = || -> Option<(Vec<u8>, &'static str)> {
        let id: i64 = request.uri().path().trim_matches('/').parse().ok()?;
        let dir = data_dir(app)?;
        let file = {
            let state = app.state::<AppState>();
            let index = state.index.lock().ok()?;
            index.file_place(&dir, id).ok()?.saved?
        };
        let name = file.to_string_lossy().trim_end_matches(".sealed").to_string();
        let mime = match name.rsplit('.').next()? {
            "png" => "image/png",
            "jpg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            _ => return None,
        };
        // A protected photo only while the section is open.
        let bytes = crate::vault_cmds::maybe_key(app, |i, k| i.file_content(&file, k)).ok()?;
        Some((bytes, mime))
    };
    let reply = Response::builder().header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    match photo() {
        Some((bytes, mime)) => reply.header(header::CONTENT_TYPE, mime).header(header::CACHE_CONTROL, "no-store").body(bytes),
        None => reply.status(StatusCode::NOT_FOUND).body(Vec::new()),
    }
    .unwrap_or_default()
}

#[tauri::command(async)]
pub fn list_files(app: AppHandle, query: String, session: Option<String>) -> Result<Vec<FileRow>, String> {
    with_index(&app, |i| i.files(&query, session.as_deref()))
}

#[tauri::command(async)]
pub fn list_links(app: AppHandle, query: String, session: Option<String>) -> Result<Vec<LinkRow>, String> {
    with_index(&app, |i| i.links(&query, session.as_deref()))
}

/// Whether text in photos can be searched on this PC.
#[tauri::command]
pub fn can_read_photos() -> bool {
    CAN_READ.load(Ordering::Relaxed)
}

/// The start of a saved text file, for the preview.
#[tauri::command(async)]
pub fn file_text(app: AppHandle, id: i64) -> Result<String, String> {
    let dir = data(&app)?;
    let file = with_index(&app, |i| i.file_place(&dir, id))?.saved.ok_or("That file isn't saved in Ezzio.")?;
    let bytes = crate::vault_cmds::maybe_key(&app, |i, k| i.file_content(&file, k))?;
    Ok(String::from_utf8_lossy(&bytes[..bytes.len().min(200_000)]).into_owned())
}

/// A saved file's content, for copying.
#[tauri::command(async)]
pub fn file_bytes(app: AppHandle, id: i64) -> Result<tauri::ipc::Response, String> {
    let dir = data(&app)?;
    let file = with_index(&app, |i| i.file_place(&dir, id))?.saved.ok_or("That file isn't saved in Ezzio.")?;
    crate::vault_cmds::maybe_key(&app, |i, k| i.file_content(&file, k)).map(tauri::ipc::Response::new)
}

/// Opens a file, or shows it in its folder. Returns false when a file that
/// could run something was shown instead of opened.
#[tauri::command(async)]
pub fn open_file(app: AppHandle, id: i64, in_folder: bool) -> Result<bool, String> {
    let dir = data(&app)?;
    let place = with_index(&app, |i| i.file_place(&dir, id))?;
    let file = match (place.saved, place.origin) {
        (Some(saved), _) => saved,
        (None, Some(path)) => project_file(&app, &place.session_id, &path)?,
        _ => return Err("Ezzio doesn't know where that file is.".into()),
    };
    if !file.is_file() {
        return Err("That file isn't there any more.".into());
    }
    if file.to_string_lossy().ends_with(".sealed") {
        // Opening it elsewhere would mean writing it to disk in the open.
        return Err("This file is protected: it's only shown inside Ezzio.".into());
    }
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let view = !in_folder && VIEWABLE.contains(&ext.as_str());
    open(&file, !view)?;
    Ok(view || in_folder)
}

/// An edited file's path as this program sees it (WSL paths from Windows).
fn project_file(app: &AppHandle, session: &str, path: &str) -> Result<PathBuf, String> {
    let config_dir = with_index(app, |i| i.get(session))?.map(|s| s.config_dir).unwrap_or_default();
    let dirs = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.clone();
    let dir = dirs.iter().find(|d| d.path.to_string_lossy() == config_dir).or_else(|| dirs.first());
    Ok(dir.map_or_else(|| PathBuf::from(path), |d| crate::discover::local_path(d, path)))
}

#[tauri::command(async)]
pub fn rename_file(app: AppHandle, id: i64, name: String) -> Result<(), String> {
    with_index(&app, |i| i.rename_file(id, &name))?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn delete_files(app: AppHandle, ids: Vec<i64>) -> Result<(), String> {
    let dir = data(&app)?;
    with_index(&app, |i| i.delete_files(&dir, &ids))?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn attach_to_session(app: AppHandle, ids: Vec<i64>, session: String) -> Result<(), String> {
    with_index(&app, |i| i.attach_to_session(&ids, &session, Utc::now()))?;
    changed(&app);
    Ok(())
}

/// "+ Attach file": copies files from this PC into Ezzio, under a session.
#[tauri::command(async)]
pub fn attach_files(app: AppHandle, session: String, paths: Vec<String>) -> Result<(), String> {
    let dir = data(&app)?;
    for p in &paths {
        with_index(&app, |i| i.attach_file(&dir, &session, Path::new(p), Utc::now()))?;
    }
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn add_files_to_group(app: AppHandle, group: i64, ids: Vec<i64>) -> Result<(), String> {
    with_index(&app, |i| i.add_files_to_group(group, &ids))?;
    changed(&app);
    Ok(())
}

#[derive(Serialize)]
pub struct CleanUp {
    count: usize,
    bytes: i64,
}

/// What "Clean up older than…" would delete: saved copies only.
#[tauri::command(async)]
pub fn clean_up_preview(app: AppHandle, days: u32) -> Result<CleanUp, String> {
    let (ids, bytes) = with_index(&app, |i| older(i, days))?;
    Ok(CleanUp { count: ids.len(), bytes })
}

#[tauri::command(async)]
pub fn clean_up(app: AppHandle, days: u32) -> Result<(), String> {
    let dir = data(&app)?;
    with_index(&app, |i| {
        let (ids, _) = older(i, days)?;
        i.delete_files(&dir, &ids)
    })?;
    changed(&app);
    Ok(())
}

fn older(index: &Index, days: u32) -> Result<(Vec<i64>, i64), CoreError> {
    index.files_before(Utc::now() - chrono::Duration::days(days.max(1).into()))
}

fn changed(app: &AppHandle) {
    let _ = app.emit("files-changed", ());
}

/// Opens a web address in the default browser.
#[tauri::command(async)]
pub fn open_link(url: String) -> Result<(), String> {
    let web = url.starts_with("https://") || url.starts_with("http://");
    if !web || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return Err("Ezzio only opens web addresses.".into());
    }
    #[cfg(windows)]
    let mut cmd = {
        // Not `cmd /c start`: that would treat & in an address as a command.
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(&url).spawn().map(|_| ()).map_err(|e| e.to_string())
}
