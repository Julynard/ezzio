//! Ctrl+click on a link in a terminal opens it in the browser used last: the
//! browser window highest in the window stack, else the default browser.

/// Only web links: terminal output is untrusted, and a `file:` or custom
/// scheme link could start a program.
pub fn web_url(url: &str) -> Option<&str> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let host = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    let clean = !url.chars().any(|c| c.is_whitespace() || c.is_control());
    (host.is_some_and(|h| !h.is_empty()) && clean).then_some(url)
}

/// Browsers that open a URL given on the command line as a new tab in their
/// running window. Ezzio's own window is `msedgewebview2.exe`, not a browser.
const BROWSERS: &[&str] = &["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "zen.exe", "librewolf.exe"];

pub fn is_browser(exe_path: &str) -> bool {
    let name = exe_path.rsplit(['\\', '/']).next().unwrap_or(exe_path).to_ascii_lowercase();
    BROWSERS.contains(&name.as_str())
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let url = web_url(&url).ok_or("Only http and https links open from a terminal.")?;
    sys::open(url)
}

#[cfg(windows)]
mod sys {
    use super::is_browser;
    use std::process::Command;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SW_SHOWNORMAL};

    pub fn open(url: &str) -> Result<(), String> {
        if let Some(exe) = last_browser() {
            if Command::new(&exe).arg(url).spawn().is_ok() {
                return Ok(());
            }
        }
        default_browser(url)
    }

    /// The exe of the first visible browser window, top of the stack first
    /// (EnumWindows walks top-level windows in that order).
    fn last_browser() -> Option<String> {
        let mut found: Option<String> = None;
        unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> i32 {
            let found = &mut *(data as *mut Option<String>);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            match exe_of(pid) {
                Some(exe) if is_browser(&exe) => {
                    *found = Some(exe);
                    0
                }
                _ => 1,
            }
        }
        unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
        found
    }

    unsafe fn exe_of(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }

    // ShellExecute, not `cmd /c start`: an `&` in the URL would split the command.
    fn default_browser(url: &str) -> Result<(), String> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, file) = (wide("open"), wide(url));
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), null(), null(), SW_SHOWNORMAL) };
        // Values above 32 mean success.
        if r as isize > 32 { Ok(()) } else { Err("Windows couldn't open the link.".into()) }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn open(url: &str) -> Result<(), String> {
        std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_open() {
        assert_eq!(web_url("https://github.com/x/y/pull/45"), Some("https://github.com/x/y/pull/45"));
        assert_eq!(web_url(" HTTP://example.com/a?b=1&c=2 "), Some("HTTP://example.com/a?b=1&c=2"));
        assert_eq!(web_url("file:///C:/Windows/System32/calc.exe"), None);
        assert_eq!(web_url("javascript:alert(1)"), None);
        assert_eq!(web_url("ms-settings:"), None);
        assert_eq!(web_url("https://a.com/x y"), None);
        assert_eq!(web_url("https://a.com/\u{1b}[0m"), None);
        assert_eq!(web_url("https://"), None);
        assert_eq!(web_url("ht"), None);
    }

    #[test]
    fn browsers_by_exe_name() {
        assert!(is_browser(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        assert!(is_browser(r"C:\Program Files (x86)\Microsoft\Edge\Application\MSEDGE.EXE"));
        assert!(is_browser("/usr/bin/firefox.exe"));
        assert!(!is_browser(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\msedgewebview2.exe"));
        assert!(!is_browser(r"C:\Users\dev\AppData\Local\Ezzio\ezzio-app.exe"));
    }
}
