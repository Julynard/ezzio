//! How a terminal tab starts Claude Code. For WSL: `wsl.exe -d <distro> --cd
//! <folder> -- bash -lic 'exec [env CLAUDE_CONFIG_DIR=…] claude …'`. The login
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
    pub extra_flags: Vec<String>,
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

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn launch_command(spec: &LaunchSpec) -> Result<Launch, CoreError> {
    if let Some(id) = &spec.resume {
        if !valid_session_id(id) {
            return Err(CoreError::Invalid(format!("Not a session id: {id}")));
        }
    }
    let mut claude_args: Vec<String> = Vec::new();
    if let Some(id) = &spec.resume {
        claude_args.push("--resume".into());
        claude_args.push(id.clone());
    }

    let Some(distro) = wsl_distro(std::path::Path::new(&spec.config_dir)) else {
        // Native Windows: run claude directly in the session's folder.
        claude_args.extend(spec.extra_flags.iter().cloned());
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
    for f in &spec.extra_flags {
        script.push(' ');
        script.push_str(&shell_quote(f));
    }
    let cwd = spec.cwd.clone().unwrap_or_else(|| "~".into());
    Ok(Launch {
        program: "wsl.exe".into(),
        args: vec!["-d".into(), distro, "--cd".into(), cwd, "--".into(), "bash".into(), "-lic".into(), script],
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
