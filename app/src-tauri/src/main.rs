// No console window next to Ezzio on Windows, except under `tauri dev`
// (tauri-build sets `dev` there), where it shows the app's log.
#![cfg_attr(not(dev), windows_subsystem = "windows")]

fn main() {
    ezzio_app_lib::run()
}
