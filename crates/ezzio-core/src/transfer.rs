//! Export setup / Import setup: carries a person's Claude Code setup (their
//! instructions, settings, skills, hooks, memories) and Ezzio's own choices to
//! another computer in one zip file.
//!
//! What may travel is a fixed list ([`place_of`]), checked on the way out and
//! again on the way in. Sign-ins, chats and anything that looks like a key are
//! never on it. An import is a plan the person sees first; replaced files are
//! copied to a backup folder before anything is written.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::accounts::{EzzioSetup, FolderRule};
use crate::error::CoreError;
use crate::hooks::{rewrap_statusline, strip_ezzio, unwrap_statusline, HOOK_MARKER, STATUSLINE_MARKER};
use crate::launch::shell_quote;
use crate::secrets::detect;
use crate::skills::in_parallel;

const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const FILES: &str = "files/";
const MAX_FILE: u64 = 5 * 1024 * 1024;
const MAX_TOTAL: u64 = 200 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;
/// Longer files are replaced without showing their text in the preview.
const MAX_SHOWN: usize = 200 * 1024;

/// The ids of what Ezzio itself adds to a setup file.
pub const ACCOUNTS: &str = "ezzio/accounts";
pub const GROUPS: &str = "ezzio/groups";

const SINGLE_FILES: &[&str] = &["CLAUDE.md", "settings.json", "keybindings.json"];
/// Folders where each entry is picked on its own.
const PICKED: &[&str] = &["skills", "commands", "agents", "rules", "output-styles"];
/// Folders whose files need each other, so they travel together.
const WHOLE: &[&str] = &["hooks", "templates"];
const SCRIPTS: &[&str] = &["sh", "js", "mjs", "cjs", "py", "ps1"];
/// Consent given on one computer; the next one asks again.
const NOT_CARRIED: &[&str] = &["skipDangerousModePermissionPrompt"];

/// One home folder and the Claude Code folders in it.
#[derive(Debug, Clone)]
pub struct Home {
    /// As this program opens it (`\\wsl.localhost\Ubuntu\home\me`).
    pub local: PathBuf,
    /// As Claude Code writes it (`/home/me`).
    pub text: String,
    pub dirs: Vec<Dir>,
}

#[derive(Debug, Clone)]
pub struct Dir {
    /// `.claude` or `.claude-<name>`.
    pub name: String,
    /// The account signed in there, if any.
    pub org: Option<String>,
    /// `projects/` is a link to another folder's sessions.
    pub shared_sessions: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Instructions,
    Settings,
    Keys,
    Script,
    Skill,
    Command,
    Agent,
    Rule,
    Style,
    Hooks,
    Templates,
    Memory,
    Plugins,
    Accounts,
    Groups,
}

/// One thing to tick in Export.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub label: String,
    /// The Claude Code folder it is in; empty for Ezzio's own.
    pub dir: String,
    /// The account it belongs to, as far as Ezzio can tell.
    pub org: Option<String>,
    pub files: usize,
    pub bytes: u64,
}

/// A file that doesn't travel, and why. Never says what was in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LeftOut {
    pub item: String,
    pub path: String,
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Inventory {
    pub items: Vec<Item>,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exported {
    pub path: String,
    pub files: usize,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Plugins {
    /// Marketplace name and what `claude plugin marketplace add` takes.
    marketplaces: Vec<(String, String)>,
    /// `name@marketplace`.
    installed: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    made_at: DateTime<Utc>,
    home: String,
    #[serde(default)]
    plugins: BTreeMap<String, Plugins>,
    #[serde(default)]
    ezzio: EzzioSetup,
}

/// Where a file in a setup belongs.
#[derive(Debug, PartialEq)]
struct Place {
    item: String,
    kind: Kind,
    label: String,
}

fn is_config_dir(name: &str) -> bool {
    name == ".claude"
        || name.strip_prefix(".claude-").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
}

/// A name that is one plain path step on Linux and on Windows.
fn is_plain(name: &str) -> bool {
    !name.is_empty() && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}

/// Never carried, wherever it is.
fn is_barred(name: &str) -> bool {
    let low = name.to_lowercase();
    [".git", ".trash", "node_modules", "__pycache__", ".credentials.json", ".claude.json", ".ssh", ".npmrc", ".netrc"].contains(&low.as_str())
        || low == ".env"
        || (low.starts_with(".env.") && low != ".env.example")
        || [".jsonl", ".pem", ".key", ".pfx", ".p12"].iter().any(|e| low.ends_with(e))
}

/// A file whose own name says it holds sign-in details. The key patterns miss
/// passwords written out in a sentence.
fn names_a_secret(name: &str) -> bool {
    let low = name.to_lowercase();
    ["credential", "password", "passwd", "secret"].iter().any(|w| low.contains(w))
}

fn is_script(name: &str) -> bool {
    name != HOOK_MARKER && name != STATUSLINE_MARKER && name.rsplit_once('.').is_some_and(|(n, e)| !n.is_empty() && SCRIPTS.contains(&e))
}

/// The item a file belongs to, from its path below the home folder
/// (`.claude/skills/x/SKILL.md`). None: it may not travel.
fn place_of(path: &str) -> Option<Place> {
    let parts: Vec<&str> = path.split('/').collect();
    if !is_config_dir(parts[0]) || !parts.iter().all(|p| is_plain(p) && !is_barred(p)) {
        return None;
    }
    let place = |item: &[&str], kind, label: &str| Some(Place { item: item.join("/"), kind, label: label.to_string() });
    match parts.as_slice() {
        [_, "CLAUDE.md"] => place(&parts, Kind::Instructions, "CLAUDE.md"),
        [_, "settings.json"] => place(&parts, Kind::Settings, "settings.json"),
        [_, "keybindings.json"] => place(&parts, Kind::Keys, "keybindings.json"),
        [_, file] if is_script(file) => place(&parts, Kind::Script, file),
        // Claude Code brings these down from claude.ai by itself.
        [_, "skills", "synced", ..] => None,
        [_, folder, entry, ..] if PICKED.contains(folder) && !entry.starts_with('.') => {
            let kind = match *folder {
                "skills" => Kind::Skill,
                "commands" => Kind::Command,
                "agents" => Kind::Agent,
                "rules" => Kind::Rule,
                _ => Kind::Style,
            };
            place(&parts[..3], kind, entry.strip_suffix(".md").unwrap_or(entry))
        }
        [_, folder, _, ..] if WHOLE.contains(folder) => place(&parts[..2], if *folder == "hooks" { Kind::Hooks } else { Kind::Templates }, folder),
        [_, "projects", project, "memory", _, ..] => place(&parts[..4], Kind::Memory, project),
        _ => None,
    }
}

/// A folder path as Claude Code names it under `projects/`.
fn project_name(path: &str) -> String {
    path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

struct Raw {
    path: String,
    item: String,
    file: PathBuf,
}

/// Resolves links; Windows can't follow links inside WSL, so the app asks WSL.
pub type RealPaths<'a> = &'a dyn Fn(&[PathBuf]) -> Vec<PathBuf>;

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

fn entries(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(dir)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<_, _>>()?;
    names.sort();
    Ok(names)
}

/// Every file of the setup that may travel, before looking inside.
fn collect(home: &Home, real: RealPaths) -> (Vec<Raw>, Vec<LeftOut>) {
    let mut raws = Vec::new();
    let mut out = Vec::new();
    // Which scripts the settings run. Read without Ezzio's wrapper, which hides
    // the person's own command as hex on native Windows; one folder's settings
    // may run a script kept in another's.
    let settings: String = home
        .dirs
        .iter()
        .filter_map(|d| fs::read_to_string(home.local.join(&d.name).join("settings.json")).ok())
        .map(|t| settings_to_carry(&t).map(|(t, _)| t).unwrap_or(t))
        .collect();
    for dir in &home.dirs {
        let root = home.local.join(&dir.name);
        // Files and folders to walk: (path below home, where it is).
        let mut top: Vec<(String, PathBuf)> = Vec::new();
        for name in entries(&root).unwrap_or_default() {
            let wanted = SINGLE_FILES.contains(&name.as_str())
                || PICKED.contains(&name.as_str())
                || WHOLE.contains(&name.as_str())
                || (is_script(&name) && settings.contains(&name))
                || (name == "projects" && !dir.shared_sessions);
            if wanted {
                top.push((format!("{}/{name}", dir.name), root.join(&name)));
            }
        }
        follow(&mut top, real);
        // One level down, where each skill may be a link of its own.
        let mut next = Vec::new();
        for (path, at) in top {
            let folder = path.rsplit('/').next().unwrap_or_default();
            if folder == "projects" {
                for project in entries(&at).unwrap_or_default() {
                    let memory = at.join(&project).join("memory");
                    if memory.is_dir() {
                        next.push((format!("{path}/{project}/memory"), memory));
                    }
                }
            } else if PICKED.contains(&folder) {
                for entry in entries(&at).unwrap_or_default() {
                    if !(folder == "skills" && entry == "synced") {
                        next.push((format!("{path}/{entry}"), at.join(&entry)));
                    }
                }
            } else {
                next.push((path, at));
            }
        }
        follow(&mut next, real);
        for (path, at) in next {
            walk(&path, &at, 0, &mut raws, &mut out);
        }
    }
    (raws, out)
}

fn follow(paths: &mut [(String, PathBuf)], real: RealPaths) {
    // One that is there but can't be opened may be a link Windows doesn't show as one.
    let links: Vec<usize> = (0..paths.len()).filter(|i| is_link(&paths[*i].1) || fs::metadata(&paths[*i].1).is_err()).collect();
    if links.is_empty() {
        return;
    }
    let found = real(&links.iter().map(|i| paths[*i].1.clone()).collect::<Vec<_>>());
    for (i, at) in links.into_iter().zip(found) {
        paths[i].1 = at;
    }
}

fn walk(path: &str, at: &Path, depth: usize, raws: &mut Vec<Raw>, out: &mut Vec<LeftOut>) {
    let name = path.rsplit('/').next().unwrap_or_default();
    if is_barred(name) {
        return;
    }
    let mut skip = |why: &str| {
        let item = place_of(path).or_else(|| place_of(&format!("{path}/x"))).map(|p| p.item).unwrap_or_default();
        out.push(LeftOut { item, path: path.to_string(), why: why.to_string() });
    };
    // The top of an item may be a link the caller followed; deeper ones stay out.
    if depth > 0 && is_link(at) {
        return skip("It is a link to somewhere else.");
    }
    let Ok(meta) = fs::metadata(at) else { return skip("It can't be read.") };
    if meta.is_dir() {
        let Ok(names) = entries(at) else { return skip("It can't be read.") };
        if depth > 12 {
            return skip("Its folders go too deep.");
        }
        for n in names {
            walk(&format!("{path}/{n}"), &at.join(&n), depth + 1, raws, out);
        }
    } else if meta.len() > MAX_FILE {
        skip("It is larger than 5 MB.");
    } else if names_a_secret(name) {
        skip("Its name says it holds a password or secret.");
    } else if let Some(place) = place_of(path) {
        raws.push(Raw { path: path.to_string(), item: place.item, file: at.to_path_buf() });
    } else if !is_plain(name) {
        skip("Its name can't be used on Windows.");
    }
}

/// Reads the files; leaves out any with something like a key in it.
fn load(raws: Vec<Raw>) -> (Vec<(Raw, Vec<u8>)>, Vec<LeftOut>) {
    let mut good = Vec::new();
    let mut out = Vec::new();
    for (raw, read) in in_parallel(raws, |r| {
        let read = fs::read(&r.file).map_err(|_| "It can't be read.".to_string()).and_then(|bytes| {
            let mut dropped = Vec::new();
            let bytes = if r.path.ends_with("/settings.json") && r.item == r.path {
                let (text, d) = settings_to_carry(&String::from_utf8_lossy(&bytes))?;
                dropped = d;
                text.into_bytes()
            } else {
                bytes
            };
            let mut kinds: Vec<&str> = detect(&String::from_utf8_lossy(&bytes), true).iter().map(|f| f.kind).collect();
            kinds.sort();
            kinds.dedup();
            if kinds.is_empty() {
                Ok((bytes, dropped))
            } else {
                Err(format!("It seems to hold a secret ({}).", kinds.join(", ")))
            }
        });
        (r, read)
    }) {
        match read {
            Ok((bytes, dropped)) => {
                out.extend(dropped.into_iter().map(|name| LeftOut {
                    item: raw.item.clone(),
                    path: format!("{} › env › {name}", raw.path),
                    why: "It seems to hold a secret. Set it by hand on the other computer.".into(),
                }));
                good.push((raw, bytes));
            }
            Err(why) => out.push(LeftOut { item: raw.item, path: raw.path, why }),
        }
    }
    (good, out)
}

/// settings.json without Ezzio's own additions, one-computer consent and
/// secret-looking variables, whose names are returned.
fn settings_to_carry(text: &str) -> Result<(String, Vec<String>), String> {
    let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(text) else { return Err("It isn't valid JSON.".into()) };
    clean_settings(&mut root);
    let mut dropped = Vec::new();
    if let Some(env) = root.get_mut("env").and_then(Value::as_object_mut) {
        env.retain(|name, value| {
            let up = name.to_uppercase();
            let secret = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "AUTH"].iter().any(|w| up.contains(w))
                // A number, such as MAX_THINKING_TOKENS, isn't one.
                && !value.as_str().is_none_or(|v| v.parse::<f64>().is_ok() || v.is_empty())
                || !detect(&format!("{name}={}", value.as_str().unwrap_or_default()), true).is_empty();
            if secret {
                dropped.push(name.clone());
            }
            !secret
        });
    }
    Ok((pretty(&root), dropped))
}

fn clean_settings(root: &mut Map<String, Value>) {
    strip_ezzio(root);
    for k in NOT_CARRIED {
        root.shift_remove(*k);
    }
}

fn pretty(root: &Map<String, Value>) -> String {
    serde_json::to_string_pretty(root).unwrap_or_default() + "\n"
}

/// Plugins installed for the whole account, and where they come from.
fn plugins_in(root: &Path) -> Plugins {
    let json = |name: &str| -> Value {
        fs::read(root.join("plugins").join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
    };
    let all = json("installed_plugins.json");
    let mut installed: Vec<String> = all
        .get("plugins")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, i)| i.as_array().is_some_and(|i| i.iter().any(|i| i.get("scope").and_then(Value::as_str) == Some("user"))))
        .map(|(k, _)| k.clone())
        .filter(|k| is_plugin_key(k))
        .collect();
    installed.sort();
    let used: HashSet<&str> = installed.iter().filter_map(|k| k.split_once('@')).map(|(_, m)| m).collect();
    let marketplaces = json("known_marketplaces.json")
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| used.contains(name.as_str()))
        .filter_map(|(name, m)| {
            let s = m.get("source")?;
            let from = s.get("repo").or_else(|| s.get("url"))?.as_str()?;
            // An address can carry a password.
            detect(from, true).is_empty().then(|| (name.clone(), from.to_string()))
        })
        .collect();
    Plugins { marketplaces, installed }
}

fn is_plugin_key(k: &str) -> bool {
    !k.starts_with('-') && k.split_once('@').is_some_and(|(n, m)| [n, m].iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))))
}

/// The account whose folder rule covers a project, else the folder's own.
fn owner(path: &str, dir: &Dir, rules: &[FolderRule]) -> Option<String> {
    let project = path.split('/').nth(2).unwrap_or_default();
    rules
        .iter()
        .filter(|_| path.contains("/projects/"))
        .map(|r| (project_name(&r.folder), &r.org))
        .filter(|(p, _)| project == p || project.strip_prefix(p.as_str()).is_some_and(|rest| rest.starts_with('-')))
        .max_by_key(|(p, _)| p.len())
        .map(|(_, org)| org.clone())
        .or_else(|| dir.org.clone())
}

/// Everything that can be exported, for the person to pick from.
pub fn inventory(home: &Home, rules: &[FolderRule], ezzio: &EzzioSetup, real: RealPaths) -> Inventory {
    let (raws, mut left_out) = collect(home, real);
    let (files, secret) = load(raws);
    left_out.extend(secret);
    let mut items: Vec<Item> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (raw, bytes) in &files {
        let i = *at.entry(raw.item.clone()).or_insert_with(|| {
            let place = place_of(&raw.path).expect("collected files have a place");
            let dir = home.dirs.iter().find(|d| raw.path.split('/').next() == Some(&d.name)).expect("from one of these");
            items.push(Item { id: place.item, kind: place.kind, label: place.label, dir: dir.name.clone(), org: owner(&raw.path, dir, rules), files: 0, bytes: 0 });
            items.len() - 1
        });
        items[i].files += 1;
        items[i].bytes += bytes.len() as u64;
    }
    for dir in &home.dirs {
        let n = plugins_in(&home.local.join(&dir.name)).installed.len();
        if n > 0 {
            items.push(Item { id: format!("{}/plugins", dir.name), kind: Kind::Plugins, label: "Plugin list".into(), dir: dir.name.clone(), org: dir.org.clone(), files: n, bytes: 0 });
        }
    }
    let mut own = |id: &str, kind, label: &str, files| {
        if files > 0 {
            items.push(Item { id: id.into(), kind, label: label.into(), dir: String::new(), org: None, files, bytes: 0 });
        }
    };
    own(ACCOUNTS, Kind::Accounts, "Account names, colours and folder rules", ezzio.accounts.len() + ezzio.rules.len());
    own(GROUPS, Kind::Groups, "Session groups (names and colours)", ezzio.groups.len());
    Inventory { items, left_out }
}

/// Writes the picked items to a zip file at `to`. `ezzio` holds only the
/// accounts the person picked.
pub fn export(home: &Home, picked: &[String], ezzio: &EzzioSetup, real: RealPaths, to: &Path, now: DateTime<Utc>) -> Result<Exported, CoreError> {
    let picked: HashSet<&str> = picked.iter().map(String::as_str).collect();
    let (raws, mut left_out) = collect(home, real);
    let (files, secret) = load(raws.into_iter().filter(|r| picked.contains(r.item.as_str())).collect());
    left_out.retain(|l| picked.contains(l.item.as_str()));
    left_out.extend(secret);
    let plugins: BTreeMap<String, Plugins> = home
        .dirs
        .iter()
        .filter(|d| picked.contains(format!("{}/plugins", d.name).as_str()))
        .map(|d| (d.name.clone(), plugins_in(&home.local.join(&d.name))))
        .collect();
    let has_accounts = picked.contains(ACCOUNTS);
    let ezzio = EzzioSetup {
        accounts: if has_accounts { ezzio.accounts.clone() } else { Vec::new() },
        rules: if has_accounts { ezzio.rules.clone() } else { Vec::new() },
        groups: if picked.contains(GROUPS) { ezzio.groups.clone() } else { Vec::new() },
    };
    if files.is_empty() && plugins.is_empty() && ezzio == EzzioSetup::default() {
        return Err(CoreError::Invalid("There is nothing to export in what you picked.".into()));
    }
    let manifest = Manifest { format: FORMAT, made_at: now, home: home.text.clone(), plugins, ezzio };

    // Written next to the target and renamed, so a failure never leaves half a file there.
    let part = to.with_extension("zip.part");
    let written = (|| -> Result<(), CoreError> {
        let mut zip = zip::ZipWriter::new(fs::File::create(&part)?);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST, options).map_err(bad_zip)?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        for (raw, bytes) in &files {
            zip.start_file(format!("{FILES}{}", raw.path), options).map_err(bad_zip)?;
            zip.write_all(bytes)?;
        }
        zip.finish().map_err(bad_zip)?.sync_all()?;
        fs::rename(&part, to)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written?;
    Ok(Exported { path: to.to_string_lossy().into_owned(), files: files.len(), left_out })
}

fn bad_zip(e: zip::result::ZipError) -> CoreError {
    CoreError::Invalid(format!("That file can't be used as a zip file: {e}"))
}

/// Turns the old home folder into the new one wherever it is written.
struct Rewrite(Vec<(String, String)>);

impl Rewrite {
    fn new(from: &str, to: &str) -> Result<Rewrite, CoreError> {
        if from.starts_with('/') != to.starts_with('/') {
            return Err(CoreError::Invalid("This setup comes from the other kind of Claude Code: one is in WSL, the other on Windows itself. Import it where Claude Code runs the same way.".into()));
        }
        let (from, to) = (from.trim_end_matches(['/', '\\']), to.trim_end_matches(['/', '\\']));
        if from.len() < 2 || to.is_empty() {
            return Err(CoreError::Invalid("This setup file doesn't say which home folder it came from.".into()));
        }
        if from == to {
            return Ok(Rewrite(Vec::new()));
        }
        let mut pairs = vec![(from.to_string(), to.to_string())];
        if !from.starts_with('/') {
            pairs.push((from.replace('\\', "\\\\"), to.replace('\\', "\\\\")));
            pairs.push((from.replace('\\', "/"), to.replace('\\', "/")));
        }
        pairs.push((format!("projects/{}", project_name(from)), format!("projects/{}", project_name(to))));
        Ok(Rewrite(pairs))
    }

    fn text(&self, text: &str) -> String {
        self.0.iter().fold(text.to_string(), |t, (from, to)| replace_whole(&t, from, to))
    }

    /// Paths and Claude Code's names for project folders.
    fn path(&self, path: &str) -> String {
        match self.0.last() {
            Some((from, to)) if path.contains("/projects/") => replace_whole(path, from, to),
            _ => path.to_string(),
        }
    }
}

/// Replaces `from` only where it is a whole path: `/home/me` in `/home/me/x`,
/// not in `/home/mel` or `/mnt/home/me`.
fn replace_whole(text: &str, from: &str, to: &str) -> String {
    let project = from.starts_with("projects/");
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in text.match_indices(from) {
        let before = text[..at].chars().next_back();
        let after = text[at + from.len()..].chars().next();
        let inside = |c: char| c.is_alphanumeric() || c == '_';
        // A project's name goes on with "-" where its path has "/".
        // `${X:-/home/me}` is one too, so a "-" before it is fine.
        if before.is_some_and(|c| inside(c) || c == '.') || after.is_some_and(|c| inside(c) || (c == '-' && !project)) {
            continue;
        }
        out.push_str(&text[done..at]);
        out.push_str(to);
        done = at + from.len();
    }
    out + &text[done..]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    New,
    Replace,
    Same,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanFile {
    /// Below the home folder.
    pub path: String,
    pub state: State,
    /// The text now and after, for a file that changes and for settings.json.
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanItem {
    pub id: String,
    pub kind: Kind,
    pub label: String,
    pub dir: String,
    pub files: Vec<PlanFile>,
    /// Why it can't be imported here.
    pub problem: Option<String>,
    /// What the person saw; an import of anything else is refused.
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportPlan {
    pub made_at: DateTime<Utc>,
    pub home_from: String,
    pub home_to: String,
    pub items: Vec<PlanItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Imported {
    pub written: usize,
    /// Where the replaced files were copied to first.
    pub backup: Option<String>,
    /// Files that couldn't be written, and why.
    pub failed: Vec<(String, String)>,
    /// New scripts that have to be made runnable (on Windows, by WSL).
    #[serde(skip)]
    pub runnable: Vec<PathBuf>,
    /// Claude Code folders that got something.
    pub dirs: Vec<String>,
    /// Commands to run in a terminal to get the plugins.
    pub plugin_commands: Vec<String>,
    /// For the caller to add to Ezzio's own data.
    #[serde(skip)]
    pub ezzio: EzzioSetup,
}

struct Change {
    path: String,
    target: PathBuf,
    now: Option<Vec<u8>>,
    after: Vec<u8>,
}

impl Change {
    fn state(&self) -> State {
        match &self.now {
            None => State::New,
            Some(n) if *n == self.after => State::Same,
            Some(_) => State::Replace,
        }
    }
}

struct Prepared {
    place: Place,
    dir: String,
    changes: Vec<Change>,
    problem: Option<String>,
}

fn read_archive(file: &Path) -> Result<(Manifest, Vec<(String, Vec<u8>)>), CoreError> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file)?).map_err(bad_zip)?;
    if zip.len() > MAX_ENTRIES {
        return Err(CoreError::Invalid("That zip file holds too many files to be an Ezzio setup.".into()));
    }
    let mut manifest = None;
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(bad_zip)?;
        let name = entry.name().map_err(bad_zip)?.into_owned();
        let mut bytes = Vec::new();
        // The size a zip states can lie: count what really comes out.
        entry.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > MAX_FILE || total > MAX_TOTAL {
            return Err(CoreError::Invalid("That zip file is too large to be an Ezzio setup.".into()));
        }
        if name == MANIFEST {
            manifest = Some(bytes);
        } else {
            let path = name.strip_prefix(FILES).filter(|p| place_of(p).is_some());
            let Some(path) = path else {
                return Err(CoreError::Invalid("That zip file holds something an Ezzio setup never has. Nothing was imported.".into()));
            };
            files.push((path.to_string(), bytes));
        }
    }
    let not_ours = || CoreError::Invalid("That isn't a setup file made by Ezzio.".into());
    let manifest: Value = serde_json::from_slice(&manifest.ok_or_else(not_ours)?).map_err(|_| not_ours())?;
    if manifest.get("format").and_then(Value::as_u64).ok_or_else(not_ours)? > u64::from(FORMAT) {
        return Err(CoreError::Invalid("That setup file was made by a newer Ezzio. Update Ezzio first.".into()));
    }
    Ok((serde_json::from_value(manifest).map_err(|_| not_ours())?, files))
}

fn prepare(file: &Path, home: &Home) -> Result<(Manifest, BTreeMap<String, Prepared>), CoreError> {
    let (mut manifest, files) = read_archive(file)?;
    let rewrite = Rewrite::new(&manifest.home, &home.text)?;
    for r in &mut manifest.ezzio.rules {
        r.folder = rewrite.text(&r.folder);
    }
    manifest.plugins.retain(|d, _| is_config_dir(d));

    let read = in_parallel(files, |(path, bytes)| {
        let path = rewrite.path(&path);
        let bytes = match String::from_utf8(bytes) {
            Ok(text) => rewrite.text(&text).into_bytes(),
            Err(e) => e.into_bytes(),
        };
        let target = path.split('/').fold(home.local.clone(), |p, step| p.join(step));
        // Writing through a link would change a file somewhere else.
        let mut step = home.local.clone();
        let linked = path.split('/').any(|s| {
            step.push(s);
            is_link(&step)
        });
        let now = match fs::read(&target) {
            _ if linked => Err("It is a link on this computer, so it stays as it is.".to_string()),
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("The file here can't be read: {e}")),
        };
        (path, bytes, target, now)
    });
    let mut items: BTreeMap<String, Prepared> = BTreeMap::new();
    for (path, bytes, target, now) in read {
        let Some(place) = place_of(&path) else { continue };
        let is_settings = place.kind == Kind::Settings;
        let item = items.entry(place.item.clone()).or_insert_with(|| Prepared {
            dir: path.split('/').next().unwrap_or_default().to_string(),
            place,
            changes: Vec::new(),
            problem: None,
        });
        let change = now.and_then(|now| {
            let after = if is_settings { merged_settings(now.as_deref(), &bytes)? } else { bytes };
            Ok(Change { path, target, now, after })
        });
        match change {
            Ok(c) => item.changes.push(c),
            Err(why) => item.problem = Some(why),
        }
    }
    Ok((manifest, items))
}

/// This computer's settings with the imported ones added. The imported value
/// wins, lists are joined, and Ezzio stays connected if it was.
fn merged_settings(now: Option<&[u8]>, incoming: &[u8]) -> Result<Vec<u8>, String> {
    let Ok(Value::Object(mut new)) = serde_json::from_slice::<Value>(incoming) else {
        return Err("The settings.json in the setup file isn't valid.".into());
    };
    clean_settings(&mut new);
    let text = now.unwrap_or_default();
    let old: Map<String, Value> = if text.trim_ascii().is_empty() {
        Map::new()
    } else {
        match serde_json::from_slice(text) {
            Ok(Value::Object(m)) => m,
            _ => return Err("settings.json on this computer isn't valid, so nothing can be added to it.".into()),
        }
    };
    let line = |m: &Map<String, Value>| m.get("statusLine").and_then(|s| s.get("command")).and_then(Value::as_str).map(str::to_string);
    let ours = line(&old).filter(|c| unwrap_statusline(c).is_some());
    let mut merged = old.clone();
    merge(&mut merged, new.clone());
    if let (Some(ours), Some(command)) = (ours, line(&new)) {
        if let Some(wrapped) = rewrap_statusline(&ours, Some(&command)) {
            merged["statusLine"]["command"] = Value::String(wrapped);
        }
    }
    if merged == old && now.is_some() {
        return Ok(text.to_vec());
    }
    Ok(pretty(&merged).into_bytes())
}

fn merge(into: &mut Map<String, Value>, from: Map<String, Value>) {
    for (k, v) in from {
        match (into.get_mut(&k), v) {
            (Some(Value::Object(a)), Value::Object(b)) => merge(a, b),
            (Some(Value::Array(a)), Value::Array(b)) => {
                for x in b {
                    if !a.contains(&x) {
                        a.push(x);
                    }
                }
            }
            (_, v) => {
                into.insert(k, v);
            }
        }
    }
}

fn fingerprint(p: &Prepared) -> String {
    let mut h = Sha256::new();
    for c in &p.changes {
        h.update(Sha256::digest(c.path.as_bytes()));
        h.update(c.now.as_ref().map(Sha256::digest).unwrap_or_default());
        h.update([u8::from(c.now.is_some())]);
        h.update(Sha256::digest(&c.after));
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// What importing this file would do here. Changes nothing.
pub fn plan_import(file: &Path, home: &Home) -> Result<ImportPlan, CoreError> {
    let (manifest, prepared) = prepare(file, home)?;
    let text = |b: &[u8]| std::str::from_utf8(b).ok().filter(|t| t.len() <= MAX_SHOWN).map(str::to_string);
    let mut items: Vec<PlanItem> = prepared
        .into_iter()
        .map(|(id, p)| PlanItem {
            fingerprint: fingerprint(&p),
            files: p
                .changes
                .iter()
                .map(|c| {
                    let state = c.state();
                    let show = state == State::Replace || (p.place.kind == Kind::Settings && state == State::New);
                    PlanFile {
                        path: c.path.clone(),
                        state,
                        before: c.now.as_deref().filter(|_| show).and_then(text),
                        after: Some(c.after.as_slice()).filter(|_| show).and_then(text),
                    }
                })
                .collect(),
            id,
            kind: p.place.kind,
            label: p.place.label,
            dir: p.dir,
            problem: p.problem,
        })
        .collect();
    // Shown as one line per thing, to be ticked like the rest.
    let mut listed = |id: String, kind, label: &str, dir: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            let files = lines.into_iter().map(|path| PlanFile { path, state: State::New, before: None, after: None }).collect();
            items.push(PlanItem { id, kind, label: label.into(), dir: dir.into(), files, problem: None, fingerprint: String::new() });
        }
    };
    for (dir, p) in &manifest.plugins {
        listed(format!("{dir}/plugins"), Kind::Plugins, "Plugin list", dir, p.installed.iter().filter(|k| is_plugin_key(k)).cloned().collect());
    }
    let e = &manifest.ezzio;
    let lines = e.accounts.iter().map(|a| a.name.clone()).chain(e.rules.iter().map(|r| r.folder.clone())).collect();
    listed(ACCOUNTS.into(), Kind::Accounts, "Account names, colours and folder rules", "", lines);
    listed(GROUPS.into(), Kind::Groups, "Session groups (names and colours)", "", e.groups.iter().map(|g| g.0.clone()).collect());
    Ok(ImportPlan { made_at: manifest.made_at, home_from: manifest.home, home_to: home.text.clone(), items })
}

/// Imports the picked items, each with the fingerprint its preview had.
/// Everything that gets replaced is copied to a backup folder first.
pub fn apply_import(file: &Path, home: &Home, picked: &[(String, String)], now: DateTime<Utc>) -> Result<Imported, CoreError> {
    let (manifest, prepared) = prepare(file, home)?;
    let mut done = Imported::default();
    let mut changes: Vec<&Change> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    for (id, seen) in picked {
        if id == ACCOUNTS {
            done.ezzio.accounts = manifest.ezzio.accounts.clone();
            done.ezzio.rules = manifest.ezzio.rules.clone();
        } else if id == GROUPS {
            done.ezzio.groups = manifest.ezzio.groups.clone();
        } else if let Some((dir, p)) = id.strip_suffix("/plugins").and_then(|d| manifest.plugins.get_key_value(d)) {
            done.plugin_commands.extend(plugin_commands(dir, p));
            dirs.push(dir.clone());
        } else {
            let item = prepared.get(id).filter(|p| p.problem.is_none() && fingerprint(p) == *seen);
            let Some(item) = item else {
                return Err(CoreError::Invalid("Something changed since the preview, so nothing was imported. Open the setup file again.".into()));
            };
            dirs.push(item.dir.clone());
            changes.extend(item.changes.iter().filter(|c| c.state() != State::Same));
        }
    }
    dirs.sort();
    dirs.dedup();
    done.dirs = dirs;

    let replaced: Vec<&&Change> = changes.iter().filter(|c| c.now.is_some()).collect();
    if !replaced.is_empty() {
        let backup = home.local.join(".claude").join(format!("ezzio-import-backup-{}", now.format("%Y%m%dT%H%M%S%.3fZ")));
        for c in replaced {
            let copy = c.path.split('/').fold(backup.clone(), |p, step| p.join(step));
            fs::create_dir_all(copy.parent().unwrap_or(&backup))?;
            fs::write(copy, c.now.as_deref().unwrap_or_default())?;
        }
        done.backup = Some(backup.to_string_lossy().into_owned());
    }
    for c in changes {
        let write = c.target.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&c.target, &c.after));
        match write {
            Ok(()) => {
                done.written += 1;
                if c.now.is_none() && c.after.starts_with(b"#!") {
                    done.runnable.push(c.target.clone());
                }
            }
            Err(e) => done.failed.push((c.path.clone(), e.to_string())),
        }
    }
    #[cfg(unix)]
    for f in done.runnable.drain(..) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(f, fs::Permissions::from_mode(0o755))?;
    }
    Ok(done)
}

/// The start of a command for another folder than `~/.claude`.
pub fn claude_in(dir: &str) -> String {
    if dir == ".claude" { "claude".into() } else { format!("CLAUDE_CONFIG_DIR=~/{dir} claude") }
}

fn plugin_commands(dir: &str, p: &Plugins) -> Vec<String> {
    let claude = claude_in(dir);
    let safe = |s: &str| !s.starts_with('-') && !s.chars().any(char::is_control);
    let add = p.marketplaces.iter().filter(|(_, from)| safe(from)).map(|(_, from)| format!("{claude} plugin marketplace add {}", shell_quote(from)));
    let install = p.installed.iter().filter(|k| is_plugin_key(k)).map(|k| format!("{claude} plugin install {k}"));
    add.chain(install).collect()
}
