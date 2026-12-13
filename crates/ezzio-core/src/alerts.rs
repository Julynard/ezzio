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

/// Marks sessions that finished normally as unread and returns their alerts
/// (numbered as in the unread list). Ignores sub-agent stops, stops while
/// background work still runs, interrupts and anything unclear.
pub fn process_events(store: &UnreadStore, events: &[StopEvent]) -> Result<Vec<NumberedUnread>, CoreError> {
    let mut alerted: Vec<String> = Vec::new();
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
        store.mark_unread(&UnreadEntry {
            session_id: ev.session_id.clone(),
            title: summary.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| "Session".into()),
            project,
            account_org: summary.as_ref().and_then(|s| s.org_ids.last().cloned()),
            stopped_at: ev.ts,
        })?;
        alerted.retain(|id| id != &ev.session_id);
        alerted.push(ev.session_id.clone());
    }
    let list = store.list()?;
    Ok(list.into_iter().filter(|n| alerted.contains(&n.entry.session_id)).collect())
}
