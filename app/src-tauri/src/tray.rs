//! Tray icon: idle bell, or bell with the unread count; menu and clicks.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::path::BaseDirectory;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

use ezzio_core::alerts::{badge_name, overlay_name, Theme};

pub const TRAY_ID: &str = "ezzio";

pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Ezzio", true, None::<&str>)?;
    let read_all = MenuItem::with_id(app, "read_all", "Mark all read", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &read_all, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon(app, 0)?)
        .tooltip("Ezzio")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "read_all" => crate::mark_all_read_inner(app),
            "quit" => crate::request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event {
                toggle_popover(tray.app_handle(), rect);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_count<R: Runtime>(app: &AppHandle<R>, count: u32) {
    if let (Some(tray), Ok(img)) = (app.tray_by_id(TRAY_ID), icon(app, count)) {
        let _ = tray.set_icon(Some(img));
        let tip = if count == 0 { "Ezzio".to_string() } else { format!("Ezzio · {count} done") };
        let _ = tray.set_tooltip(Some(tip));
    }
    set_overlay(app, count);
}

/// Teams-style count on the taskbar button. Windows shows it only while the
/// window has a taskbar button, which is why closing minimizes instead of hiding.
fn set_overlay<R: Runtime>(app: &AppHandle<R>, count: u32) {
    let Some(w) = app.get_webview_window("main") else { return };
    let img = overlay_name(count, taskbar_theme()).and_then(|name| {
        let path = app.path().resolve(format!("badges/{name}"), BaseDirectory::Resource).ok()?;
        Image::from_path(path).ok()
    });
    let _ = w.set_overlay_icon(img);
}

fn icon<R: Runtime>(app: &AppHandle<R>, count: u32) -> tauri::Result<Image<'static>> {
    let name = badge_name(count, taskbar_theme());
    let path = app.path().resolve(format!("badges/{name}"), BaseDirectory::Resource)?;
    Image::from_path(path)
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub const POPOVER: &str = "tray";

/// When the popover last hid itself (ms since the epoch). Clicking the tray
/// icon first takes focus from the popover (which hides it), then delivers the
/// click; a click right after that hide must not open it again.
static LAST_HIDE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
const POPOVER_W: f64 = 360.0;
const POPOVER_H: f64 = 480.0;

/// The tray popover: a small frameless window above the tray icon, hidden
/// when it loses focus.
pub fn create_popover<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let w = tauri::WebviewWindowBuilder::new(app, POPOVER, tauri::WebviewUrl::App("index.html?window=tray".into()))
        .title("Ezzio")
        .inner_size(POPOVER_W, POPOVER_H)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .build()?;
    let handle = w.clone();
    w.on_window_event(move |e| {
        if let tauri::WindowEvent::Focused(false) = e {
            LAST_HIDE_MS.store(now_ms(), std::sync::atomic::Ordering::SeqCst);
            let _ = handle.hide();
        }
    });
    Ok(())
}

fn toggle_popover<R: Runtime>(app: &AppHandle<R>, rect: tauri::Rect) {
    let Some(w) = app.get_webview_window(POPOVER) else { return };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    if now_ms().saturating_sub(LAST_HIDE_MS.load(std::sync::atomic::Ordering::SeqCst)) < 300 {
        return; // this click is what just closed it
    }
    // Above the icon (taskbar at the bottom), centred on it, kept on screen.
    let scale = w.scale_factor().unwrap_or(1.0);
    let pos = rect.position.to_physical::<f64>(scale);
    let size = rect.size.to_physical::<f64>(scale);
    let (pw, ph) = (POPOVER_W * scale, POPOVER_H * scale);
    let mut x = pos.x + size.width / 2.0 - pw / 2.0;
    let mut y = pos.y - ph - 8.0 * scale;
    if let Ok(Some(m)) = w.current_monitor().or_else(|_| w.primary_monitor()) {
        let (mx, my) = (m.position().x as f64, m.position().y as f64);
        let (mw, mh) = (m.size().width as f64, m.size().height as f64);
        x = x.clamp(mx + 8.0, mx + mw - pw - 8.0);
        if y < my {
            y = pos.y + size.height + 8.0 * scale; // taskbar at the top
        }
        y = y.min(my + mh - ph - 8.0);
    }
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    let _ = w.show();
    let _ = w.set_focus();
}

/// Windows taskbar colour: dark unless the system uses the light theme.
fn taskbar_theme() -> Theme {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let light = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
            .unwrap_or(0);
        if light == 1 {
            return Theme::Light;
        }
    }
    Theme::Dark
}
