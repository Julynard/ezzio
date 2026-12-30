//! Finding Claude Code config folders (in WSL or locally) and their session files.

use crate::error::CoreError;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigDir {
    pub path: PathBuf,
    pub label: String,
}

/// Parses the output of `wsl.exe -l -q`: UTF-16LE, maybe with a BOM, NULs and blank lines.
/// Runs a command and returns its output, or None if it fails to start or
/// does not finish within `timeout` (then it is killed). Used for `wsl.exe`,
/// which can hang when the WSL service is stuck.
pub fn output_with_timeout(mut cmd: std::process::Command, timeout: Duration) -> Option<std::process::Output> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let stdout = reader.join().ok()?;
    Some(std::process::Output { status, stdout, stderr: Vec::new() })
}

/// [`output_with_timeout`] with `input` written to the command's stdin.
pub fn output_with_input(cmd: std::process::Command, input: Vec<u8>, timeout: Duration) -> Option<std::process::Output> {
    let (status, stdout) = output_partial(cmd, input, timeout);
    Some(std::process::Output { status: status?, stdout, stderr: Vec::new() })
}

/// Runs a command with `input` on stdin; returns its exit status (None when it
/// didn't start or ran out of time, then it is killed) and what it printed
/// until then.
pub fn output_partial(mut cmd: std::process::Command, input: Vec<u8>, timeout: Duration) -> (Option<std::process::ExitStatus>, Vec<u8>) {
    use std::io::{Read, Write};
    use std::process::Stdio;
    let Ok(mut child) = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return (None, Vec::new()) };
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else { return (None, Vec::new()) };
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    // Read in chunks so whatever came before a timeout is kept.
    let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = got.clone();
    let reader = thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap().extend_from_slice(&buf[..n]);
        }
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let _ = writer.join();
    if status.is_some() {
        let _ = reader.join();
    } else {
        // A killed child's children may keep the pipe open: don't wait for them.
        thread::sleep(Duration::from_millis(50));
    }
    let out = got.lock().unwrap().clone();
    (status, out)
}

pub fn parse_wsl_list(raw: &[u8]) -> Vec<String> {
    let units: Vec<u16> = raw
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
        .split(['\r', '\n'])
        .map(|l| l.trim_matches(|c: char| c == '\u{feff}' || c == '\0' || c.is_whitespace()))
        .filter(|l| !l.is_empty() && !l.starts_with("docker-desktop"))
        .map(str::to_string)
        .collect()
}

/// `\\wsl.localhost\<distro>\home\<user>\.claude` for each distro with a known user.
/// Built as a string so the Windows form is kept on any OS.
pub fn wsl_candidate_roots(distros: &[String], users_by_distro: &HashMap<String, String>) -> Vec<PathBuf> {
    distros
        .iter()
        .filter_map(|d| {
            users_by_distro
                .get(d)
                .map(|u| PathBuf::from(format!(r"\\wsl.localhost\{d}\home\{u}\.claude")))
        })
        .collect()
}

/// Roots that contain a `projects` folder. Each root is checked on its own
/// thread; a root that doesn't answer within `timeout` (WSL stopped, network
/// path) is left out.
pub fn find_config_dirs(roots: &[PathBuf], timeout: Duration) -> Vec<ConfigDir> {
    let (tx, rx) = mpsc::channel();
    for (i, root) in roots.iter().enumerate() {
        let tx = tx.clone();
        let root = root.clone();
        thread::spawn(move || {
            // A folder with sessions, or a fresh one Claude Code has signed in to.
            // The default ~/.claude keeps that file next to it, not inside.
            let beside = root.file_name().is_some_and(|n| n == ".claude") && root.is_dir() && root.with_file_name(".claude.json").is_file();
            let ok = root.join("projects").is_dir() || root.join(".claude.json").is_file() || beside;
            let _ = tx.send((i, root, ok));
        });
    }
    drop(tx);

    let deadline = Instant::now() + timeout;
    let mut found: Vec<(usize, PathBuf)> = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok((i, root, true)) => found.push((i, root)),
            Ok(_) => {}
            Err(_) => break, // timed out or all threads done
        }
    }
    found.sort_by_key(|(i, _)| *i);
    found
        .into_iter()
        .map(|(_, path)| ConfigDir { label: label_for(&path), path })
        .collect()
}

/// How a Claude Code folder is named in lists.
pub fn label_for(path: &Path) -> String {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\wsl.localhost\") {
        let distro = rest.split('\\').next().unwrap_or("WSL");
        let folder = rest.rsplit('\\').next().unwrap_or(".claude");
        return format!("WSL {distro} ~/{folder}");
    }
    // C:\Users\<name>\.claude → "Windows ~\.claude"
    let parts: Vec<&str> = s.split('\\').collect();
    if let [drive, users, _name, folder] = parts.as_slice() {
        if drive.len() == 2 && drive.ends_with(':') && users.eq_ignore_ascii_case("Users") {
            return format!("Windows ~\\{folder}");
        }
    }
    s.into_owned()
}

/// `projects/*/*.jsonl`, newest modified first.
pub fn list_session_files(dir: &ConfigDir) -> Vec<PathBuf> {
    try_list_session_files(dir).unwrap_or_default()
}

/// Session files of a config dir, newest first. An unreachable config dir or
/// an unreadable project folder is an error, so a WSL restart is never taken
/// for "every session was deleted". A config dir with no `projects/` yet is empty.
pub fn try_list_session_files(dir: &ConfigDir) -> Result<Vec<PathBuf>, CoreError> {
    fs::read_dir(&dir.path)?;
    let projects = match fs::read_dir(dir.path.join("projects")) {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for project in projects {
        let project = project?;
        if !project.path().is_dir() {
            continue;
        }
        for entry in fs::read_dir(project.path())? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((modified, path));
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(files.into_iter().map(|(_, p)| p).collect())
}

/// The Linux path inside WSL for a Windows `\\wsl.localhost\<distro>\...` or
/// `\\wsl$\<distro>\...` path; None for any other path.
pub fn wsl_linux_path(windows_path: &str) -> Option<String> {
    let rest = windows_path
        .strip_prefix(r"\\wsl.localhost\")
        .or_else(|| windows_path.strip_prefix(r"\\wsl$\"))?;
    let (_distro, inner) = rest.split_once('\\')?;
    Some(format!("/{}", inner.replace('\\', "/")))
}
