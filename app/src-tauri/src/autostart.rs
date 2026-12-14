//! Start with Windows: a value under HKCU\...\CurrentVersion\Run that starts
//! Ezzio with `--background`, so it opens into the tray, not a window.

/// The argument the Run entry passes; Ezzio starts with its window hidden.
pub const BACKGROUND_ARG: &str = "--background";

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
    };

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "Ezzio";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open(access: u32) -> Result<HKEY, String> {
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: the key name is NUL-terminated; `key` receives the handle.
        let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, access, &mut key) };
        if rc != ERROR_SUCCESS {
            return Err(format!("Can't open the Windows startup list (error {rc})."));
        }
        Ok(key)
    }

    /// The command line Ezzio is registered with, if any.
    pub fn current() -> Option<String> {
        let key = open(KEY_QUERY_VALUE).ok()?;
        let name = wide(VALUE);
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let mut kind = 0u32;
        // SAFETY: `buf` holds `len` bytes; the handle is closed below.
        let rc = unsafe {
            RegQueryValueExW(key, name.as_ptr(), std::ptr::null(), &mut kind, buf.as_mut_ptr().cast(), &mut len)
        };
        unsafe { RegCloseKey(key) };
        if rc != ERROR_SUCCESS || kind != REG_SZ {
            return None;
        }
        let chars = (len as usize / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..chars]).trim_end_matches('\0').to_string())
    }

    pub fn set(command: Option<&str>) -> Result<(), String> {
        let key = open(KEY_SET_VALUE)?;
        let name = wide(VALUE);
        // SAFETY: NUL-terminated strings; the handle is closed below.
        let rc = match command {
            Some(c) => {
                let data = wide(c);
                unsafe { RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) }
            }
            None => match unsafe { RegDeleteValueW(key, name.as_ptr()) } {
                2 => ERROR_SUCCESS, // ERROR_FILE_NOT_FOUND: already off
                rc => rc,
            },
        };
        unsafe { RegCloseKey(key) };
        if rc != ERROR_SUCCESS {
            return Err(format!("Can't change the Windows startup list (error {rc})."));
        }
        Ok(())
    }
}

/// The Run entry for this copy of Ezzio.
fn command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" {BACKGROUND_ARG}", exe.to_string_lossy()))
}

/// Whether Windows starts this copy of Ezzio at sign-in.
#[tauri::command]
pub fn get_autostart() -> bool {
    #[cfg(windows)]
    {
        imp::current().is_some_and(|c| command().is_ok_and(|mine| c.eq_ignore_ascii_case(&mine)))
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[tauri::command]
pub fn set_autostart(on: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let cmd = command()?;
        imp::set(on.then_some(cmd.as_str()))
    }
    #[cfg(not(windows))]
    {
        let _ = on;
        Err("Start with the computer is only on Windows for now.".into())
    }
}
