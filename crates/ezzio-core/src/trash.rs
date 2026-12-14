//! Deleting a session file to a place it can be restored from. A file on the
//! WSL share sent to the Windows Recycle Bin is deleted for good (checked
//! 2026-12-14), so WSL files go to that distro's own trash instead.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};

use crate::error::CoreError;
use crate::session::SessionStatus;
use crate::sources::wsl_linux_path;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrashedTo {
    LinuxTrash { distro: String },
    RecycleBin,
    AlreadyGone,
}

/// A running session can't be deleted.
pub fn deletable(status: SessionStatus) -> bool {
    status != SessionStatus::Running
}

/// For a file on the WSL share under a home folder: (the home folder as a
/// Windows path, the file's Linux path). None for anything else.
pub fn wsl_trash_home(unc: &Path) -> Option<(PathBuf, String)> {
    let text = unc.to_string_lossy();
    let linux = wsl_linux_path(&text)?;
    let home = if let Some(rest) = linux.strip_prefix("/home/") {
        let user = rest.split('/').next().filter(|u| !u.is_empty())?;
        format!("/home/{user}")
    } else if linux.starts_with("/root/") {
        "/root".to_string()
    } else {
        return None;
    };
    // The share prefix is whatever comes before the Linux part.
    let prefix = &text[..text.len() - linux.len()];
    Some((PathBuf::from(format!("{prefix}{}", home.replace('/', "\\"))), linux))
}

/// The distro name in a `\\wsl.localhost\<distro>\…` or `\\wsl$\<distro>\…` path.
pub fn wsl_distro(unc: &Path) -> Option<String> {
    let text = unc.to_string_lossy();
    let rest = text.strip_prefix(r"\\wsl.localhost\").or_else(|| text.strip_prefix(r"\\wsl$\"))?;
    rest.split('\\').next().filter(|d| !d.is_empty()).map(str::to_string)
}

/// Moves `file` into `<home>/.local/share/Trash` the freedesktop way: an
/// `info/<name>.trashinfo` naming where it came from, then the file itself in
/// `files/`. Returns where the file now is.
pub fn freedesktop_trash(file: &Path, home: &Path, linux_path: &str, now: DateTime<Utc>) -> Result<PathBuf, CoreError> {
    let trash = home.join(".local").join("share").join("Trash");
    let (files, info) = (trash.join("files"), trash.join("info"));
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&info)?;
    let base = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| CoreError::Invalid("Not a file.".into()))?;
    let encoded: Vec<String> = linux_path.split('/').map(|seg| urlencoding::encode(seg).into_owned()).collect();
    let body = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encoded.join("/"),
        now.with_timezone(&Local).format("%Y-%m-%dT%H:%M:%S")
    );
    for n in 1.. {
        let name = if n == 1 { base.clone() } else { format!("{base}.{n}") };
        let info_path = info.join(format!("{name}.trashinfo"));
        let target = files.join(&name);
        if target.exists() {
            continue;
        }
        // create_new reserves the name; another program trashing at the same time gets the next one.
        let mut f = match OpenOptions::new().write(true).create_new(true).open(&info_path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        f.write_all(body.as_bytes())?;
        drop(f);
        if let Err(e) = fs::rename(file, &target) {
            let _ = fs::remove_file(&info_path);
            return Err(e.into());
        }
        return Ok(target);
    }
    unreachable!("an unused trash name always exists")
}

/// Sends a session file to the trash that can restore it.
pub fn move_to_trash(path: &Path, now: DateTime<Utc>) -> Result<TrashedTo, CoreError> {
    if !path.exists() {
        return Ok(TrashedTo::AlreadyGone);
    }
    if let Some((home, linux)) = wsl_trash_home(path) {
        freedesktop_trash(path, &home, &linux, now)?;
        return Ok(TrashedTo::LinuxTrash { distro: wsl_distro(path).unwrap_or_default() });
    }
    if wsl_distro(path).is_some() {
        return Err(CoreError::Invalid(
            "This file isn't in a home folder, so it can't go to a trash. Use “Hide from Ezzio only”.".into(),
        ));
    }
    recycle(path)
}

#[cfg(windows)]
fn recycle(path: &Path) -> Result<TrashedTo, CoreError> {
    trash::delete(path).map_err(|e| CoreError::Invalid(format!("Couldn't move it to the Recycle Bin: {e}")))?;
    Ok(TrashedTo::RecycleBin)
}

#[cfg(not(windows))]
fn recycle(_path: &Path) -> Result<TrashedTo, CoreError> {
    Err(CoreError::Invalid("Deleting local files is only supported on Windows for now.".into()))
}
