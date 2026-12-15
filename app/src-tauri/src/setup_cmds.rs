//! First-run setup (§7): the data folder, Claude Code folders added by hand,
//! and finishing setup. Until the Storage step picks a data folder, the window
//! reads from in-memory stores and nothing is scanned or written to disk.

use std::path::PathBuf;
use std::sync::{Mutex, Once};

use ezzio_core::index::Index;
use ezzio_core::setup::{check_data_folder, check_move, copy_data, data_size, default_data_folder, save, DataFolder, Drive, SetupConfig};
use ezzio_core::unread::UnreadStore;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::state::AppState;

pub struct Setup {
    /// Holds config.json; also the default data folder.
    pub root: PathBuf,
    pub config: Mutex<SetupConfig>,
    started: Once,
}

impl Setup {
    pub fn new(root: PathBuf, config: SetupConfig) -> Self {
        Setup { root, config: Mutex::new(config), started: Once::new() }
    }
}

/// Where config.json lives (the app data folder). Debug builds can point it
/// elsewhere with EZZIO_CONFIG_DIR, to walk through setup without touching
/// the real install.
pub fn root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, tauri::Error> {
    #[cfg(debug_assertions)]
    if let Ok(d) = std::env::var("EZZIO_CONFIG_DIR") {
        return Ok(PathBuf::from(d));
    }
    app.path().app_data_dir()
}

fn config<R: Runtime>(app: &AppHandle<R>) -> Option<SetupConfig> {
    app.state::<Setup>().config.lock().ok().map(|c| c.clone())
}

/// The chosen data folder, once the Storage step has picked one.
pub fn data_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    config(app)?.data_dir.map(PathBuf::from)
}

pub fn extra_folders<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    config(app).map(|c| c.extra_folders.iter().map(PathBuf::from).collect()).unwrap_or_default()
}

/// Starts the scanner and the done-alert watcher, once, when there is a data folder.
pub fn start_background<R: Runtime>(app: &AppHandle<R>) {
    let Some(dir) = data_dir(app) else { return };
    let app2 = app.clone();
    app.state::<Setup>().started.call_once(move || {
        crate::scanner::start(app2.clone(), dir.join("ezzio.db"), dir.join("archive"));
        crate::files_cmds::start(app2.clone(), dir.clone());
        crate::vault_cmds::start(app2.clone(), dir.clone());
        crate::watch::start(app2);
    });
}

fn update(app: &AppHandle, f: impl FnOnce(&mut SetupConfig)) -> Result<(), String> {
    let setup = app.state::<Setup>();
    let mut c = setup.config.lock().map_err(|e| e.to_string())?;
    let mut next = c.clone();
    f(&mut next);
    save(&setup.root, &next).map_err(|e| e.to_string())?;
    *c = next;
    Ok(())
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// This PC's own (fixed) drives and their free space.
#[cfg(windows)]
fn drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = format!("{}:\\", (b'A' + i) as char);
            let w = wide(&root);
            if unsafe { GetDriveTypeW(w.as_ptr()) } != DRIVE_FIXED {
                return None;
            }
            let mut free: u64 = 0;
            let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
            (ok != 0).then_some(Drive { root, free })
        })
        .collect()
}

#[cfg(not(windows))]
fn drives() -> Vec<Drive> {
    Vec::new()
}

/// A data folder must be on one of this PC's own drives (not a network or
/// removable one): SQLite needs a local disk.
fn on_fixed_drive(path: &str) -> bool {
    if !cfg!(windows) {
        return true;
    }
    let first = path.trim().chars().next().map(|c| c.to_ascii_uppercase());
    drives().iter().any(|d| d.root.chars().next() == first)
}

#[derive(Serialize)]
pub struct SetupState {
    setup_done: bool,
    data_dir: Option<String>,
    /// The folder to suggest in the Storage step.
    suggested: String,
    drives: Vec<Drive>,
    extra_folders: Vec<String>,
}

#[tauri::command(async)]
pub fn setup_state(app: AppHandle) -> Result<SetupState, String> {
    let c = config(&app).ok_or("Can't read Ezzio's settings.")?;
    let drives = drives();
    let root = app.state::<Setup>().root.clone();
    Ok(SetupState {
        setup_done: c.setup_done,
        data_dir: c.data_dir,
        suggested: default_data_folder(&drives, &root).to_string_lossy().into_owned(),
        drives,
        extra_folders: c.extra_folders,
    })
}

/// The Storage step: checks the folder, opens Ezzio's database there and
/// starts scanning. Once chosen, Settings › Storage moves it (move_data_dir).
#[tauri::command(async)]
pub fn choose_data_dir(app: AppHandle, path: String) -> Result<DataFolder, String> {
    if let Some(current) = data_dir(&app) {
        if current == PathBuf::from(path.trim()) {
            return Ok(DataFolder { has_data: current.join("ezzio.db").is_file(), path: current });
        }
        return Err(format!("Ezzio already keeps its data in {}. Move it in Settings › Storage.", current.display()));
    }
    if !on_fixed_drive(&path) {
        return Err("Pick a folder on one of this PC's own drives. Network and removable drives don't work.".into());
    }
    let state = app.state::<AppState>();
    let claude_dirs: Vec<PathBuf> = state.dirs.lock().map_err(|e| e.to_string())?.iter().map(|d| d.path.clone()).collect();
    let folder = check_data_folder(&path, &claude_dirs).map_err(|e| e.to_string())?;
    let db = folder.path.join("ezzio.db");
    let index = Index::open(&db).map_err(|e| e.to_string())?;
    let store = UnreadStore::open(&db).map_err(|e| e.to_string())?;
    update(&app, |c| c.data_dir = Some(folder.path.to_string_lossy().into_owned()))?;
    *state.index.lock().map_err(|e| e.to_string())? = index;
    *state.store.lock().map_err(|e| e.to_string())? = store;
    start_background(&app);
    let _ = app.emit("accounts-changed", ());
    Ok(folder)
}

pub fn refresh_dirs(app: &AppHandle) -> Result<(), String> {
    let dirs = crate::discover::config_dirs(&extra_folders(app));
    *app.state::<AppState>().linked.lock().map_err(|e| e.to_string())? = crate::discover::linked_projects(&dirs);
    *app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())? = dirs;
    let _ = app.emit("dirs-ready", ());
    let _ = app.emit("accounts-changed", ());
    Ok(())
}

/// "Add another folder…": a Claude Code folder Ezzio didn't find by itself.
#[tauri::command(async)]
pub fn add_source_folder(app: AppHandle, path: String) -> Result<(), String> {
    let p = path.trim().trim_end_matches(['\\', '/']).to_string();
    if cfg!(windows) && p.starts_with('/') {
        return Err("For a WSL folder, use its Windows path, like \\\\wsl.localhost\\Ubuntu\\home\\you\\.claude-other.".into());
    }
    let dir = PathBuf::from(&p);
    if !dir.is_dir() {
        return Err("That folder doesn't exist.".into());
    }
    if !dir.join("projects").is_dir() && !dir.join(".claude.json").is_file() {
        return Err("That doesn't look like a Claude Code folder: it has no projects folder and no .claude.json.".into());
    }
    update(&app, |c| {
        if !c.extra_folders.contains(&p) {
            c.extra_folders.push(p.clone());
        }
    })?;
    refresh_dirs(&app)
}

#[tauri::command(async)]
pub fn remove_source_folder(app: AppHandle, path: String) -> Result<(), String> {
    update(&app, |c| c.extra_folders.retain(|f| *f != path))?;
    refresh_dirs(&app)
}

#[tauri::command(async)]
pub fn finish_setup(app: AppHandle) -> Result<(), String> {
    if data_dir(&app).is_none() {
        return Err("Choose where Ezzio keeps its data first.".into());
    }
    update(&app, |c| c.setup_done = true)?;
    let _ = app.emit("setup-done", ());
    Ok(())
}

#[derive(Serialize)]
pub struct StorageInfo {
    data_dir: Option<String>,
    /// Bytes a move would copy.
    size: u64,
    drives: Vec<Drive>,
}

#[tauri::command(async)]
pub fn storage_info(app: AppHandle) -> Result<StorageInfo, String> {
    let dir = data_dir(&app);
    Ok(StorageInfo {
        size: dir.as_deref().map(data_size).unwrap_or(0),
        data_dir: dir.map(|d| d.to_string_lossy().into_owned()),
        drives: drives(),
    })
}

/// Settings › Storage: copies Ezzio's data to `path`, switches to it and
/// restarts Ezzio. The old folder is left as it was, for the user to delete.
/// Refused while Claude Code runs in a tab: the restart would end it.
#[tauri::command(async)]
pub fn move_data_dir(app: AppHandle, path: String) -> Result<(), String> {
    let old = data_dir(&app).ok_or("Ezzio has no data folder yet.")?;
    let state = app.state::<AppState>();
    if state.ptys.running() > 0 {
        return Err("Close the Claude Code tabs that are running first: moving restarts Ezzio, which would end them.".into());
    }
    if !on_fixed_drive(&path) {
        return Err("Pick a folder on one of this PC's own drives. Network and removable drives don't work.".into());
    }
    let claude_dirs: Vec<PathBuf> = state.dirs.lock().map_err(|e| e.to_string())?.iter().map(|d| d.path.clone()).collect();
    check_move(&old, std::path::Path::new(path.trim())).map_err(|e| e.to_string())?;
    let folder = check_data_folder(&path, &claude_dirs).map_err(|e| e.to_string())?;
    check_move(&old, &folder.path).map_err(|e| e.to_string())?;
    let need = data_size(&old);
    let target = folder.path.to_string_lossy().to_ascii_uppercase();
    if let Some(d) = drives().into_iter().find(|d| target.starts_with(&d.root.to_ascii_uppercase())) {
        // Keep some room spare: a full disk breaks more than Ezzio.
        if d.free < need + 512 * 1024 * 1024 {
            return Err(format!("{} doesn't have room: Ezzio's data needs {} MB plus some to spare.", d.root, need / (1024 * 1024)));
        }
    }
    {
        // Held while copying, so no done alert is written to the old copy only.
        let _store = state.store.lock().map_err(|e| e.to_string())?;
        let index = state.index.lock().map_err(|e| e.to_string())?;
        if let Err(e) = copy_data(&index, &old, &folder.path) {
            return Err(format!("Couldn't copy Ezzio's data, so nothing changed: {e}"));
        }
        update(&app, |c| c.data_dir = Some(folder.path.to_string_lossy().into_owned()))?;
    }
    app.restart();
}
