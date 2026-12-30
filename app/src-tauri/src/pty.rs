//! One pseudo-terminal (ConPTY) per terminal tab, running Claude Code.
//! Output is batched and handed to a `Sink` (the window, or a test).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

use chrono::{DateTime, Utc};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;

use ezzio_core::index::IndexedSession;
use ezzio_core::launch::Launch;

use crate::batch::{Batcher, FLUSH_EVERY};

/// How much of a tab's output is kept for a window opened later.
pub const BACKLOG: usize = 512 * 1024;

/// Where tab output and exits go.
pub trait Sink: Send + Sync + 'static {
    fn output(&self, id: u32, data: String);
    fn exit(&self, id: u32, code: Option<u32>);
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TabInfo {
    pub id: u32,
    pub session_id: Option<String>,
    pub title: String,
    pub cwd: Option<String>,
    pub config_dir: String,
    pub alive: bool,
    pub exit_code: Option<u32>,
    pub started_at: DateTime<Utc>,
    /// Started with --dangerously-skip-permissions.
    pub skip_permissions: bool,
    /// Shown in its own window instead of the main window's tab strip.
    pub popped: bool,
    /// Installs something or signs in (machine_cmds.rs): never a session.
    pub tool: bool,
}

/// A tab. The pseudo-terminal parts are None once its process has ended; the
/// tab stays so the window can show the exit code.
struct Tab {
    info: TabInfo,
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Option<Box<dyn Write + Send>>,
    killer: Option<Box<dyn ChildKiller + Send + Sync>>,
}

#[derive(Default)]
pub struct PtyManager {
    tabs: Arc<Mutex<HashMap<u32, Tab>>>,
    /// The latest output of each tab, so a window opened later can show it.
    backlogs: Arc<Mutex<HashMap<u32, String>>>,
    next: AtomicU32,
    starting: Mutex<std::collections::HashSet<String>>,
}

/// For a tab started without a session id: the session Claude Code created
/// for it, i.e. the earliest one in the same config dir and folder that
/// started after the tab (with a few seconds of slack) and isn't taken.
pub fn match_new_session(tab: &TabInfo, sessions: &[IndexedSession], taken: &[String]) -> Option<String> {
    let slack = chrono::Duration::seconds(5);
    sessions
        .iter()
        .filter(|s| s.config_dir == tab.config_dir && s.cwd == tab.cwd && !taken.contains(&s.id))
        .filter(|s| s.started_at.is_some_and(|t| t >= tab.started_at - slack))
        .min_by_key(|s| s.started_at)
        .map(|s| s.id.clone())
}

impl PtyManager {
    /// Before resuming a session: the live tab that already has it, if any.
    /// Otherwise marks it as starting; a second claim before `release` fails,
    /// so two quick clicks can't start two `claude --resume` on one transcript.
    pub fn claim(&self, session_id: &str) -> Result<Option<TabInfo>, String> {
        let mut starting = self.starting.lock().map_err(|e| e.to_string())?;
        if let Some(open) = self.list().into_iter().find(|t| t.alive && t.session_id.as_deref() == Some(session_id)) {
            return Ok(Some(open));
        }
        if !starting.insert(session_id.to_string()) {
            return Err("This session is already opening.".into());
        }
        Ok(None)
    }

    pub fn release(&self, session_id: &str) {
        if let Ok(mut starting) = self.starting.lock() {
            starting.remove(session_id);
        }
    }

    /// Sessions whose Ezzio tab has exited (and that no live tab has).
    pub fn exited_sessions(&self) -> std::collections::HashSet<String> {
        let alive = self.alive_sessions();
        self.list().into_iter().filter(|t| !t.alive).filter_map(|t| t.session_id).filter(|s| !alive.contains(s)).collect()
    }

    /// Sessions open in a tab whose Claude Code is still running.
    pub fn alive_sessions(&self) -> std::collections::HashSet<String> {
        self.list().into_iter().filter(|t| t.alive).filter_map(|t| t.session_id).collect()
    }

    /// Starts a tab. Output and the exit code go to `sink` from background threads.
    pub fn open(
        &self,
        launch: &Launch,
        env: &[(String, String)],
        mut info: TabInfo,
        cols: u16,
        rows: u16,
        sink: Arc<dyn Sink>,
    ) -> Result<TabInfo, String> {
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new(&launch.program);
        cmd.args(&launch.args);
        if let Some(dir) = &launch.cwd {
            cmd.cwd(dir);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let killer = child.clone_killer();

        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        info.id = id;
        info.alive = true;
        info.exit_code = None;
        self.tabs
            .lock()
            .map_err(|e| e.to_string())?
            .insert(id, Tab { info: info.clone(), master: Some(pair.master), writer: Some(writer), killer: Some(killer) });

        // Reader thread: raw bytes into a channel. Pump thread: batches them,
        // flushing at least every FLUSH_EVERY even when output stops.
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let out_sink = sink.clone();
        let backlogs = self.backlogs.clone();
        let keep = move |text: &str| {
            if let Ok(mut all) = backlogs.lock() {
                let b = all.entry(id).or_default();
                b.push_str(text);
                if b.len() > BACKLOG {
                    // Cut at a line start so the replay begins cleanly.
                    let mut at = b.len() - BACKLOG;
                    while !b.is_char_boundary(at) {
                        at += 1;
                    }
                    let cut = b[at..].find('\n').map_or(at, |n| at + n + 1);
                    b.drain(..cut);
                }
            }
        };
        let pump = thread::spawn(move || {
            let mut batch = Batcher::new(Instant::now());
            loop {
                match rx.recv_timeout(FLUSH_EVERY) {
                    Ok(bytes) => {
                        if let Some(text) = batch.push(&bytes, Instant::now()) {
                            keep(&text);
                            out_sink.output(id, text);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(text) = batch.flush(Instant::now()) {
                            keep(&text);
                            out_sink.output(id, text);
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if let Some(text) = batch.flush(Instant::now()) {
                            keep(&text);
                            out_sink.output(id, text);
                        }
                        break;
                    }
                }
            }
        });
        // Waiter thread: the exit code, after the last output has been sent.
        let tabs = self.tabs.clone();
        thread::spawn(move || {
            let code = child.wait().ok().map(|s| s.exit_code());
            // ConPTY keeps the output pipe open until the pseudo-terminal is
            // closed, so close it now that the process is gone.
            if let Ok(mut t) = tabs.lock() {
                if let Some(tab) = t.get_mut(&id) {
                    tab.info.alive = false;
                    tab.info.exit_code = code;
                    tab.writer = None;
                    tab.killer = None;
                    tab.master = None;
                }
            }
            let _ = pump.join();
            sink.exit(id, code);
        });
        Ok(info)
    }

    /// The tab's latest output (up to [`BACKLOG`] bytes).
    pub fn backlog(&self, id: u32) -> String {
        self.backlogs.lock().ok().and_then(|b| b.get(&id).cloned()).unwrap_or_default()
    }

    pub fn set_popped(&self, id: u32, popped: bool) {
        if let Ok(mut tabs) = self.tabs.lock() {
            if let Some(t) = tabs.get_mut(&id) {
                t.info.popped = popped;
            }
        }
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), String> {
        let mut tabs = self.tabs.lock().map_err(|e| e.to_string())?;
        let writer = tabs.get_mut(&id).and_then(|t| t.writer.as_mut()).ok_or("Claude Code has exited in this tab.")?;
        writer.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let tabs = self.tabs.lock().map_err(|e| e.to_string())?;
        let Some(master) = tabs.get(&id).and_then(|t| t.master.as_ref()) else { return Ok(()) };
        master
            .resize(PtySize { rows: rows.max(2), cols: cols.max(10), pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())
    }

    /// Stops the tab's process (if still running) and forgets the tab.
    pub fn close(&self, id: u32) {
        let tab = self.tabs.lock().ok().and_then(|mut t| t.remove(&id));
        if let Ok(mut b) = self.backlogs.lock() {
            b.remove(&id);
        }
        if let Some(mut killer) = tab.and_then(|t| t.killer) {
            let _ = killer.kill();
        }
    }

    pub fn list(&self) -> Vec<TabInfo> {
        let mut out: Vec<TabInfo> = self
            .tabs
            .lock()
            .map(|t| t.values().map(|tab| tab.info.clone()).collect())
            .unwrap_or_default();
        out.sort_by_key(|t| t.id);
        out
    }

    pub fn running(&self) -> u32 {
        self.list().iter().filter(|t| t.alive).count() as u32
    }

    pub fn close_all(&self) {
        for t in self.list() {
            self.close(t.id);
        }
    }

    /// Gives tabs started without a session id the session Claude Code made
    /// for them. Returns whether any tab changed.
    pub fn adopt(&self, sessions: &[IndexedSession]) -> bool {
        let Ok(mut tabs) = self.tabs.lock() else { return false };
        let mut taken: Vec<String> = tabs.values().filter_map(|t| t.info.session_id.clone()).collect();
        let mut changed = false;
        let mut ids: Vec<u32> = tabs.keys().copied().collect();
        ids.sort();
        for id in ids {
            let Some(tab) = tabs.get_mut(&id).filter(|t| !t.info.tool) else { continue };
            if let Some(sid) = &tab.info.session_id {
                // A tab opened before its session had a name (Ezzio named it
                // after the folder) takes the name once the session has one.
                if let Some(t) = indexed_title(sessions, sid) {
                    if t != tab.info.title {
                        tab.info.title = t.to_string();
                        changed = true;
                    }
                }
                continue;
            }
            if let Some(found) = match_new_session(&tab.info, sessions, &taken) {
                if let Some(t) = indexed_title(sessions, &found) {
                    tab.info.title = t.to_string();
                }
                taken.push(found.clone());
                tab.info.session_id = Some(found);
                changed = true;
            }
        }
        changed
    }
}

/// A session's own name (Claude Code's title for it, else its first prompt),
/// once it has one.
fn indexed_title<'a>(sessions: &'a [IndexedSession], id: &str) -> Option<&'a str> {
    sessions
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.title.as_str())
        .filter(|t| !t.trim().is_empty() && *t != ezzio_core::session::UNTITLED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ezzio_core::index::FileStamp;
    use std::time::Duration;

    #[derive(Default)]
    struct Collect {
        out: Mutex<String>,
        exits: Mutex<Vec<(u32, Option<u32>)>>,
    }
    impl Sink for Collect {
        fn output(&self, _id: u32, data: String) {
            self.out.lock().unwrap().push_str(&data);
        }
        fn exit(&self, id: u32, code: Option<u32>) {
            self.exits.lock().unwrap().push((id, code));
        }
    }

    fn info(cwd: &str, dir: &str) -> TabInfo {
        TabInfo {
            id: 0,
            session_id: None,
            title: "t".into(),
            cwd: Some(cwd.into()),
            config_dir: dir.into(),
            alive: true,
            exit_code: None,
            started_at: Utc::now(),
            skip_permissions: false,
            popped: false,
            tool: false,
        }
    }

    #[cfg(windows)]
    #[test]
    fn exited_tab_reports_code() {
        let m = PtyManager::default();
        let sink = Arc::new(Collect::default());
        let launch = Launch { program: "cmd".into(), args: vec!["/c".into(), "echo hi& exit 3".into()], cwd: None };
        let tab = m.open(&launch, &[], info("C:\\", "C:\\cfg"), 80, 24, sink.clone()).unwrap();
        let start = Instant::now();
        let mut answered = false;
        while sink.exits.lock().unwrap().is_empty() && start.elapsed() < Duration::from_secs(10) {
            // ConPTY asks for the cursor position first and waits; xterm.js answers in the app.
            if !answered && sink.out.lock().unwrap().contains("\x1b[6n") {
                m.write(tab.id, "\x1b[1;1R").unwrap();
                answered = true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(sink.exits.lock().unwrap().as_slice(), &[(tab.id, Some(3))]);
        let listed = m.list().into_iter().find(|t| t.id == tab.id).unwrap();
        assert!(!listed.alive);
        assert_eq!(listed.exit_code, Some(3));
        assert_eq!(m.running(), 0);
        assert!(sink.out.lock().unwrap().contains("hi"));
    }

    fn session(id: &str, cwd: &str, dir: &str, started: DateTime<Utc>) -> IndexedSession {
        IndexedSession {
            id: id.into(),
            config_dir: dir.into(),
            path: String::new(),
            archive_path: None,
            from_archive: false,
            project: String::new(),
            cwd: Some(cwd.into()),
            title: String::new(),
            title_is_ai: false,
            org_ids: vec![],
            started_at: Some(started),
            last_activity: Some(started),
            prompts: 1,
            waiting_on_claude: false,
            background: vec![],
            current_skill: None,
            skills_used: vec![],
            skill_uses: Default::default(),
            stamp: FileStamp { mtime_ms: 0, size: 0 },
        }
    }

    #[test]
    fn second_open_of_same_session_is_refused_while_the_first_starts() {
        let m = PtyManager::default();
        assert_eq!(m.claim("s1"), Ok(None));
        assert!(m.claim("s1").is_err(), "a double click must not start a second claude --resume");
        m.release("s1");
        assert_eq!(m.claim("s1"), Ok(None));
    }

    #[test]
    fn tab_title_comes_from_the_named_session_only() {
        let t = Utc::now();
        let mut named = session("a", "/home/dev/shop", "cfg", t);
        named.title = "Fix the login page".into();
        let mut untitled = session("b", "/home/dev/shop", "cfg", t);
        untitled.title = ezzio_core::session::UNTITLED.into();
        let blank = session("c", "/home/dev/shop", "cfg", t);
        let sessions = vec![named, untitled, blank];
        assert_eq!(indexed_title(&sessions, "a"), Some("Fix the login page"));
        assert_eq!(indexed_title(&sessions, "b"), None);
        assert_eq!(indexed_title(&sessions, "c"), None);
        assert_eq!(indexed_title(&sessions, "missing"), None);
    }

    #[test]
    fn new_tab_adopts_the_session_it_started() {
        let tab = info("/home/dev/shop", "cfg");
        let t = tab.started_at;
        let sessions = vec![
            session("old", "/home/dev/shop", "cfg", t - chrono::Duration::minutes(10)),
            session("other-folder", "/home/dev/blog", "cfg", t + chrono::Duration::seconds(5)),
            session("mine", "/home/dev/shop", "cfg", t + chrono::Duration::seconds(8)),
            session("later", "/home/dev/shop", "cfg", t + chrono::Duration::seconds(30)),
        ];
        assert_eq!(match_new_session(&tab, &sessions, &[]).as_deref(), Some("mine"));
        assert_eq!(match_new_session(&tab, &sessions, &["mine".into()]).as_deref(), Some("later"));
    }
}
