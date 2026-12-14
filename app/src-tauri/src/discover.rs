//! Finding Claude Code config folders on this machine (WSL distros on Windows).

use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
use ezzio_core::sources::{output_with_timeout, parse_wsl_list};
use ezzio_core::sources::{find_config_dirs, ConfigDir};

const ROOT_TIMEOUT: Duration = Duration::from_secs(3);
/// wsl.exe can hang when the WSL service is stuck; never wait longer than this.
#[cfg(windows)]
const WSL_TIMEOUT: Duration = Duration::from_secs(5);

/// Claude Code folders: the ones found on this PC, then `extra` (added by hand).
pub fn config_dirs(extra: &[PathBuf]) -> Vec<ConfigDir> {
    let mut roots = candidate_roots();
    for e in extra {
        if !roots.contains(e) {
            roots.push(e.clone());
        }
    }
    find_config_dirs(&roots, ROOT_TIMEOUT)
}

fn candidate_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    {
        for distro in wsl_distros() {
            if let Some(home) = wsl_home(&distro) {
                let home = home.trim().trim_start_matches('/').replace('/', "\\");
                // ~/.claude and every ~/.claude-* (accounts added in Ezzio or by hand).
                let unc_home = PathBuf::from(format!(r"\\wsl.localhost\{distro}\{home}"));
                roots.extend(ezzio_core::accounts::sibling_roots(&unc_home));
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            roots.extend(ezzio_core::accounts::sibling_roots(&PathBuf::from(profile)));
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(dir) = std::env::var("CLAUDE_CONFIG_DIR") {
            roots.push(PathBuf::from(dir));
        }
        if let Ok(home) = std::env::var("HOME") {
            roots.push(PathBuf::from(home).join(".claude"));
        }
    }
    roots.dedup();
    roots
}

#[cfg(windows)]
pub(crate) fn wsl(args: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("wsl.exe");
    cmd.args(args).creation_flags(CREATE_NO_WINDOW);
    output_with_timeout(cmd, WSL_TIMEOUT)
}

#[cfg(windows)]
fn wsl_distros() -> Vec<String> {
    wsl(&["-l", "-q"]).map(|o| parse_wsl_list(&o.stdout)).unwrap_or_default()
}

#[cfg(windows)]
fn wsl_home(distro: &str) -> Option<String> {
    let out = wsl(&["-d", distro, "--", "sh", "-c", "echo $HOME"])?;
    let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
    home.starts_with('/').then_some(home)
}

/// Whether Ezzio can install its hook in this folder in M1 (WSL or Linux/macOS).
pub fn hook_supported(dir: &ConfigDir) -> bool {
    let s = dir.path.to_string_lossy();
    s.starts_with(r"\\wsl") || !cfg!(windows)
}

/// The command written into settings.json for this folder.
/// Linux path of the status line wrapper script in a config dir.
pub fn statusline_script(dir: &ConfigDir) -> String {
    let s = dir.path.to_string_lossy();
    let linux = ezzio_core::sources::wsl_linux_path(&s).unwrap_or_else(|| s.into_owned());
    format!("{linux}/ezzio/{}", ezzio_core::hooks::STATUSLINE_MARKER)
}

pub fn hook_command(dir: &ConfigDir) -> String {
    let s = dir.path.to_string_lossy();
    let linux = ezzio_core::sources::wsl_linux_path(&s).unwrap_or_else(|| s.into_owned());
    format!("sh \"{linux}/ezzio/{}\"", ezzio_core::hooks::HOOK_MARKER)
}

/// Folders whose `projects/` is a link inside WSL. Windows can't follow WSL
/// links, so their sessions are read through the folder the link points to
/// (checked with `readlink -f` inside WSL).
pub fn linked_projects(dirs: &[ConfigDir]) -> std::collections::HashSet<PathBuf> {
    let mut out = std::collections::HashSet::new();
    #[cfg(windows)]
    for d in dirs {
        let s = d.path.to_string_lossy();
        let (Some(distro), Some(linux)) = (ezzio_core::trash::wsl_distro(&d.path), ezzio_core::sources::wsl_linux_path(&s)) else { continue };
        let own = format!("{linux}/projects");
        if let Some(o) = wsl(&["-d", &distro, "-e", "readlink", "-f", &own]) {
            let real = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if o.status.success() && !real.is_empty() && real != own {
                out.insert(d.path.clone());
            }
        }
    }
    #[cfg(not(windows))]
    let _ = dirs;
    out
}
