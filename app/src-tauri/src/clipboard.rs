// Recent clipboard text for the session sidebar, right-click paste, and
// copies that stay out of clipboard history (Protected values).
//
// The list lives in memory only: it is never written to the database or a
// log, and it is gone when Ezzio quits. Copies that password managers (and
// Ezzio's own Protected section) mark as private are never listed.

use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

const KEEP: usize = 20;
// What the sidebar draws: one line with "…", so a short start is enough.
const PREVIEW_CHARS: usize = 300;
// A bigger copy isn't kept: the list would hold megabytes for one line.
const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct ClipItem {
    pub id: u64,
    pub preview: String,
    pub chars: usize,
    pub at: i64,
}

#[derive(Default)]
pub struct Clips(Mutex<History>);

#[derive(Default)]
pub struct History {
    next: u64,
    items: Vec<(ClipItem, String)>,
}

impl History {
    /// Adds a copy at the top. A copy already in the list moves up instead
    /// of showing twice. Returns false when nothing changed.
    pub fn push(&mut self, text: &str, at: i64) -> bool {
        if text.trim().is_empty() || text.len() > MAX_BYTES {
            return false;
        }
        if self.items.first().is_some_and(|(_, t)| t == text) {
            return false;
        }
        self.items.retain(|(_, t)| t != text);
        self.next += 1;
        let preview: String = text.chars().take(PREVIEW_CHARS).collect();
        let item = ClipItem { id: self.next, preview, chars: text.chars().count(), at };
        self.items.insert(0, (item, text.to_string()));
        self.items.truncate(KEEP);
        true
    }

    pub fn list(&self) -> Vec<ClipItem> {
        self.items.iter().map(|(i, _)| i.clone()).collect()
    }

    pub fn text(&self, id: u64) -> Option<String> {
        self.items.iter().find(|(i, _)| i.id == id).map(|(_, t)| t.clone())
    }
}

/// What a right-click paste should send: an image wins, as with Ctrl+V.
#[derive(Serialize)]
pub struct ClipNow {
    pub image: bool,
    pub text: Option<String>,
}

#[tauri::command]
pub fn clipboard_recent(app: AppHandle) -> Vec<ClipItem> {
    app.state::<Clips>().0.lock().map(|h| h.list()).unwrap_or_default()
}

#[tauri::command]
pub fn clipboard_now() -> ClipNow {
    let image = sys::has_image();
    ClipNow { image, text: if image { None } else { sys::read().ok().flatten().map(|r| r.text) } }
}

/// The whole text of a listed item, for the full view.
#[tauri::command]
pub fn clipboard_text(app: AppHandle, id: u64) -> Result<String, String> {
    app.state::<Clips>().0.lock().ok().and_then(|h| h.text(id)).ok_or_else(|| "That copy is no longer in the list.".into())
}

/// Copies a listed item again (the whole text, not the preview).
#[tauri::command]
pub fn clipboard_copy(app: AppHandle, id: u64) -> Result<(), String> {
    let text = app.state::<Clips>().0.lock().ok().and_then(|h| h.text(id)).ok_or("That copy is no longer in the list.")?;
    sys::write(&text, false)
}

/// Copies a Protected value with the marks that keep it out of this list,
/// Windows' clipboard history (Win+V) and clipboard sync.
#[tauri::command(async)]
pub fn copy_secret(app: AppHandle, id: String) -> Result<(), String> {
    let value = crate::vault_cmds::reveal_secret(app, id)?;
    sys::write(&value, true)
}

/// Watches the clipboard and keeps the list. Cheap: it reads only when
/// Windows says the clipboard changed.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut seen = 0u32;
        loop {
            let now = sys::sequence();
            if now != 0 && now != seen {
                match sys::read() {
                    // Another program holds the clipboard: try again next tick.
                    Err(()) => {}
                    Ok(found) => {
                        seen = now;
                        let changed = match found {
                            Some(r) if !r.private => app
                                .state::<Clips>()
                                .0
                                .lock()
                                .map(|mut h| h.push(&r.text, chrono::Utc::now().timestamp_millis()))
                                .unwrap_or(false),
                            _ => false,
                        };
                        if changed {
                            let _ = app.emit("clipboard-changed", ());
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

pub struct Read {
    pub text: String,
    pub private: bool,
}

#[cfg(windows)]
mod sys {
    use super::Read;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

    const CF_BITMAP: u32 = 2;
    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;

    fn format(name: &str) -> u32 {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
    }

    pub fn sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    pub fn has_image() -> bool {
        unsafe { IsClipboardFormatAvailable(CF_DIB) != 0 || IsClipboardFormatAvailable(CF_BITMAP) != 0 || IsClipboardFormatAvailable(format("PNG")) != 0 }
    }

    // Another program may hold the clipboard for a moment.
    fn open() -> bool {
        for _ in 0..5 {
            if unsafe { OpenClipboard(null_mut()) } != 0 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// Err when the clipboard couldn't be opened; Ok(None) when it holds no text.
    pub fn read() -> Result<Option<Read>, ()> {
        if !open() {
            return Err(());
        }
        let result = unsafe { read_open() };
        unsafe { CloseClipboard() };
        Ok(result)
    }

    unsafe fn read_open() -> Option<Read> {
        // The marks password managers set so clipboard tools leave a copy alone.
        let mut private = IsClipboardFormatAvailable(format("ExcludeClipboardContentFromMonitorProcessing")) != 0;
        if !private {
            let history = format("CanIncludeInClipboardHistory");
            if IsClipboardFormatAvailable(history) != 0 {
                private = dword(GetClipboardData(history)) == Some(0);
            }
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        if h.is_null() {
            return None;
        }
        let p = GlobalLock(h) as *const u16;
        if p.is_null() {
            return None;
        }
        let max = GlobalSize(h) / 2;
        let len = (0..max).take_while(|&i| *p.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        GlobalUnlock(h);
        Some(Read { text, private })
    }

    unsafe fn dword(h: *mut core::ffi::c_void) -> Option<u32> {
        if h.is_null() || GlobalSize(h) < 4 {
            return None;
        }
        let p = GlobalLock(h) as *const u32;
        if p.is_null() {
            return None;
        }
        let v = p.read_unaligned();
        GlobalUnlock(h);
        Some(v)
    }

    unsafe fn global(bytes: &[u8]) -> Option<*mut core::ffi::c_void> {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if h.is_null() {
            return None;
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            GlobalFree(h);
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        GlobalUnlock(h);
        Some(h)
    }

    /// `private` adds the marks that keep the copy out of clipboard tools,
    /// Win+V history and cloud clipboard sync.
    pub fn write(text: &str, private: bool) -> Result<(), String> {
        let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
        if !open() {
            return Err("Another program is using the clipboard. Try again.".into());
        }
        let ok = unsafe {
            EmptyClipboard();
            let mut ok = put(CF_UNICODETEXT, &wide);
            if ok && private {
                let zero = 0u32.to_le_bytes();
                ok = put(format("ExcludeClipboardContentFromMonitorProcessing"), &zero)
                    && put(format("CanIncludeInClipboardHistory"), &zero)
                    && put(format("CanUploadToCloudClipboard"), &zero);
                if !ok {
                    // Never leave a secret on the clipboard without its marks.
                    EmptyClipboard();
                }
            }
            CloseClipboard();
            ok
        };
        if ok { Ok(()) } else { Err("Couldn't copy to the clipboard.".into()) }
    }

    unsafe fn put(format: u32, bytes: &[u8]) -> bool {
        let Some(h) = global(bytes) else { return false };
        if SetClipboardData(format, h).is_null() {
            // The clipboard didn't take it, so it is still ours to free.
            GlobalFree(h);
            return false;
        }
        true
    }
}

// Ezzio runs on Windows; this keeps the crate building (and testable) elsewhere.
#[cfg(not(windows))]
mod sys {
    use super::Read;
    pub fn sequence() -> u32 {
        0
    }
    pub fn has_image() -> bool {
        false
    }
    pub fn read() -> Result<Option<Read>, ()> {
        Ok(None)
    }
    pub fn write(_text: &str, _private: bool) -> Result<(), String> {
        Err("Copying from here works on Windows only.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::History;

    #[test]
    fn newest_first_and_a_repeat_moves_up() {
        let mut h = History::default();
        assert!(h.push("one", 1));
        assert!(h.push("two", 2));
        assert!(h.push("one", 3));
        let l = h.list();
        assert_eq!(l.iter().map(|i| i.preview.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert!(!h.push("one", 4), "copying the top item again changes nothing");
    }

    #[test]
    fn skips_blank_and_keeps_twenty() {
        let mut h = History::default();
        assert!(!h.push("  \n", 1));
        for n in 0..25 {
            h.push(&format!("copy {n}"), n);
        }
        let l = h.list();
        assert_eq!(l.len(), 20);
        assert_eq!(l[0].preview, "copy 24");
        assert_eq!(h.text(l[19].id).as_deref(), Some("copy 5"));
    }

    #[test]
    fn long_text_keeps_all_of_it_but_previews_the_start() {
        let mut h = History::default();
        let long = "é".repeat(1000);
        h.push(&long, 1);
        let item = &h.list()[0];
        assert_eq!(item.preview.chars().count(), 300);
        assert_eq!(item.chars, 1000);
        assert_eq!(h.text(item.id), Some(long));
    }

    #[test]
    fn too_big_is_not_kept() {
        let mut h = History::default();
        assert!(!h.push(&"x".repeat((1 << 20) + 1), 1));
        assert!(h.list().is_empty());
    }
}
