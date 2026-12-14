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
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle_main(tray.app_handle());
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

fn toggle_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let shown = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
        if shown {
            let _ = w.minimize();
        } else {
            show_main(app);
        }
    }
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
