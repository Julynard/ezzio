//! The git branch of a session's folder, read from files (no git process).

use std::fs;
use std::path::{Path, PathBuf};

/// The `.git` folder for `dir` or the nearest parent that has one; a `.git`
/// file (worktree or submodule) points to it with `gitdir:`.
fn git_dir(dir: &Path) -> Option<PathBuf> {
    for d in dir.ancestors() {
        let g = d.join(".git");
        if g.is_dir() {
            return Some(g);
        }
        if let Ok(text) = fs::read_to_string(&g) {
            let target = text.trim().strip_prefix("gitdir:")?.trim().to_string();
            let p = PathBuf::from(&target);
            return Some(if p.is_absolute() { p } else { d.join(p) });
        }
    }
    None
}

/// The checked-out branch, or the short commit hash when detached.
pub fn git_branch(dir: &Path) -> Option<String> {
    let head = fs::read_to_string(git_dir(dir)?.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(b) => Some(b.to_string()),
        None if head.len() >= 7 && head.chars().all(|c| c.is_ascii_hexdigit()) => Some(head[..7].to_string()),
        None => None,
    }
}
