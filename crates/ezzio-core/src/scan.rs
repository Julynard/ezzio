//! One pass over a config dir: index new or changed session files and keep
//! their archive copies current. Unchanged files are only stat-ed.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};

use crate::archive::{archive_copy, archive_path, write_copy};
use crate::error::CoreError;
use crate::history::read_history;
use crate::index::{FileStamp, Index, IndexedSession};
use crate::session::parse_session;
use crate::transcript::{read_transcript, search_texts, TextKind};
use crate::sources::{try_list_session_files, ConfigDir};
use crate::vault::Hits;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ScanReport {
    pub parsed: u32,
    pub missing: u32,
    /// `history.jsonl` changed and was read again.
    pub history_read: bool,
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
    let files: Vec<PathBuf> = try_list_session_files(dir)?;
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
        let Ok(mut summary) = parse_session(&path) else { continue };
        let guard = index.guard()?;
        let mut hits = Hits::default();
        let mut texts = vec![("title".to_string(), summary.title.clone())];
        if let Ok(turns) = read_transcript(&path) {
            for (kind, text) in search_texts(&turns) {
                let k = if kind == TextKind::Prompt { "prompt" } else { "reply" };
                // Secrets are taken out before anything is kept.
                let masked = guard.as_ref().and_then(|g| g.mask(&text, k, &mut hits));
                texts.push((k.to_string(), masked.unwrap_or(text)));
            }
        }
        if let Some(g) = &guard {
            // After the prompts: a title is often one cut short.
            if let Some(t) = g.mask_cut(&summary.title, "title", usize::MAX, &mut hits) {
                texts[0].1 = t.clone();
                summary.title = t;
            }
            for b in &mut summary.background {
                if let Some(d) = g.mask(&b.description, "session", &mut hits) {
                    b.description = d;
                }
            }
        }
        let archive = match &guard {
            None => archive_copy(&path, archive_root, &summary.project_dir, &summary.id).ok(),
            Some(g) => {
                let dest = archive_path(archive_root, &summary.project_dir, &summary.id);
                let dest_text = dest.to_string_lossy().into_owned();
                let same = index.archive_is_masked(&dest_text)? && stamp(&dest).map(|s| s.mtime_ms) == Some(st.mtime_ms);
                if same || write_copy(&path, &dest, Some((g, &mut hits))).is_ok() {
                    if !same {
                        index.archive_swept(&dest_text, g.epoch)?;
                    }
                    Some(dest)
                } else {
                    None
                }
            }
        };
        if let Some(g) = &guard {
            index.save_hits(g, &hits, &summary.id, None)?;
        }
        let archive_ok = archive.is_some();
        index.replace_search(&summary.id, &texts)?;
        let summary_id = summary.id.clone();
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
                background: summary.background,
                current_skill: summary.current_skill,
                skills_used: summary.skills_used,
                skill_uses: summary.skill_uses,
                // No archive copy: store a stamp that never matches, so the
                // next pass (after the re-index wait) tries the copy again.
                stamp: if archive_ok { st } else { FileStamp { mtime_ms: -1, size: st.size } },
            },
            now,
        )?;
        // A file back in place (restored from the trash) is a session again.
        index.undelete(&summary_id)?;
        report.parsed += 1;
        on_parsed();
    }
    report.missing = index.mark_missing(&live, &dir_text)?;
    report.history_read = scan_history(index, dir, &dir_text)?;
    Ok(report)
}

/// Only the prompt history of a folder whose sessions are read through
/// another folder (a shared, linked `projects/`).
pub fn scan_history_only(index: &Index, dir: &ConfigDir) -> Result<bool, CoreError> {
    scan_history(index, dir, &dir.path.to_string_lossy())
}

fn scan_history(index: &Index, dir: &ConfigDir, dir_text: &str) -> Result<bool, CoreError> {
    let path = dir.path.join("history.jsonl");
    let path_text = path.to_string_lossy().into_owned();
    let Some(st) = stamp(&path) else { return Ok(false) };
    if index.file_stamp(&path_text)?.as_ref() == Some(&st) {
        return Ok(false);
    }
    index.replace_history(dir_text, &read_history(&path)?)?;
    index.set_file_stamp(&path_text, &st)?;
    Ok(true)
}

/// Reads status line files (saved by Ezzio's wrapper) that changed since the
/// last pass into usage samples. A file whose session isn't indexed yet is
/// tried again next pass. Returns how many were recorded.
pub fn scan_statuslines(index: &Index, dir: &ConfigDir) -> Result<u32, CoreError> {
    let folder = dir.path.join("ezzio").join("statusline");
    let Ok(entries) = fs::read_dir(&folder) else { return Ok(0) };
    let folder_org = crate::accounts::login_identity(dir).map(|i| i.org);
    let mut recorded = 0;
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let path_text = path.to_string_lossy().into_owned();
        let Some(st) = stamp(&path) else { continue };
        if index.file_stamp(&path_text)?.as_ref() == Some(&st) {
            continue;
        }
        let at = chrono::DateTime::from_timestamp_millis(st.mtime_ms).unwrap_or_else(chrono::Utc::now);
        let Some(snap) = crate::usage::read_snapshot(&path, at) else { continue };
        // Wait until the session is indexed, as before.
        let Some(session) = index.get(&snap.session_id)? else { continue };
        // The plan numbers in a status line belong to the folder's current
        // login, not to the org the session started under (a folder can sign
        // in to another account mid-session). The session's org is only the
        // fallback for a folder that isn't signed in.
        let Some(org) = folder_org.clone().or_else(|| session.org_ids.first().cloned()) else { continue };
        index.record_sample(&org, &snap)?;
        index.set_file_stamp(&path_text, &st)?;
        recorded += 1;
    }
    Ok(recorded)
}
