//! First-run setup (§7): where Ezzio keeps its data, extra Claude Code
//! folders, and whether setup is finished. Kept in a small JSON file in the
//! app's config folder, because the database itself lives in the data folder
//! the user picks.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

pub const CONFIG_FILE: &str = "config.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SetupConfig {
    /// The data folder (`ezzio.db`, `archive/`, pasted images). None until
    /// the Storage step picks one.
    #[serde(default)]
    pub data_dir: Option<String>,
    #[serde(default)]
    pub setup_done: bool,
    /// Claude Code folders added by hand in the Sources step.
    #[serde(default)]
    pub extra_folders: Vec<String>,
}

/// Reads the config. With no config file yet: an install from before setup
/// existed (a database in `default_data`) counts as set up there; anything
/// else is a first run. Either way the file is written at once, so quitting
/// half-way through setup is never mistaken for an old install.
pub fn load(config_dir: &Path, default_data: &Path) -> Result<SetupConfig, CoreError> {
    let path = config_dir.join(CONFIG_FILE);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| CoreError::Invalid(format!("Ezzio's settings file {} can't be read: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let c = if default_data.join("ezzio.db").is_file() {
                SetupConfig { data_dir: Some(default_data.to_string_lossy().into_owned()), setup_done: true, extra_folders: Vec::new() }
            } else {
                SetupConfig::default()
            };
            save(config_dir, &c)?;
            Ok(c)
        }
        Err(e) => Err(e.into()),
    }
}

/// Writes the config through a temporary file, so a crash never leaves half a file.
pub fn save(config_dir: &Path, c: &SetupConfig) -> Result<(), CoreError> {
    fs::create_dir_all(config_dir)?;
    let tmp = config_dir.join(format!("{CONFIG_FILE}.tmp"));
    fs::write(&tmp, serde_json::to_vec_pretty(c)?)?;
    fs::rename(&tmp, config_dir.join(CONFIG_FILE))?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DataFolder {
    pub path: PathBuf,
    /// Ezzio data is already there (a reinstall): it will be used.
    pub has_data: bool,
}

/// A local absolute path: `X:\…` (or `/…` off Windows). Network and WSL paths
/// (`\\…`) are refused: SQLite needs a local disk.
fn local_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    if p.starts_with("\\\\") || p.starts_with("//") {
        return false;
    }
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    drive || (cfg!(not(windows)) && p.starts_with('/'))
}

/// Path components, lower-cased, for a prefix test that ignores case and the
/// kind of slash (Windows paths).
fn parts(p: &Path) -> Vec<String> {
    let text = p.to_string_lossy().replace('\\', "/");
    Path::new(&text)
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

fn inside(child: &Path, parent: &Path) -> bool {
    let (c, p) = (parts(child), parts(parent));
    !p.is_empty() && c.len() >= p.len() && c[..p.len()] == p[..]
}

/// Checks a data folder the user typed: local, absolute, not inside a Claude
/// Code folder, creatable and writable. Creates it.
pub fn check_data_folder(typed: &str, claude_dirs: &[PathBuf]) -> Result<DataFolder, CoreError> {
    let text = typed.trim();
    if text.is_empty() {
        return Err(CoreError::Invalid("Choose a folder for Ezzio's data.".into()));
    }
    if !local_absolute(text) {
        return Err(CoreError::Invalid("Use a full folder path on this PC's own drive, like D:\\Ezzio. Network and WSL folders don't work.".into()));
    }
    let path = PathBuf::from(text);
    if claude_dirs.iter().any(|d| inside(&path, d)) {
        return Err(CoreError::Invalid("That's inside a Claude Code folder. Pick a folder of its own.".into()));
    }
    fs::create_dir_all(&path).map_err(|e| CoreError::Invalid(format!("Can't create that folder: {e}")))?;
    let probe = path.join(".ezzio-write-test");
    fs::write(&probe, b"ok").map_err(|e| CoreError::Invalid(format!("Can't write in that folder: {e}")))?;
    let _ = fs::remove_file(&probe);
    let has_data = path.join("ezzio.db").is_file();
    Ok(DataFolder { path, has_data })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drive {
    /// `C:\`
    pub root: String,
    /// Free bytes.
    pub free: u64,
}

/// The suggested data folder: `<drive>\Ezzio` on the drive with the most free
/// space, or the normal app data folder when that drive is the system one.
pub fn default_data_folder(drives: &[Drive], app_data: &Path) -> PathBuf {
    let Some(best) = drives.iter().max_by_key(|d| d.free) else { return app_data.to_path_buf() };
    let app_drive = app_data.to_string_lossy().chars().next().map(|c| c.to_ascii_uppercase());
    if best.root.chars().next().map(|c| c.to_ascii_uppercase()) == app_drive {
        return app_data.to_path_buf();
    }
    PathBuf::from(format!("{}Ezzio", best.root))
}
