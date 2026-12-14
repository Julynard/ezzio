//! Turning stop events into done alerts, and choosing the tray icon.

use std::path::Path;

use crate::error::CoreError;
use crate::events::{classify_stop, StopEvent, StopKind};
use crate::session::parse_session;
use crate::unread::{NumberedUnread, UnreadEntry, UnreadStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

/// File name of the 32 px tray icon for an unread count and taskbar theme.
pub fn badge_name(count: u32, theme: Theme) -> String {
    let t = match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    };
    match count {
        0 => format!("tray-idle-{t}-taskbar-32.png"),
        1..=9 => format!("tray-unread-{t}-{count}-32.png"),
        _ => format!("tray-unread-{t}-9plus-32.png"),
    }
}

/// File name of the 32 px taskbar overlay badge for an unread count and
/// taskbar theme (its ring matches the taskbar), or None when there is
/// nothing unread and the overlay should be cleared.
pub fn overlay_name(count: u32, theme: Theme) -> Option<String> {
    let t = match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    };
    match count {
        0 => None,
        1..=9 => Some(format!("overlay-{t}-{count}-32.png")),
        _ => Some(format!("overlay-{t}-9plus-32.png")),
    }
}

/// Decides which stops are done alerts, reading their transcripts. Needs no
/// store, so callers can do this slow file work without holding a lock.
/// Ignores sub-agent stops, stops while background work still runs,
/// interrupts and anything unclear.
pub fn decide_alerts(events: &[StopEvent]) -> Vec<UnreadEntry> {
    let mut entries = Vec::new();
    for ev in events {
        if ev.event_name != "Stop" || ev.background_running > 0 {
            continue;
        }
        let Some(transcript) = ev.transcript_path.as_deref().map(Path::new) else { continue };
        if classify_stop(transcript) != StopKind::Done {
            continue;
        }
        let summary = parse_session(transcript).ok();
        let project = ev
            .cwd
            .as_deref()
            .and_then(|c| c.rsplit(['/', '\\']).find(|s| !s.is_empty()))
            .map(str::to_string)
            .or_else(|| summary.as_ref().map(|s| s.project_dir.clone()))
            .unwrap_or_default();
        entries.push(UnreadEntry {
            session_id: ev.session_id.clone(),
            title: summary.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| "Session".into()),
            project,
            account_org: summary.as_ref().and_then(|s| s.org_ids.last().cloned()),
            stopped_at: ev.ts,
        });
    }
    entries
}

/// Marks the entries unread and returns them as numbered in the unread list.
pub fn record_alerts(store: &UnreadStore, entries: &[UnreadEntry]) -> Result<Vec<NumberedUnread>, CoreError> {
    let mut alerted: Vec<&str> = Vec::new();
    for e in entries {
        store.mark_unread(e)?;
        alerted.retain(|id| *id != e.session_id);
        alerted.push(&e.session_id);
    }
    let list = store.list()?;
    Ok(list.into_iter().filter(|n| alerted.contains(&n.entry.session_id.as_str())).collect())
}

/// [`decide_alerts`] then [`record_alerts`].
pub fn process_events(store: &UnreadStore, events: &[StopEvent]) -> Result<Vec<NumberedUnread>, CoreError> {
    record_alerts(store, &decide_alerts(events))
}
