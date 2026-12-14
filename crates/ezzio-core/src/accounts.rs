//! Accounts (§5.7): an identity (organization) with zero or one login (a
//! Claude Code config folder). A login's identity comes from Claude Code's own
//! `.claude.json`; only the organization and account ids and the organization
//! name are read. Tokens, credentials and e-mail addresses never are.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::sources::ConfigDir;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Identity {
    pub org: String,
    pub account_uuid: Option<String>,
    pub org_name: Option<String>,
}

/// Config folders in a home: `.claude` first, then `.claude-*`, sorted.
pub fn sibling_roots(home: &Path) -> Vec<PathBuf> {
    let mut others: Vec<PathBuf> = fs::read_dir(home)
        .map(|it| {
            it.flatten()
                .filter(|e| e.path().is_dir())
                .filter(|e| e.file_name().to_string_lossy().starts_with(".claude-"))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    others.sort();
    let mut out = vec![home.join(".claude")];
    out.extend(others);
    out
}

/// The file where Claude Code keeps the signed-in account for a config dir:
/// `<home>/.claude.json` for the default `<home>/.claude`, else
/// `<dir>/.claude.json`.
fn claude_json(dir: &Path) -> PathBuf {
    if dir.file_name().is_some_and(|n| n == ".claude") {
        if let Some(home) = dir.parent() {
            return home.join(".claude.json");
        }
    }
    dir.join(".claude.json")
}

/// Who this config folder is signed in as; None when not signed in, or when
/// the file is missing or can't be read.
pub fn login_identity(dir: &ConfigDir) -> Option<Identity> {
    let v: Value = serde_json::from_slice(&fs::read(claude_json(&dir.path)).ok()?).ok()?;
    let oa = v.get("oauthAccount")?;
    let text = |k: &str| oa.get(k).and_then(Value::as_str).map(str::to_string);
    Some(Identity { org: text("organizationUuid")?, account_uuid: text("accountUuid"), org_name: text("organizationName") })
}
