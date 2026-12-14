//! Shared app state: the unread store, the session index (read side) and the
//! found folders.

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use ezzio_core::index::Index;
use ezzio_core::sources::ConfigDir;
use ezzio_core::unread::UnreadStore;

use crate::pty::PtyManager;

pub struct AppState {
    pub store: Mutex<UnreadStore>,
    /// Read connection for the window; the scanner writes through its own.
    pub index: Mutex<Index>,
    pub dirs: Mutex<Vec<ConfigDir>>,
    /// The last scan pass finished without errors.
    pub live: AtomicBool,
    /// Terminal tabs.
    pub ptys: PtyManager,
    /// Config folders whose projects/ is a WSL link (see discover::linked_projects).
    pub linked: Mutex<std::collections::HashSet<std::path::PathBuf>>,
}
