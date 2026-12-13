//! Shared app state: the unread store, found folders and a parse cache.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use ezzio_core::session::SessionSummary;
use ezzio_core::sources::ConfigDir;
use ezzio_core::unread::UnreadStore;

pub struct AppState {
    pub store: Mutex<UnreadStore>,
    pub dirs: Mutex<Vec<ConfigDir>>,
    /// Session file -> (modified time when parsed, summary).
    pub cache: Mutex<HashMap<PathBuf, (SystemTime, SessionSummary)>>,
}
