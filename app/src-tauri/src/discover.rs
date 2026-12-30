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
    wsl_within(args, WSL_TIMEOUT)
}

#[cfg(windows)]
fn wsl_within(args: &[&str], timeout: Duration) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("wsl.exe");
    cmd.args(args).creation_flags(CREATE_NO_WINDOW);
    output_with_timeout(cmd, timeout)
}

#[cfg(windows)]
fn wsl_distros() -> Vec<String> {
    distros().unwrap_or_default()
}

/// The WSL distros, the default one first; an error when WSL doesn't answer.
/// Without WSL or without a distro, wsl.exe fails and prints help: that text
/// is no list.
#[cfg(windows)]
pub(crate) fn distros() -> Result<Vec<String>, String> {
    match wsl(&["-l", "-q"]) {
        Some(o) if o.status.success() => Ok(parse_wsl_list(&o.stdout)),
        Some(_) => Ok(Vec::new()),
        // No wsl.exe at all is an answer too.
        None if !wsl_exe_exists() => Ok(Vec::new()),
        None => Err("WSL didn't answer.".into()),
    }
}

#[cfg(windows)]
fn wsl_exe_exists() -> bool {
    std::env::var("SystemRoot").is_ok_and(|r| PathBuf::from(r).join("System32").join("wsl.exe").is_file())
}

#[cfg(not(windows))]
pub(crate) fn distros() -> Result<Vec<String>, String> {
    Ok(Vec::new())
}

/// What is installed in a distro; None when it can't be told. Waits longer
/// than other questions: the distro may have to start first.
pub(crate) fn probe(distro: &str) -> Option<ezzio_core::machine::Found> {
    #[cfg(windows)]
    {
        let launch = ezzio_core::machine::in_wsl(distro, ezzio_core::machine::PROBE);
        let args: Vec<&str> = launch.args.iter().map(String::as_str).collect();
        let out = wsl_within(&args, Duration::from_secs(40))?;
        ezzio_core::machine::parse_probe(&String::from_utf8_lossy(&out.stdout))
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        None
    }
}

#[cfg(windows)]
fn wsl_home(distro: &str) -> Option<String> {
    let out = wsl(&["-d", distro, "--", "sh", "-c", "echo $HOME"])?;
    let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
    home.starts_with('/').then_some(home)
}

fn is_wsl(dir: &ConfigDir) -> bool {
    dir.path.to_string_lossy().starts_with(r"\\wsl")
}

/// Whether Ezzio can connect this folder: WSL and Linux/macOS through the
/// `sh` scripts, native Windows through the `ezzio-hook.exe` helper.
/// (A missing helper shows as an error on the folder, not as unsupported.)
pub fn hook_supported(_dir: &ConfigDir) -> bool {
    true
}

/// The helper next to Ezzio's own program, as a path with no spaces and
/// forward slashes, so one command line works in Git Bash and in PowerShell.
pub fn hook_exe() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(ezzio_core::hooks::WIN_HOOK_EXE);
    if !exe.is_file() {
        return Err(format!("{} is missing next to Ezzio. Reinstall Ezzio.", ezzio_core::hooks::WIN_HOOK_EXE));
    }
    let path = short_path(&exe).replace('\\', "/");
    if path.contains(' ') {
        return Err("Ezzio is installed in a folder with spaces in its name. Reinstall it into a folder without spaces.".into());
    }
    Ok(path)
}

#[cfg(windows)]
fn short_path(p: &std::path::Path) -> String {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 1024];
    // SAFETY: both buffers are valid for the lengths given; `wide` ends in 0.
    let n = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return p.to_string_lossy().into_owned();
    }
    std::ffi::OsString::from_wide(&buf[..n]).to_string_lossy().into_owned()
}

#[cfg(not(windows))]
fn short_path(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Linux path of the status line wrapper script in a config dir.
pub fn statusline_script(dir: &ConfigDir) -> String {
    let s = dir.path.to_string_lossy();
    let linux = ezzio_core::sources::wsl_linux_path(&s).unwrap_or_else(|| s.into_owned());
    format!("{linux}/ezzio/{}", ezzio_core::hooks::STATUSLINE_MARKER)
}

/// The Stop hook command written into settings.json for this folder (WSL /
/// Linux: the `sh` script).
pub fn hook_command(dir: &ConfigDir) -> String {
    let s = dir.path.to_string_lossy();
    let linux = ezzio_core::sources::wsl_linux_path(&s).unwrap_or_else(|| s.into_owned());
    format!("sh \"{linux}/ezzio/{}\"", ezzio_core::hooks::HOOK_MARKER)
}

/// Whether this folder is connected through the `sh` scripts (they must be
/// copied in) rather than the Windows helper.
pub fn uses_scripts(dir: &ConfigDir) -> bool {
    is_wsl(dir) || !cfg!(windows)
}

/// The Connect plan for this folder's settings.json.
pub fn plan_connect(dir: &ConfigDir) -> Result<ezzio_core::hooks::InstallPlan, String> {
    let settings = dir.path.join("settings.json");
    if uses_scripts(dir) {
        let script = statusline_script(dir);
        return ezzio_core::hooks::plan_connect(&settings, &hook_command(dir), &script).map_err(unreadable);
    }
    let exe = hook_exe()?;
    ezzio_core::hooks::plan_connect_with(&settings, &ezzio_core::hooks::win_stop_command(&exe), &|o| {
        ezzio_core::hooks::wrap_statusline_exe(&exe, o)
    })
    .map_err(unreadable)
}

fn unreadable(e: ezzio_core::error::CoreError) -> String {
    format!("Can't read settings.json: {e}")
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

/// `\\wsl.localhost\<distro>\...` for a Linux path in the same WSL as `dir`;
/// other paths as they are.
pub fn local_path(dir: &ConfigDir, path: &str) -> PathBuf {
    match ezzio_core::trash::wsl_distro(&dir.path) {
        Some(distro) if path.starts_with('/') => PathBuf::from(format!(r"\\wsl.localhost\{distro}{}", path.replace('/', "\\"))),
        _ => PathBuf::from(path),
    }
}

/// Where `paths` really are. Windows can't follow links inside WSL, so WSL is
/// asked; a path it can't resolve, or one outside WSL, stays as it is.
pub(crate) fn real_paths(dir: &ConfigDir, paths: &[PathBuf]) -> Vec<PathBuf> {
    #[cfg(windows)]
    if let Some(distro) = ezzio_core::trash::wsl_distro(&dir.path) {
        let linux: Vec<String> = paths.iter().filter_map(|p| ezzio_core::sources::wsl_linux_path(&p.to_string_lossy())).collect();
        if linux.len() == paths.len() && !paths.is_empty() {
            let mut args = vec!["-d", distro.as_str(), "-e", "readlink", "-m", "--"];
            args.extend(linux.iter().map(String::as_str));
            if let Some(o) = wsl(&args) {
                let text = String::from_utf8_lossy(&o.stdout).into_owned();
                let real: Vec<&str> = text.lines().collect();
                if real.len() == paths.len() {
                    return real.iter().map(|r| local_path(dir, r.trim_end_matches('\r'))).collect();
                }
            }
        }
    }
    let _ = dir;
    paths.to_vec()
}

/// The skills, settings and plugins of a config folder, with links resolved.
pub fn skill_places(dir: &ConfigDir) -> ezzio_core::skills::Places {
    let mut places = ezzio_core::skills::Places::in_dir(&dir.path);
    let real = real_paths(dir, &[places.skills.clone(), places.settings.clone(), places.plugins.clone()]);
    [places.skills, places.settings, places.plugins] = [real[0].clone(), real[1].clone(), real[2].clone()];
    let names = ezzio_core::skills::unreadable_folders(&places.skills);
    let links: Vec<PathBuf> = names.iter().map(|n| places.skills.join(n)).collect();
    places.links = names.into_iter().zip(real_paths(dir, &links)).collect();
    places
}
