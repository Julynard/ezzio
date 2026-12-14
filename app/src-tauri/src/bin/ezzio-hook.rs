//! Ezzio's hook helper for Claude Code on native Windows. Claude Code runs it
//! from its settings.json, through Git Bash or PowerShell:
//!   ezzio-hook.exe stop                    the Stop hook
//!   ezzio-hook.exe statusline [<hex>]      the status line wrapper; <hex> is
//!                                          the user's own status line command
//! It never fails and never prints anything of its own, so it can't get in
//! Claude Code's way. A console program, unlike the Ezzio window, so both
//! shells wait for it and hand it stdin.

use std::io::{Read, Write};
use std::process::{Command, Stdio};

use ezzio_core::hooks::hex_decode;
use ezzio_core::winhook::{config_dir, git_bash, record_stop, save_statusline};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let dir = config_dir(std::env::var_os("CLAUDE_CONFIG_DIR"), home());
    match args.first().map(String::as_str) {
        Some("stop") => {
            if let Some(dir) = &dir {
                let _ = record_stop(dir, &input, chrono::Utc::now());
            }
        }
        Some("statusline") => {
            if let Some(dir) = &dir {
                let _ = save_statusline(dir, &input);
            }
            if let Some(original) = args.get(1).and_then(|h| hex_decode(h)) {
                run_original(&original, &input);
            }
        }
        _ => {}
    }
}

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(Into::into)
}

/// Runs the user's own status line command in the shell Claude Code would
/// have used (Git Bash, else PowerShell) and passes its output through.
fn run_original(command: &str, input: &str) {
    let bash = git_bash(std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH"), std::env::var_os("PATH"), &|p| p.is_file());
    let mut cmd = match bash {
        Some(bash) => {
            let mut c = Command::new(bash);
            c.arg("-c").arg(command);
            c
        }
        None => {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-Command", command]);
            c
        }
    };
    let Ok(mut child) = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    if let Ok(out) = child.wait_with_output() {
        let _ = std::io::stdout().write_all(&out.stdout);
    }
}
