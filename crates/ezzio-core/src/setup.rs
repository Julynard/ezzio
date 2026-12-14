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

/// The folders inside the data folder that hold Ezzio's own files, besides
/// the database: archived session copies and pasted images.
pub const DATA_SUBFOLDERS: [&str; 2] = ["archive", "attachments"];

/// Bytes a move would copy: the database files and [`DATA_SUBFOLDERS`].
pub fn data_size(dir: &Path) -> u64 {
    let db: u64 = ["ezzio.db", "ezzio.db-wal"]
        .iter()
        .filter_map(|f| fs::metadata(dir.join(f)).ok())
        .map(|m| m.len())
        .sum();
    db + DATA_SUBFOLDERS.iter().map(|s| tree_size(&dir.join(s))).sum::<u64>()
}

fn tree_size(p: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(p) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => tree_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Whether `new` can take Ezzio's data from `old`: a different folder, not
/// inside the old one, and with no Ezzio database of its own.
pub fn check_move(old: &Path, new: &Path) -> Result<(), CoreError> {
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    if same(old, new) {
        return Err(CoreError::Invalid("Ezzio already keeps its data there.".into()));
    }
    if new.ancestors().skip(1).any(|a| same(a, old)) {
        return Err(CoreError::Invalid("Pick a folder outside the current data folder.".into()));
    }
    if new.join("ezzio.db").exists() {
        return Err(CoreError::Invalid("That folder already has Ezzio data in it. Pick an empty folder.".into()));
    }
    Ok(())
}

/// Copies Ezzio's data from `old` to `new`: a consistent copy of the
/// database (taken while `index` is held, so the scanner can't write
/// meanwhile), then [`DATA_SUBFOLDERS`]. Archived session paths in the copy
/// point at the new folder. Nothing in `old` is changed or removed.
pub fn copy_data(index: &crate::index::Index, old: &Path, new: &Path) -> Result<(), CoreError> {
    check_move(old, new)?;
    fs::create_dir_all(new)?;
    let db = new.join("ezzio.db");
    index.vacuum_into(&db)?;
    for sub in DATA_SUBFOLDERS {
        let from = old.join(sub);
        if from.is_dir() {
            copy_tree(&from, &new.join(sub))?;
        }
    }
    let copy = crate::index::Index::open(&db)?;
    copy.rebase_archive(&old.join("archive").to_string_lossy(), &new.join("archive").to_string_lossy())?;
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), CoreError> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        } else if t.is_file() {
            fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}
