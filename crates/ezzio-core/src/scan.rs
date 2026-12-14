//! One pass over a config dir: index new or changed session files and keep
//! their archive copies current. Unchanged files are only stat-ed.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};

use crate::archive::archive_copy;
use crate::error::CoreError;
use crate::index::{FileStamp, Index, IndexedSession};
use crate::session::parse_session;
use crate::sources::{list_session_files, ConfigDir};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ScanReport {
    pub parsed: u32,
    pub missing: u32,
}

pub fn stamp(path: &Path) -> Option<FileStamp> {
    let m = fs::metadata(path).ok()?;
    let mtime_ms = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64;
    Some(FileStamp { mtime_ms, size: m.len() })
}

pub fn scan_dir(index: &Index, archive_root: &Path, dir: &ConfigDir, now: DateTime<Utc>) -> Result<ScanReport, CoreError> {
    scan_dir_with(index, archive_root, dir, now, &mut || {})
}

/// Like `scan_dir`, calling `on_parsed` after each file is indexed so the
/// caller can show a long first scan filling in.
pub fn scan_dir_with(
    index: &Index,
    archive_root: &Path,
    dir: &ConfigDir,
    now: DateTime<Utc>,
    on_parsed: &mut dyn FnMut(),
) -> Result<ScanReport, CoreError> {
    let dir_text = dir.path.to_string_lossy().into_owned();
    let files: Vec<PathBuf> = list_session_files(dir);
    let mut live = HashSet::new();
    let mut report = ScanReport::default();
    for path in files {
        let path_text = path.to_string_lossy().into_owned();
        live.insert(path_text.clone());
        let Some(st) = stamp(&path) else { continue };
        if !index.needs_update(&path_text, &st, now)? {
            continue;
        }
        // A file that can't be read or has no messages yet is tried again next pass.
        let Ok(summary) = parse_session(&path) else { continue };
        let archive = archive_copy(&path, archive_root, &summary.project_dir, &summary.id).ok();
        index.upsert_session(
            &IndexedSession {
                id: summary.id,
                config_dir: dir_text.clone(),
                path: path_text,
                archive_path: archive.map(|p| p.to_string_lossy().into_owned()),
                from_archive: false,
                project: summary.project_dir,
                cwd: summary.cwd,
                title: summary.title,
                title_is_ai: summary.title_is_ai,
                org_ids: summary.org_ids,
                started_at: summary.started_at,
                last_activity: summary.last_activity,
                prompts: summary.prompts,
                waiting_on_claude: summary.waiting_on_claude,
                stamp: st,
            },
            now,
        )?;
        report.parsed += 1;
        on_parsed();
    }
    report.missing = index.mark_missing(&live, &dir_text)?;
    Ok(report)
}
