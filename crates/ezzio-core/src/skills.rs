//! The Skills tab (§5.11): which skills an account has, how often each was
//! used, and turning them on or off in that account's `settings.json`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::CoreError;
use crate::hooks::{changed, read_settings, unchanged, InstallPlan};
use crate::index::Index;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillUse {
    pub n: u32,
    pub last: Option<DateTime<Utc>>,
}

/// Uses by the name Claude Code knows the skill by (`plugin:skill` or `skill`).
pub type SkillUses = BTreeMap<String, SkillUse>;

pub fn count_use(uses: &mut SkillUses, name: &str, at: Option<DateTime<Utc>>) {
    let u = uses.entry(name.to_string()).or_default();
    u.n += 1;
    u.last = u.last.max(at);
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// In the account's own `skills/` folder.
    Own,
    /// `key` is the plugin's name in `enabledPlugins` (`name@marketplace`).
    Plugin { plugin: String, key: String },
    /// Skills Claude Code syncs from claude.ai.
    Synced,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skill {
    /// What Claude Code calls it: `plugin:skill`, or the skill's own name.
    pub name: String,
    /// Every name its uses may be recorded under.
    pub aliases: Vec<String>,
    pub description: String,
    pub source: Source,
    pub file: String,
    /// `on`, `name-only`, `user-invocable-only` or `off`.
    pub state: String,
    /// What it adds to each session: `none`, `small`, `medium` or `large`.
    pub size: &'static str,
    pub uses: u32,
    pub last_used: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plugin {
    pub name: String,
    pub key: String,
    pub on: bool,
    pub skills: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SkillList {
    pub skills: Vec<Skill>,
    pub plugins: Vec<Plugin>,
}

/// Where an account's files really are. Windows can't follow links inside
/// WSL, so the app resolves them first.
pub struct Places {
    pub skills: PathBuf,
    pub settings: PathBuf,
    pub plugins: PathBuf,
    /// Skill folders that are links: folder name → where it points.
    pub links: HashMap<String, PathBuf>,
}

impl Places {
    pub fn in_dir(config_dir: &Path) -> Places {
        Places {
            skills: config_dir.join("skills"),
            settings: config_dir.join("settings.json"),
            plugins: config_dir.join("plugins"),
            links: HashMap::new(),
        }
    }
}

/// Skill folders whose `SKILL.md` can't be opened as they are (links, from
/// Windows). The app asks WSL where they point.
pub fn unreadable_folders(skills: &Path) -> Vec<String> {
    let readable = |n: String| (skills.join(&n).join("SKILL.md").is_file(), n);
    in_parallel(folders(skills), readable).into_iter().filter(|(ok, _)| !ok).map(|(_, n)| n).collect()
}

/// Names in a folder, A to Z, without hidden ones. Missing folder: none.
fn folders(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// Every skill of one account. `local` turns a path written by Claude Code
/// (a Linux path, for WSL) into one this program can open.
pub fn list(places: &Places, uses: &SkillUses, local: &dyn Fn(&str) -> PathBuf) -> Result<SkillList, CoreError> {
    let (_, settings) = read_settings(&places.settings)?;
    let overrides = settings.get("skillOverrides").and_then(Value::as_object);
    let enabled = settings.get("enabledPlugins").and_then(Value::as_object);

    // Find every file first, then read them side by side: from Windows each
    // read of a WSL file takes tens of milliseconds.
    let mut found: Vec<Found> = folders(&places.skills)
        .into_iter()
        .map(|folder| {
            let dir = places.links.get(&folder).cloned().unwrap_or_else(|| places.skills.join(&folder));
            Found { file: dir.join("SKILL.md"), fallback: folder, plugin: None, source: Source::Own }
        })
        .collect();
    // skills/synced/<account>/<skill>/SKILL.md
    let synced = places.skills.join("synced");
    for account in folders(&synced) {
        let dir = synced.join(account);
        found.extend(folders(&dir).into_iter().map(|folder| Found {
            file: dir.join(&folder).join("SKILL.md"),
            fallback: folder,
            plugin: None,
            source: Source::Synced,
        }));
    }
    let mut plugins = Vec::new();
    for (plugin, files) in in_parallel(installed_plugins(&places.plugins, enabled, local), |(key, root)| {
        let manifest = fs::read_to_string(root.join(".claude-plugin").join("plugin.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null);
        let name = manifest.get("name").and_then(Value::as_str).unwrap_or_else(|| key.split('@').next().unwrap_or(&key)).to_string();
        let on = enabled.and_then(|e| e.get(&key)).and_then(Value::as_bool).unwrap_or(false);
        (Plugin { name, key, on, skills: 0 }, plugin_files(&root, &manifest))
    }) {
        found.extend(files.into_iter().map(|(file, fallback)| Found {
            file,
            fallback,
            plugin: Some(plugin.name.clone()),
            source: Source::Plugin { plugin: plugin.name.clone(), key: plugin.key.clone() },
        }));
        plugins.push(plugin);
    }

    let mut out = SkillList::default();
    let mut seen = HashSet::new();
    for mut s in in_parallel(found, |f| read_skill(&f.file, &f.fallback, f.plugin.as_deref(), f.source, uses)).into_iter().flatten() {
        match &s.source {
            Source::Own => {
                if let Some(state) = overrides.and_then(|o| o.get(&s.name)).and_then(Value::as_str) {
                    s.state = state.to_string();
                }
            }
            Source::Synced => {
                let alias = format!("anthropic-skills:{}", s.name);
                add_uses(&mut s, &alias, uses);
            }
            Source::Plugin { key, .. } => {
                // A command and a skill of the same name are one entry.
                if !seen.insert(format!("{key} {}", s.name)) {
                    continue;
                }
                if let Some(p) = plugins.iter_mut().find(|p| p.key == *key) {
                    p.skills += 1;
                    if !p.on {
                        s.state = "off".into();
                    }
                }
            }
        }
        out.skills.push(s);
    }
    plugins.retain(|p| p.skills > 0);
    plugins.sort_by(|a, b| a.name.cmp(&b.name));
    out.plugins = plugins;
    out.skills.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

struct Found {
    file: PathBuf,
    fallback: String,
    plugin: Option<String>,
    source: Source,
}

/// Runs `f` on every item with a few threads; results keep the items' order.
pub(crate) fn in_parallel<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    const THREADS: usize = 16;
    let n = items.len();
    let queue = Mutex::new(items.into_iter().enumerate());
    let done: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(n));
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(n) {
            scope.spawn(|| loop {
                let Some((i, item)) = queue.lock().ok().and_then(|mut q| q.next()) else { break };
                let r = f(item);
                if let Ok(mut d) = done.lock() {
                    d.push((i, r));
                }
            });
        }
    });
    let mut out = done.into_inner().unwrap_or_default();
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// Plugins of the whole account: installed for the user, or turned on in its
/// settings. Plugins installed only inside one project are left out.
fn installed_plugins(plugins: &Path, enabled: Option<&Map<String, Value>>, local: &dyn Fn(&str) -> PathBuf) -> Vec<(String, PathBuf)> {
    let Some(file) = fs::read_to_string(plugins.join("installed_plugins.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return Vec::new();
    };
    let Some(all) = file.get("plugins").and_then(Value::as_object) else { return Vec::new() };
    let mut out = Vec::new();
    for (key, installs) in all {
        let Some(installs) = installs.as_array() else { continue };
        let user = installs.iter().find(|i| i.get("scope").and_then(Value::as_str) == Some("user"));
        let chosen = user.or_else(|| installs.first().filter(|_| enabled.is_some_and(|e| e.contains_key(key))));
        if let Some(path) = chosen.and_then(|i| i.get("installPath")).and_then(Value::as_str) {
            out.push((key.clone(), local(path)));
        }
    }
    out
}

/// A plugin's skill files with their fallback names: `skills/*/SKILL.md`, the
/// folders its manifest adds, and its commands (Claude Code treats those as
/// skills too).
fn plugin_files(root: &Path, manifest: &Value) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut add_dir = |dir: PathBuf| {
        if dir.join("SKILL.md").is_file() {
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push((dir.join("SKILL.md"), name));
            return;
        }
        for n in folders(&dir) {
            out.push((dir.join(&n).join("SKILL.md"), n));
        }
    };
    add_dir(root.join("skills"));
    let extra: Vec<&str> = match manifest.get("skills") {
        Some(Value::String(s)) => vec![s],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    for e in extra {
        // "./.claude/skills/x", always inside the plugin.
        let parts: Vec<&str> = e.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
        if !parts.contains(&"..") {
            add_dir(parts.iter().fold(root.to_path_buf(), |d, p| d.join(p)));
        }
    }
    let commands = root.join("commands");
    for n in folders(&commands) {
        if let Some(stem) = n.strip_suffix(".md") {
            out.push((commands.join(&n), stem.to_string()));
        }
    }
    out
}

fn read_skill(file: &Path, fallback: &str, plugin: Option<&str>, source: Source, uses: &SkillUses) -> Option<Skill> {
    let text = String::from_utf8_lossy(&fs::read(file).ok()?).into_owned();
    let fm = front_matter(&text);
    let get = |k: &str| fm.get(k).map(String::as_str).unwrap_or("");
    let own = Some(get("name")).filter(|n| !n.is_empty()).unwrap_or(fallback);
    let full = |n: &str| plugin.map_or_else(|| n.to_string(), |p| format!("{p}:{n}"));
    let listed = get("description").chars().count() + get("when_to_use").chars().count();
    let mut s = Skill {
        name: full(own),
        aliases: Vec::new(),
        description: get("description").to_string(),
        source,
        file: file.to_string_lossy().into_owned(),
        state: "on".into(),
        size: match listed {
            _ if get("disable-model-invocation") == "true" => "none",
            0..=299 => "small",
            300..=799 => "medium",
            _ => "large",
        },
        uses: 0,
        last_used: None,
    };
    let name = s.name.clone();
    add_uses(&mut s, &name, uses);
    add_uses(&mut s, &full(fallback), uses);
    Some(s)
}

fn add_uses(s: &mut Skill, alias: &str, uses: &SkillUses) {
    if s.aliases.iter().any(|a| a == alias) {
        return;
    }
    s.aliases.push(alias.to_string());
    if let Some(u) = uses.get(alias) {
        s.uses += u.n;
        s.last_used = s.last_used.max(u.last);
    }
}

/// The top-level text fields between the first two `---` lines. Enough YAML
/// for skill files: plain, quoted, folded (`>`) and literal (`|`) values.
pub fn front_matter(text: &str) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return out;
    }
    let mut key: Option<String> = None;
    let mut parts: Vec<String> = Vec::new();
    let mut finish = |key: &mut Option<String>, parts: &mut Vec<String>| {
        if let Some(k) = key.take() {
            let joined = parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            out.insert(k, unquote(&joined));
        }
        parts.clear();
    };
    for line in lines {
        if line.trim_end() == "---" {
            break;
        }
        let top = !line.starts_with([' ', '\t', '-', '#']);
        match line.split_once(':').filter(|_| top) {
            Some((k, v)) => {
                finish(&mut key, &mut parts);
                key = Some(k.trim().to_string());
                let v = v.trim();
                if !matches!(v, ">" | "|" | ">-" | "|-" | ">+" | "|+") {
                    parts.push(v.to_string());
                }
            }
            None => parts.push(line.trim().to_string()),
        }
    }
    finish(&mut key, &mut parts);
    out
}

fn unquote(s: &str) -> String {
    if let Some(inner) = s.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return inner.replace("\\\"", "\"").replace("\\n", " ").replace("\\\\", "\\");
    }
    if let Some(inner) = s.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    s.to_string()
}

/// What a switch changes. Claude Code can't turn off one skill of a plugin
/// (`skillOverrides` doesn't apply to them), only the whole plugin.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", content = "key", rename_all = "lowercase")]
pub enum Switch {
    Skill(String),
    Plugin(String),
}

/// The change to `settings.json` that turns a skill or a plugin on or off.
/// Nothing is written: see [`crate::hooks::apply_approved`].
pub fn plan_switch(settings_path: &Path, what: &Switch, on: bool) -> Result<InstallPlan, CoreError> {
    let (before, mut root) = read_settings(settings_path)?;
    let (section, key, value) = match what {
        // A skill that isn't listed is on, so turning it on removes it.
        Switch::Skill(name) => ("skillOverrides", name, if on { None } else { Some(Value::from("off")) }),
        Switch::Plugin(key) => ("enabledPlugins", key, Some(Value::from(on))),
    };
    let mut map = match root.get(section) {
        None => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Err(CoreError::InvalidSettings(format!("\"{section}\" is not an object"))),
    };
    if map.get(key) == value.as_ref() {
        return Ok(unchanged(settings_path, before, true));
    }
    match value {
        Some(v) => {
            map.insert(key.clone(), v);
        }
        None => {
            map.shift_remove(key);
        }
    }
    if map.is_empty() {
        root.shift_remove(section);
    } else {
        root.insert(section.into(), Value::Object(map));
    }
    Ok(changed(settings_path, before, &root))
}

/// Uses of every skill in the sessions of one Claude Code folder.
pub fn uses_in(index: &Index, config_dir: &str) -> Result<SkillUses, CoreError> {
    let mut out = SkillUses::new();
    for s in index.list()?.into_iter().filter(|s| s.config_dir == config_dir) {
        for (name, u) in session_uses(s.skill_uses, &s.skills_used, s.last_activity) {
            let total = out.entry(name).or_default();
            total.n += u.n;
            total.last = total.last.max(u.last);
        }
    }
    Ok(out)
}

/// Sessions of one Claude Code folder that used a skill, latest use first.
pub fn sessions_using(index: &Index, config_dir: &str, aliases: &[String]) -> Result<Vec<(String, Option<DateTime<Utc>>)>, CoreError> {
    let mut out = Vec::new();
    for s in index.list()?.into_iter().filter(|s| s.config_dir == config_dir) {
        let uses = session_uses(s.skill_uses, &s.skills_used, s.last_activity);
        let hits: Vec<&SkillUse> = aliases.iter().filter_map(|a| uses.get(a)).collect();
        if !hits.is_empty() {
            out.push((s.id, hits.iter().filter_map(|u| u.last).max()));
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(out)
}

/// Sessions read only from Ezzio's saved copy were indexed before uses were
/// counted: each skill they used counts once.
fn session_uses(uses: SkillUses, used: &[String], last: Option<DateTime<Utc>>) -> SkillUses {
    if !uses.is_empty() {
        return uses;
    }
    used.iter().map(|n| (n.clone(), SkillUse { n: 1, last })).collect()
}
