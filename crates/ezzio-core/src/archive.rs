//! Gzipped copies of transcripts in Ezzio's data folder, so sessions survive
//! Claude Code's 30-day cleanup. The source file is only ever read.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use flate2::write::GzEncoder;
use flate2::Compression;

use crate::error::CoreError;
use crate::sources::ConfigDir;
use crate::vault::{Guard, Hits};

/// A stable, filesystem-safe name for a config dir (used as a key for its
/// `history.jsonl` rows).
pub fn config_key(dir: &ConfigDir) -> String {
    let raw = dir.path.to_string_lossy();
    let mut out = String::new();
    for c in raw.chars() {
        let keep = c.is_ascii_alphanumeric() || c == '.' || c == '_';
        if keep {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Copies `src` to `<root>/<project_dir>/<id>.jsonl.gz`. Session ids are
/// unique, so the same session reached through two config dirs (a shared
/// `projects/` folder) is stored once. The copy carries the source's modified
/// time, so an unchanged source is skipped.
pub fn archive_copy(src: &Path, archive_root: &Path, project_dir: &str, id: &str) -> Result<PathBuf, CoreError> {
    let (dest, src_mtime) = (archive_path(archive_root, project_dir, id), fs::metadata(src)?.modified()?);
    if fs::metadata(&dest).and_then(|m| m.modified()).ok() == Some(src_mtime) {
        return Ok(dest);
    }
    write_copy(src, &dest, None)?;
    Ok(dest)
}

pub fn archive_path(archive_root: &Path, project_dir: &str, id: &str) -> PathBuf {
    archive_root.join(project_dir).join(format!("{id}.jsonl.gz"))
}

/// Writes the copy; with a guard, its secrets are masked.
pub(crate) fn write_copy(src: &Path, dest: &Path, mask: Option<(&Guard, &mut Hits)>) -> Result<(), CoreError> {
    let src_mtime = fs::metadata(src)?.modified()?;
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    // Write to a temp name, then rename, so a crash never leaves a half copy.
    let tmp = dest.with_extension("gz.tmp");
    {
        let mut enc = GzEncoder::new(BufWriter::new(File::create(&tmp)?), Compression::default());
        match mask {
            Some((guard, hits)) => {
                guard.copy_lines(&mut BufReader::new(File::open(src)?), &mut enc, hits)?;
            }
            None => {
                io::copy(&mut File::open(src)?, &mut enc)?;
            }
        }
        enc.finish()?.flush()?;
    }
    File::options().write(true).open(&tmp)?.set_modified(src_mtime)?;
    fs::rename(&tmp, dest)?;
    Ok(())
}
