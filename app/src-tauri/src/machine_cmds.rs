//! Set up this computer (see ezzio_core::machine): what is installed in WSL,
//! and tabs that install what is missing. The window names what to run; the
//! commands themselves are made here.

use std::sync::{Arc, Mutex};

use chrono::Utc;
use ezzio_core::launch::Launch;
use ezzio_core::machine::{self, Found, Tool, DISTRO, TOOLS};
use ezzio_core::trash::wsl_distro;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::pty::TabInfo;
use crate::state::AppState;
use crate::{discover, setup_cmds, WindowSink};

/// The plugin commands of the last import (made and checked by
/// ezzio_core::transfer), and the distro they are for.
#[derive(Default)]
pub struct PluginQueue(pub Mutex<Option<(String, Vec<String>)>>);

#[derive(Serialize)]
pub struct Machine {
    /// Setting up needs WSL, so it is for Windows only.
    windows: bool,
    /// The WSL distro Claude Code is, or would be, in.
    distro: Option<String>,
    /// None: it could not be checked, so nothing is offered as missing.
    found: Option<Found>,
    /// WSL itself could not be asked (it may be busy starting).
    unsure: bool,
    /// A Claude Code folder is signed in to, or has sessions.
    signed_in: bool,
    /// Every tool with the command that installs it.
    commands: Vec<(Tool, String)>,
    wsl_command: String,
}

/// The distro of the first Claude Code folder, else WSL's default one.
fn distro(app: &AppHandle) -> Result<Option<String>, String> {
    let known = app.state::<AppState>().dirs.lock().map_err(|e| e.to_string())?.iter().find_map(|d| wsl_distro(&d.path));
    if known.is_some() {
        return Ok(known);
    }
    discover::distros().map(|all| all.into_iter().next())
}

/// `look`: look for Claude Code folders again, because someone may have just
/// signed in or made their Linux user.
#[tauri::command(async)]
pub fn check_machine(app: AppHandle, look: bool) -> Machine {
    if look {
        let _ = setup_cmds::refresh_dirs(&app);
    }
    let distro = distro(&app);
    let signed_in = app.state::<AppState>().dirs.lock().is_ok_and(|d| !d.is_empty());
    Machine {
        windows: cfg!(windows),
        found: distro.as_ref().ok().and_then(|d| d.as_deref()).and_then(discover::probe),
        unsure: distro.is_err(),
        distro: distro.ok().flatten(),
        signed_in,
        commands: TOOLS.iter().map(|t| (*t, t.command())).collect(),
        wsl_command: format!("wsl --install -d {DISTRO}"),
    }
}

/// Windows asks for permission, then installs WSL in a window of its own: a
/// tab can't run as administrator.
#[tauri::command(async)]
pub fn install_wsl() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // cmd /k keeps the window open, so its last message can be read.
        let ask = format!("Start-Process cmd.exe -Verb RunAs -ArgumentList '/k','wsl.exe --install -d {DISTRO}' -ErrorAction Stop");
        let ok = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ask])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if ok { Ok(()) } else { Err("Windows didn't start the installation. If you chose No, nothing was changed.".into()) }
    }
    #[cfg(not(windows))]
    Err("WSL is only for Windows.".into())
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Job {
    Install { tools: Vec<Tool> },
    SignIn,
    Plugins,
}

/// Opens a tab that runs one of the jobs above.
#[tauri::command(async)]
pub fn open_setup_tab(app: AppHandle, job: Job, cols: u16, rows: u16) -> Result<TabInfo, String> {
    let (place, title, script) = match job {
        Job::Plugins => {
            let queue = app.state::<PluginQueue>().0.lock().map_err(|e| e.to_string())?.clone();
            let (place, commands) = queue.ok_or("There are no plugins waiting. Import a setup first.")?;
            (place, "Install plugins", machine::plugin_script(&commands))
        }
        job => {
            let place = distro(&app)?.ok_or("Install WSL first.")?;
            match job {
                Job::Install { tools } if tools.is_empty() => return Err("Pick something to install.".into()),
                Job::Install { tools } => (place, "Install", machine::install_script(&tools)),
                _ => (place, "Sign in", machine::SIGN_IN.to_string()),
            }
        }
    };
    let launch: Launch = machine::in_wsl(&place, &script);
    let info = TabInfo {
        id: 0,
        session_id: None,
        title: title.into(),
        cwd: None,
        config_dir: String::new(),
        alive: true,
        exit_code: None,
        started_at: Utc::now(),
        skip_permissions: false,
        popped: false,
        tool: true,
    };
    let tab = app.state::<AppState>().ptys.open(&launch, &[], info, cols, rows, Arc::new(WindowSink(app.clone())))?;
    let _ = app.emit("tabs-changed", ());
    Ok(tab)
}
