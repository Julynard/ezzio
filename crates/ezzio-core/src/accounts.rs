//! Accounts (§5.7): an identity (organization) with zero or one login (a
//! Claude Code config folder). A login's identity comes from Claude Code's own
//! `.claude.json`; only the organization and account ids and the organization
//! name are read. Tokens, credentials and e-mail addresses never are.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use crate::error::CoreError;
use crate::index::Index;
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

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS accounts (
    org TEXT PRIMARY KEY,
    name TEXT,
    color TEXT
);
CREATE TABLE IF NOT EXISTS pending_account_names (
    dir TEXT PRIMARY KEY,
    name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS folder_rules (
    folder TEXT PRIMARY KEY,
    org TEXT NOT NULL
);
";

/// Account colours, in the order new accounts get them.
pub const PALETTE: &[&str] = &["#E8964A", "#5B8DEF", "#4CC38A", "#C084FC", "#F472B6", "#FACC15"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Account {
    pub org: String,
    pub name: String,
    pub color: String,
    /// The badge letter: the name's first letter.
    pub letter: String,
    /// The config folder signed in as this account, if any (the first found).
    pub login_dir: Option<String>,
    /// More folders signed in to the same account.
    pub extra_dirs: Vec<String>,
    pub is_default: bool,
}

impl Index {
    /// Every account: those with a login (in folder order), then identities
    /// seen only in sessions. `logins` = (config dir, its signed-in identity).
    pub fn accounts(&self, logins: &[(String, Identity)]) -> Result<Vec<Account>, CoreError> {
        let mut orgs: Vec<String> = Vec::new();
        for (_, i) in logins {
            if !orgs.contains(&i.org) {
                orgs.push(i.org.clone());
            }
        }
        let mut seen: Vec<String> = Vec::new();
        for s in self.list()? {
            for o in s.org_ids {
                if !orgs.contains(&o) && !seen.contains(&o) {
                    seen.push(o);
                }
            }
        }
        seen.sort();
        orgs.extend(seen);

        let default = self.default_account_setting()?;
        let has_login = |org: &str| logins.iter().any(|(_, i)| i.org == org);
        let default = default.filter(|d| has_login(d)).or_else(|| logins.first().map(|(_, i)| i.org.clone()));
        let mut out = Vec::new();
        for (n, org) in orgs.iter().enumerate() {
            let stored: Option<(Option<String>, Option<String>)> = self
                .conn
                .query_row("SELECT name, color FROM accounts WHERE org = ?1", params![org], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let (mut name, color) = stored.unwrap_or((None, None));
            // A name typed in Add account, waiting for that folder's sign-in;
            // only when that folder is the account's only login, so signing in
            // to an existing account never renames it.
            let org_dirs: Vec<&String> = logins.iter().filter(|(_, i)| &i.org == org).map(|(d, _)| d).collect();
            if name.is_none() && org_dirs.len() == 1 {
                for d in org_dirs {
                    let pending: Option<String> = self
                        .conn
                        .query_row("SELECT name FROM pending_account_names WHERE dir = ?1", params![d], |r| r.get(0))
                        .optional()?;
                    if let Some(p) = pending {
                        let c = color.clone().unwrap_or_else(|| PALETTE[n % PALETTE.len()].to_string());
                        self.set_account(org, &p, &c)?;
                        self.conn.execute("DELETE FROM pending_account_names WHERE dir = ?1", params![d])?;
                        name = Some(p);
                        break;
                    }
                }
            }
            let dirs: Vec<String> = logins.iter().filter(|(_, i)| &i.org == org).map(|(d, _)| d.clone()).collect();
            // Personal plans are named "<e-mail>'s Organization": never show an e-mail.
            let org_name = logins
                .iter()
                .find(|(_, i)| &i.org == org)
                .and_then(|(_, i)| i.org_name.clone())
                .filter(|n| !n.contains('@'));
            let name = name.or(org_name).unwrap_or_else(|| format!("Account {}", org.chars().take(4).collect::<String>()));
            out.push(Account {
                org: org.clone(),
                letter: name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                name,
                color: color.unwrap_or_else(|| PALETTE[n % PALETTE.len()].to_string()),
                login_dir: dirs.first().cloned(),
                extra_dirs: dirs.iter().skip(1).cloned().collect(),
                is_default: default.as_deref() == Some(org.as_str()),
            });
        }
        Ok(out)
    }

    /// Remembers the name typed for a new account folder until it signs in.
    pub fn set_pending_account_name(&self, dir: &str, name: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO pending_account_names (dir, name) VALUES (?1, ?2)
             ON CONFLICT(dir) DO UPDATE SET name = excluded.name",
            params![dir, name.trim()],
        )?;
        Ok(())
    }

    pub fn set_account(&self, org: &str, name: &str, color: &str) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("An account needs a name.".into()));
        }
        self.conn.execute(
            "INSERT INTO accounts (org, name, color) VALUES (?1, ?2, ?3)
             ON CONFLICT(org) DO UPDATE SET name = excluded.name, color = excluded.color",
            params![org, name, color],
        )?;
        Ok(())
    }

    /// "New sessions use": only an account with a login can be the default.
    pub fn set_default_account(&self, org: &str, logins: &[(String, Identity)]) -> Result<(), CoreError> {
        if !logins.iter().any(|(_, i)| i.org == org) {
            return Err(CoreError::Invalid("That account has no signed-in Claude Code folder yet.".into()));
        }
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES ('default_account', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![org],
        )?;
        Ok(())
    }

    fn default_account_setting(&self) -> Result<Option<String>, CoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = 'default_account'", [], |r| r.get(0))
            .optional()?)
    }
}

/// A folder rule: new sessions in `folder` or below it use `org`'s login.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FolderRule {
    /// An absolute Linux path, without a trailing slash.
    pub folder: String,
    pub org: String,
}

/// A folder as rules store and match it: `~` expanded with `home`, trimmed,
/// absolute, no trailing slash. None for a relative path, a blank one, `/`
/// itself, or `~` with no home to expand it with.
pub fn normalize_folder(path: &str, home: Option<&str>) -> Option<String> {
    let p = path.trim();
    let p = if p == "~" {
        home?.to_string()
    } else if let Some(rest) = p.strip_prefix("~/") {
        format!("{}/{rest}", home?.trim_end_matches('/'))
    } else {
        p.to_string()
    };
    let p = p.trim_end_matches('/');
    (p.starts_with('/') && !p.is_empty()).then(|| p.to_string())
}

fn under(cwd: &str, folder: &str) -> bool {
    cwd == folder || cwd.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

impl Index {
    pub fn folder_rules(&self) -> Result<Vec<FolderRule>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT folder, org FROM folder_rules ORDER BY folder")?;
        let rules = stmt.query_map([], |r| Ok(FolderRule { folder: r.get(0)?, org: r.get(1)? }))?.collect::<Result<_, _>>()?;
        Ok(rules)
    }

    /// Adds or replaces the rule for a folder. Only an account with a login
    /// can have one, as with "New sessions use".
    pub fn set_folder_rule(&self, folder: &str, org: &str, logins: &[(String, Identity)], home: Option<&str>) -> Result<(), CoreError> {
        let Some(folder) = normalize_folder(folder, home) else {
            return Err(CoreError::Invalid("Give a full folder path, like ~/projects or /home/you/projects.".into()));
        };
        if !logins.iter().any(|(_, i)| i.org == org) {
            return Err(CoreError::Invalid("That account has no signed-in Claude Code folder yet.".into()));
        }
        self.conn.execute(
            "INSERT INTO folder_rules (folder, org) VALUES (?1, ?2)
             ON CONFLICT(folder) DO UPDATE SET org = excluded.org",
            params![folder, org],
        )?;
        Ok(())
    }

    pub fn remove_folder_rule(&self, folder: &str) -> Result<(), CoreError> {
        self.conn.execute("DELETE FROM folder_rules WHERE folder = ?1", params![folder])?;
        Ok(())
    }

    /// The account a new session in `cwd` should use: the longest rule over
    /// it whose account still has a login. None means "use the default".
    pub fn account_for_folder(&self, cwd: &str, logins: &[(String, Identity)], home: Option<&str>) -> Result<Option<String>, CoreError> {
        let Some(cwd) = normalize_folder(cwd, home) else { return Ok(None) };
        Ok(self
            .folder_rules()?
            .into_iter()
            .filter(|r| under(&cwd, &r.folder) && logins.iter().any(|(_, i)| i.org == r.org))
            .max_by_key(|r| r.folder.len())
            .map(|r| r.org))
    }
}

/// What can be shared from the first account's folder when adding one.
pub const SHAREABLE: &[&str] = &["skills", "commands", "agents", "CLAUDE.md", "settings.json"];

#[derive(Debug, Clone, PartialEq, serde::Deserialize, Serialize)]
pub struct AddAccount {
    pub name: String,
    /// Link the first account's skills, commands, agents, CLAUDE.md, settings.
    pub share_setup: bool,
    /// Link the first account's sessions folder (one shared projects/).
    pub share_sessions: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub label: String,
    /// Run as-is inside WSL (`wsl.exe -e …`): an argument list, never a shell line.
    pub argv: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AddPlan {
    pub dir: String,
    pub steps: Vec<Step>,
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// The steps that add an account folder `~/.claude-<name>` next to
/// `first_dir` (the first account's folder). `present` = which of SHAREABLE
/// exist in `first_dir`.
pub fn add_account_plan(home: &str, first_dir: &str, existing: &[String], a: &AddAccount, present: &[&str]) -> Result<AddPlan, CoreError> {
    let base = slug(&a.name);
    if base.is_empty() {
        return Err(CoreError::Invalid("Give the account a name with letters or digits.".into()));
    }
    let mut dir = format!("{home}/.claude-{base}");
    let mut n = 2;
    while existing.iter().any(|e| *e == dir) {
        dir = format!("{home}/.claude-{base}-{n}");
        n += 1;
    }
    let mut steps = vec![Step { label: format!("Create {dir}"), argv: vec!["mkdir".into(), "-p".into(), dir.clone()] }];
    let link = |what: &str, label: String| Step {
        label,
        argv: vec!["ln".into(), "-s".into(), format!("{first_dir}/{what}"), format!("{dir}/{what}")],
    };
    if a.share_setup {
        for what in SHAREABLE.iter().filter(|w| present.contains(w)) {
            if *what == "settings.json" {
                // Copied, not linked: Windows can't follow WSL links, and Ezzio
                // reads this file to connect the new folder.
                steps.push(Step {
                    label: format!("Copy settings.json from {first_dir}"),
                    argv: vec!["cp".into(), "-n".into(), format!("{first_dir}/settings.json"), format!("{dir}/settings.json")],
                });
            } else {
                steps.push(link(what, format!("Share {what} from {first_dir}")));
            }
        }
    }
    if a.share_sessions {
        steps.push(link("projects", format!("Share the sessions folder of {first_dir}")));
    }
    Ok(AddPlan { dir, steps })
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResumeAs {
    /// The target account's folder already has the session (shared folder).
    Direct,
    /// Copy the transcript into the target's projects folder first (a fork:
    /// the original is never changed), then resume there.
    CopyFirst { from: PathBuf, to: PathBuf },
}

pub fn resume_as(session_file: &Path, project_dir: &str, target_dir: &Path) -> ResumeAs {
    let name = session_file.file_name().unwrap_or_default();
    let to = target_dir.join("projects").join(project_dir).join(name);
    if to.exists() {
        ResumeAs::Direct
    } else {
        ResumeAs::CopyFirst { from: session_file.to_path_buf(), to }
    }
}

/// Copies a transcript for Resume as; refuses to replace an existing file.
pub fn copy_for_resume(from: &Path, to: &Path) -> Result<(), CoreError> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    std::io::copy(&mut fs::File::open(from)?, &mut out)?;
    Ok(())
}

/// An earlier Resume as copy that is older than the original (it lacks the
/// turns made since).
pub fn copy_is_stale(original: &Path, copy: &Path) -> bool {
    let m = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    matches!((m(original), m(copy)), (Some(o), Some(c)) if o > c)
}

/// Ezzio's own choices that travel in a setup file (see transfer.rs).
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, Serialize)]
pub struct EzzioSetup {
    #[serde(default)]
    pub accounts: Vec<SavedAccount>,
    #[serde(default)]
    pub rules: Vec<SavedRule>,
    /// Name and colour. Their sessions stay behind: chats aren't exported.
    #[serde(default)]
    pub groups: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, Serialize)]
pub struct SavedAccount {
    pub org: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize, Serialize)]
pub struct SavedRule {
    pub folder: String,
    pub org: String,
}

fn is_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl Index {
    /// Names, colours and folder rules of these accounts, and every group.
    pub fn saved_setup(&self, orgs: &[String]) -> Result<EzzioSetup, CoreError> {
        let mut stmt = self.conn.prepare("SELECT org, name, color FROM accounts WHERE name IS NOT NULL AND color IS NOT NULL ORDER BY org")?;
        let accounts: Vec<SavedAccount> =
            stmt.query_map([], |r| Ok(SavedAccount { org: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?.collect::<Result<_, _>>()?;
        Ok(EzzioSetup {
            accounts: accounts.into_iter().filter(|a| orgs.contains(&a.org)).collect(),
            rules: self
                .folder_rules()?
                .into_iter()
                .filter(|r| orgs.contains(&r.org))
                .map(|r| SavedRule { folder: r.folder, org: r.org })
                .collect(),
            groups: self.groups()?.into_iter().map(|g| (g.name, g.color)).collect(),
        })
    }

    /// Adds what isn't here yet; a name, rule or group already set here stays
    /// as it is. A rule may name an account that hasn't signed in on this
    /// computer: it starts working once it does. Returns how many were added.
    pub fn add_saved_setup(&self, s: &EzzioSetup) -> Result<usize, CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut added = 0;
        for a in s.accounts.iter().filter(|a| is_color(&a.color) && !a.name.trim().is_empty()) {
            added += tx.execute(
                "INSERT INTO accounts (org, name, color) VALUES (?1, ?2, ?3)
                 ON CONFLICT(org) DO UPDATE SET name = excluded.name, color = excluded.color WHERE accounts.name IS NULL",
                params![a.org, a.name.trim(), a.color],
            )?;
        }
        for r in &s.rules {
            let Some(folder) = normalize_folder(&r.folder, None) else { continue };
            added += tx.execute("INSERT OR IGNORE INTO folder_rules (folder, org) VALUES (?1, ?2)", params![folder, r.org])?;
        }
        for (name, color) in s.groups.iter().filter(|(n, c)| is_color(c) && !n.trim().is_empty()) {
            added += tx.execute("INSERT OR IGNORE INTO groups (name, color) VALUES (?1, ?2)", params![name.trim(), color])?;
        }
        tx.commit()?;
        Ok(added)
    }
}
