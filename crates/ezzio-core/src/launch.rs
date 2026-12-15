//! How a terminal tab starts Claude Code. For WSL: `wsl.exe -d <distro> --cd
//! <folder> -e bash -lic 'exec [env CLAUDE_CONFIG_DIR=…] claude …'`. The login
//! shell puts `claude` on the PATH and gives it the user's usual environment
//! (see docs/notes.md, "Spike: pseudo-terminal into WSL").

use crate::error::CoreError;
use crate::sources::wsl_linux_path;
use crate::trash::wsl_distro;

#[derive(Debug, Clone, PartialEq)]
pub struct LaunchSpec {
    /// The config dir as Ezzio stores it (a Windows path, `\\wsl…` for WSL).
    pub config_dir: String,
    /// The session's folder as Claude Code records it (Linux path for WSL).
    pub cwd: Option<String>,
    pub resume: Option<String>,
    /// For a new session: the id Claude Code should give it (`--session-id`),
    /// so the tab knows its session from the start.
    pub new_session_id: Option<String>,
    pub extra_flags: Vec<String>,
    /// A first prompt for a new session, sent last on the command line.
    pub prompt: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    /// Working folder for the process itself (native Windows only).
    pub cwd: Option<String>,
}

/// POSIX single-quoting: the shell reads the text back exactly.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `/home/<user>/.claude` or `/root/.claude`: the dir Claude Code uses with no
/// `CLAUDE_CONFIG_DIR`.
pub fn is_default_linux_config_dir(p: &str) -> bool {
    p == "/root/.claude" || (p.starts_with("/home/") && p.ends_with("/.claude") && p.matches('/').count() == 3)
}

/// Claude Code refuses `--dangerously-skip-permissions` as root, so tabs for a
/// root config dir (`/root/...` in WSL) never get it.
pub fn skip_permissions_allowed(config_dir: &str) -> bool {
    !wsl_linux_path(config_dir).is_some_and(|p| p == "/root" || p.starts_with("/root/"))
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn launch_command(spec: &LaunchSpec) -> Result<Launch, CoreError> {
    if spec.prompt.as_deref().is_some_and(|p| p.trim_start().starts_with('-')) {
        return Err(CoreError::Invalid("A first prompt can't start with -.".into()));
    }
    for id in spec.resume.iter().chain(spec.new_session_id.iter()) {
        if !valid_session_id(id) {
            return Err(CoreError::Invalid(format!("Not a session id: {id}")));
        }
    }
    let mut claude_args: Vec<String> = Vec::new();
    if let Some(id) = &spec.resume {
        claude_args.push("--resume".into());
        claude_args.push(id.clone());
    } else if let Some(id) = &spec.new_session_id {
        claude_args.push("--session-id".into());
        claude_args.push(id.clone());
    }

    let Some(distro) = wsl_distro(std::path::Path::new(&spec.config_dir)) else {
        // Native Windows: run claude directly in the session's folder.
        claude_args.extend(spec.extra_flags.iter().cloned());
        claude_args.extend(spec.prompt.iter().cloned());
        return Ok(Launch { program: "claude".into(), args: claude_args, cwd: spec.cwd.clone() });
    };
    let linux_dir = wsl_linux_path(&spec.config_dir).unwrap_or_default();
    let mut script = String::from("exec ");
    if !is_default_linux_config_dir(&linux_dir) {
        script.push_str(&format!("env CLAUDE_CONFIG_DIR={} ", shell_quote(&linux_dir)));
    }
    script.push_str("claude");
    for a in &claude_args {
        script.push(' ');
        script.push_str(a); // --resume and a checked id need no quoting
    }
    for f in spec.extra_flags.iter().chain(spec.prompt.iter()) {
        script.push(' ');
        script.push_str(&shell_quote(f));
    }
    let cwd = spec.cwd.clone().unwrap_or_else(|| "~".into());
    Ok(Launch {
        program: "wsl.exe".into(),
        // `-e` runs bash directly. After `--`, wsl.exe would pass the line to
        // the default shell, which expands `$(…)` inside the quoted script.
        args: vec!["-d".into(), distro, "--cd".into(), cwd, "-e".into(), "bash".into(), "-lic".into(), script],
        cwd: None,
    })
}

/// The path a WSL program uses for a Windows file: `C:\a\b` → `/mnt/c/a/b`;
/// a `\\wsl…` path → its Linux path. None for anything else.
pub fn to_wsl_path(windows_path: &str) -> Option<String> {
    if let Some(p) = wsl_linux_path(windows_path) {
        return Some(p);
    }
    let mut chars = windows_path.chars();
    let drive = chars.next().filter(|c| c.is_ascii_alphabetic())?;
    let rest = windows_path.get(1..)?.strip_prefix(":\\")?;
    Some(format!("/mnt/{}/{}", drive.to_ascii_lowercase(), rest.replace('\\', "/")))
}

/// Text to type for files dropped onto a tab: each path as that side sees it
/// (`/mnt/c/...` for WSL), quoted when it holds spaces or shell characters,
/// separated and followed by a space. None when nothing can be typed.
pub fn typed_paths(windows_paths: &[String], wsl: bool) -> Option<String> {
    let plain = |p: &str| p.chars().all(|c| c.is_alphanumeric() || "/\\:._-+@%,=~".contains(c));
    let parts: Vec<String> = windows_paths
        .iter()
        .filter_map(|p| {
            if wsl {
                let l = to_wsl_path(p)?;
                Some(if plain(&l) { l } else { shell_quote(&l) })
            } else {
                Some(if plain(p) { p.clone() } else { format!("\"{p}\"") })
            }
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(format!("{} ", parts.join(" ")))
    }
}

/// The Windows path of a Linux folder in the same WSL distro as a config dir
/// (`\\wsl.localhost\Ubuntu` + `/home/dev/shop`). None for a native config dir.
pub fn unc_for(config_dir: &str, linux_path: &str) -> Option<String> {
    let distro = wsl_distro(std::path::Path::new(config_dir))?;
    let prefix = if config_dir.starts_with(r"\\wsl$\") { r"\\wsl$" } else { r"\\wsl.localhost" };
    Some(format!(r"{prefix}\{distro}{}", linux_path.replace('/', "\\")))
}
