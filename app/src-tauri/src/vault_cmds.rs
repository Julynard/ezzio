//! The protected section: the PIN, what is protected, and the background pass
//! that takes secrets out of Ezzio's copies (see ezzio-core vault.rs).
//! A value revealed here goes to the window only; it is never logged.

use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use ezzio_core::error::CoreError;
use ezzio_core::index::Index;
use ezzio_core::vault::{SecretRow, Unlocked, VaultState};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::setup_cmds::data_dir;
use crate::with_index;

/// The section closes this long after it was last used.
const IDLE: Duration = Duration::from_secs(5 * 60);
const TRIES: u32 = 5;
const WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_secs(10);

/// The opened key, and wrong PINs in a row.
#[derive(Default)]
pub struct Session {
    key: Mutex<Option<(Unlocked, Instant)>>,
    wrong: Mutex<(u32, Option<Instant>)>,
}

impl Session {
    fn close(&self) {
        if let Ok(mut k) = self.key.lock() {
            *k = None;
        }
    }

    fn is_open(&self) -> bool {
        self.key.lock().map(|k| k.as_ref().is_some_and(|(_, at)| at.elapsed() < IDLE)).unwrap_or(false)
    }
}

/// Runs `f` with the opened key, or says to enter the PIN.
pub fn with_key<T>(app: &AppHandle, f: impl FnOnce(&Index, &Unlocked) -> Result<T, CoreError>) -> Result<T, String> {
    let session = app.state::<Session>();
    let mut guard = session.key.lock().map_err(|e| e.to_string())?;
    match guard.as_mut() {
        Some((key, at)) if at.elapsed() < IDLE => {
            *at = Instant::now();
            with_index(app, |i| f(i, key))
        }
        _ => {
            *guard = None;
            Err(CoreError::Locked.to_string())
        }
    }
}

/// The key when the section is open, for reading a protected file.
pub fn maybe_key<T>(app: &AppHandle, f: impl FnOnce(&Index, Option<&Unlocked>) -> Result<T, CoreError>) -> Result<T, String> {
    let session = app.state::<Session>();
    let guard = session.key.lock().map_err(|e| e.to_string())?;
    let key = guard.as_ref().filter(|(_, at)| at.elapsed() < IDLE).map(|(k, _)| k);
    with_index(app, |i| f(i, key))
}

/// Goes through Ezzio's copies whenever the set of secrets changed.
pub fn start<R: Runtime>(app: AppHandle<R>, data: PathBuf) {
    thread::spawn(move || {
        let Ok(index) = Index::open(&data.join("ezzio.db")) else { return };
        loop {
            let mut changed = index.sweep_rows(&data).unwrap_or(false);
            while index.sweep_archives(5).unwrap_or(0) > 0 {
                changed = true;
            }
            // A pass that changed something can bring up a secret it hadn't
            // seen: go round until there is nothing new.
            if changed {
                let _ = app.emit("vault-changed", ());
                let _ = app.emit("index-changed", ());
                let _ = app.emit("files-changed", ());
                continue;
            }
            if let Ok(true) = index.purge() {
                let _ = app.emit("vault-changed", ());
            }
            thread::sleep(POLL);
        }
    });
}

#[derive(Serialize)]
pub struct Status {
    #[serde(flatten)]
    state: VaultState,
    open: bool,
    /// Seconds before another PIN can be tried.
    wait: u64,
}

#[tauri::command(async)]
pub fn vault_status(app: AppHandle) -> Result<Status, String> {
    let session = app.state::<Session>();
    let wait = session.wrong.lock().map_err(|e| e.to_string())?.1.map_or(0, |until| until.saturating_duration_since(Instant::now()).as_secs());
    Ok(Status { state: with_index(&app, |i| i.vault_state())?, open: session.is_open(), wait })
}

fn changed(app: &AppHandle) {
    let _ = app.emit("vault-changed", ());
}

#[tauri::command(async)]
pub fn set_pin(app: AppHandle, pin: String) -> Result<(), String> {
    with_index(&app, |i| i.set_pin(&pin))?;
    open(&app, &pin)?;
    changed(&app);
    Ok(())
}

fn open(app: &AppHandle, pin: &str) -> Result<(), String> {
    let session = app.state::<Session>();
    {
        let wrong = session.wrong.lock().map_err(|e| e.to_string())?;
        if let Some(until) = wrong.1.filter(|u| *u > Instant::now()) {
            return Err(format!("Too many wrong PINs. Try again in {} seconds.", until.duration_since(Instant::now()).as_secs() + 1));
        }
    }
    // Stretching the PIN takes a moment: no lock is held meanwhile.
    let result = with_index(app, |i| i.unlock(pin));
    let mut wrong = session.wrong.lock().map_err(|e| e.to_string())?;
    match result {
        Ok(key) => {
            *wrong = (0, None);
            *session.key.lock().map_err(|e| e.to_string())? = Some((key, Instant::now()));
            Ok(())
        }
        Err(e) => {
            if e == CoreError::WrongPin.to_string() {
                wrong.0 += 1;
                if wrong.0 >= TRIES {
                    *wrong = (0, Some(Instant::now() + WAIT));
                    return Err(format!("That PIN isn't right. Wait {} seconds before trying again.", WAIT.as_secs()));
                }
            }
            Err(e)
        }
    }
}

#[tauri::command(async)]
pub fn unlock_vault(app: AppHandle, pin: String) -> Result<(), String> {
    open(&app, &pin)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn lock_vault(app: AppHandle) {
    app.state::<Session>().close();
    changed(&app);
}

#[tauri::command(async)]
pub fn change_pin(app: AppHandle, old: String, new: String) -> Result<(), String> {
    with_index(&app, |i| i.change_pin(&old, &new))?;
    changed(&app);
    Ok(())
}

/// Forgotten PIN: protected items are deleted for good.
#[tauri::command(async)]
pub fn erase_protected(app: AppHandle) -> Result<(), String> {
    let dir = data_dir(&app).ok_or("Ezzio has no data folder yet.")?;
    app.state::<Session>().close();
    with_index(&app, |i| i.erase_protected(&dir))?;
    changed(&app);
    let _ = app.emit("files-changed", ());
    Ok(())
}

#[tauri::command(async)]
pub fn list_secrets(app: AppHandle) -> Result<Vec<SecretRow>, String> {
    with_key(&app, |i, _| i.secrets())
}

#[tauri::command(async)]
pub fn reveal_secret(app: AppHandle, id: String) -> Result<String, String> {
    with_key(&app, |i, k| i.reveal(&id, k))
}

#[tauri::command(async)]
pub fn not_a_secret(app: AppHandle, id: String) -> Result<(), String> {
    let dir = data_dir(&app).ok_or("Ezzio has no data folder yet.")?;
    with_key(&app, |i, k| i.not_a_secret(&dir, &id, k))?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn protect_text(app: AppHandle, text: String) -> Result<(), String> {
    with_index(&app, |i| i.protect_text(&text, ""))?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn protect_file(app: AppHandle, id: i64) -> Result<(), String> {
    let dir = data_dir(&app).ok_or("Ezzio has no data folder yet.")?;
    with_index(&app, |i| i.protect_file(&dir, id))?;
    changed(&app);
    let _ = app.emit("files-changed", ());
    Ok(())
}

#[tauri::command(async)]
pub fn unprotect_file(app: AppHandle, id: i64) -> Result<(), String> {
    let dir = data_dir(&app).ok_or("Ezzio has no data folder yet.")?;
    with_key(&app, |i, k| i.unprotect_file(&dir, id, k))?;
    changed(&app);
    let _ = app.emit("files-changed", ());
    Ok(())
}
