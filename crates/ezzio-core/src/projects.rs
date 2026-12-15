//! Projects & git (spec §5.12): what git says about each folder where Claude
//! Code ran, and which git account each repo uses, worked out offline.
//!
//! Git facts come from [`PROBE`], one `sh` run per place (a WSL distro, or
//! native) with the folders as arguments; this module parses what it prints.

use serde::Serialize;
use std::collections::HashMap;

/// Run through [`stdin_script`], folders as arguments. Never takes git's
/// optional locks, so it doesn't get in the way of a commit. Prints, for each
/// folder, a block starting
/// `@<folder>`, then
/// `H <home>`, the lines of `~/.ssh/config` as `S <line>`, and from `gh`'s
/// `hosts.yml` only host and `user:` lines as `G <line>` (never a token).
pub const PROBE: &str = r#"export GIT_OPTIONAL_LOCKS=0
for d in "$@"; do
printf '@%s\n' "$d"
if [ ! -d "$d" ]; then echo 'exists 0'; continue; fi
echo 'exists 1'
top=$(git -C "$d" rev-parse --show-toplevel 2>/dev/null)
r=$d
if [ -n "$top" ]; then
r=$top
printf 'top %s\n' "$top"
u=$(git -C "$top" remote get-url origin 2>/dev/null)
if [ -z "$u" ]; then f=$(git -C "$top" remote 2>/dev/null | head -n 1); [ -n "$f" ] && u=$(git -C "$top" remote get-url "$f" 2>/dev/null); fi
[ -n "$u" ] && printf 'url %s\n' "$u"
e=$(git -C "$top" config user.email 2>/dev/null); [ -n "$e" ] && printf 'email %s\n' "$e"
c=$(git -C "$top" rev-list --count HEAD 2>/dev/null) && printf 'commits %s\n' "$c"
st=$(git -C "$top" status --porcelain=v2 --branch 2>/dev/null)
printf '%s\n' "$st" | grep '^# branch\.'
printf 'changed %s\n' "$(printf '%s\n' "$st" | grep -c '^[12u?] ')"
fi
a=0; [ -f "$r/AGENTS.md" ] && a=1
b=0; grep -qsE '^[[:space:]]*@(\./)?AGENTS\.md' "$r/CLAUDE.md" && b=1
v=0; for s in "$r"/.claude/skills/verify-*; do [ -f "$s/SKILL.md" ] && [ -d "$s/features" ] && v=1; done
k=0; [ -f "$r/scripts/check" ] && k=1
g=0; if [ -n "$top" ] && git -C "$r" check-ignore -q --no-index .env && git -C "$r" check-ignore -q --no-index .audit/x && git -C "$r" check-ignore -q --no-index .claude/settings.local.json; then g=1; fi
printf 'ai %s%s%s%s%s\n' $a $b $v $k $g
done
printf 'H %s\n' "$HOME"
if [ -f "$HOME/.ssh/config" ]; then
sed 's/^/S /' "$HOME/.ssh/config"
grep -iE '^[[:space:]]*Include[[:space:]]' "$HOME/.ssh/config" | while read -r _ pats; do
for pat in $pats; do
case $pat in "~"*) pat="$HOME${pat#\~}" ;; /*) ;; *) pat="$HOME/.ssh/$pat" ;; esac
for f in $pat; do [ -f "$f" ] && sed 's/^/S /' "$f"; done
done
done
fi
for g in "${GH_CONFIG_DIR:+$GH_CONFIG_DIR/hosts.yml}" "$HOME/.config/gh/hosts.yml" "${APPDATA:+$APPDATA/GitHub CLI/hosts.yml}"; do
if [ -n "$g" ] && [ -f "$g" ]; then grep -E '^[^[:space:]#]|^[[:space:]]+user:' "$g" | grep -v token | sed 's/^/G /'; break; fi
done
true
"#;

/// `script` with its arguments read from stdin, one per line, into `$1`, `$2`…
/// Folders go this way, not on the command line: Git for Windows' `sh.exe`
/// treats `'` in an argument as a quote.
pub fn stdin_script(script: &str) -> String {
    format!("set --\nwhile IFS= read -r a; do set -- \"$@\" \"$a\"; done\n{script}")
}

/// Open PR counts through `gh`: arguments are `host/owner/repo`; prints
/// `<arg>\t<count>`, or `?` when gh can't tell. Prints nothing without gh.
pub const PRS: &str = r#"command -v gh >/dev/null 2>&1 || exit 0
for r in "$@"; do
n=$(GH_PROMPT_DISABLED=1 gh pr list -R "$r" --state open --limit 100 --json number --jq length 2>/dev/null)
if [ -n "$n" ]; then printf '%s\t%s\n' "$r" "$n"; else printf '%s\t?\n' "$r"; fi
done
"#;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Probe {
    pub dir: String,
    pub exists: bool,
    pub top: Option<String>,
    pub url: Option<String>,
    pub email: Option<String>,
    pub branch: Option<String>,
    pub upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    pub changed: u32,
    pub commits: Option<u32>,
    /// AGENTS.md · CLAUDE.md imports it · verify skill · scripts/check · .gitignore.
    pub ai: [bool; 5],
}

/// What one probe run found in one place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaceFacts {
    pub probes: Vec<Probe>,
    pub home: Option<String>,
    pub ssh: Vec<SshHost>,
    /// `gh` logins: (host, user).
    pub gh: Vec<(String, String)>,
}

pub fn parse_probe(out: &str) -> PlaceFacts {
    let mut f = PlaceFacts::default();
    let (mut ssh, mut gh) = (Vec::new(), Vec::new());
    let mut oid: Option<String> = None;
    for line in out.lines() {
        if let Some(d) = line.strip_prefix('@') {
            f.probes.push(Probe { dir: d.to_string(), ..Default::default() });
            oid = None;
            continue;
        }
        if let Some(h) = line.strip_prefix("H ") {
            f.home = Some(h.to_string());
            continue;
        }
        if let Some(s) = line.strip_prefix("S ").or(if line == "S" { Some("") } else { None }) {
            ssh.push(s.to_string());
            continue;
        }
        if let Some(g) = line.strip_prefix("G ") {
            gh.push(g.to_string());
            continue;
        }
        let Some(p) = f.probes.last_mut() else { continue };
        let (key, val) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "exists" => p.exists = val == "1",
            "top" => p.top = Some(val.to_string()),
            "url" => p.url = Some(without_password(val)),
            "email" => p.email = Some(val.to_string()),
            "commits" => p.commits = val.trim().parse().ok(),
            "changed" => p.changed = val.trim().parse().unwrap_or(0),
            "ai" => {
                for (i, c) in val.chars().take(5).enumerate() {
                    p.ai[i] = c == '1';
                }
            }
            "#" => {
                let (k, v) = val.split_once(' ').unwrap_or((val, ""));
                match k {
                    "branch.oid" => oid = Some(v.to_string()),
                    "branch.head" if v == "(detached)" => {
                        p.branch = oid.as_ref().filter(|o| o.len() >= 7 && *o != "(initial)").map(|o| o[..7].to_string())
                    }
                    "branch.head" => p.branch = Some(v.to_string()),
                    "branch.upstream" => p.upstream = true,
                    "branch.ab" => {
                        for n in v.split_whitespace() {
                            if let Some(a) = n.strip_prefix('+') {
                                p.ahead = a.parse().unwrap_or(0);
                            } else if let Some(b) = n.strip_prefix('-') {
                                p.behind = b.parse().unwrap_or(0);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    f.ssh = parse_ssh_config(&ssh);
    f.gh = parse_gh_hosts(&gh);
    f
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SshHost {
    pub alias: String,
    pub hostname: Option<String>,
    pub port: Option<u16>,
    pub identity: Option<String>,
}

/// `Host` entries with exact names (patterns with `*`, `?` or `!` are skipped).
/// As in ssh, the first value of each setting wins.
pub fn parse_ssh_config(lines: &[String]) -> Vec<SshHost> {
    let mut out: Vec<SshHost> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, rest) = match line.find(|c: char| c.is_whitespace() || c == '=') {
            Some(i) => (&line[..i], line[i..].trim_start_matches(|c: char| c.is_whitespace() || c == '=')),
            None => (line, ""),
        };
        let value = rest.trim().trim_matches('"').to_string();
        match key.to_ascii_lowercase().as_str() {
            "host" => {
                current.clear();
                for name in rest.split_whitespace() {
                    if name.contains(['*', '?', '!']) {
                        continue;
                    }
                    out.push(SshHost { alias: name.to_string(), hostname: None, port: None, identity: None });
                    current.push(out.len() - 1);
                }
            }
            "match" => current.clear(),
            "hostname" => current.iter().for_each(|&i| { out[i].hostname.get_or_insert(value.clone()); }),
            "port" => current.iter().for_each(|&i| { if out[i].port.is_none() { out[i].port = value.parse().ok(); } }),
            "identityfile" => current.iter().for_each(|&i| { out[i].identity.get_or_insert(value.clone()); }),
            _ => {}
        }
    }
    out
}

/// (host, user) pairs from `gh`'s `hosts.yml` lines: a host is a line with no
/// indent ending in `:`, its user the next indented `user:` line.
pub fn parse_gh_hosts(lines: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut host: Option<String> = None;
    for line in lines {
        if line.contains("token") {
            continue;
        }
        if !line.starts_with([' ', '\t']) {
            host = line.trim().strip_suffix(':').map(|h| h.trim().to_string());
        } else if let (Some(h), Some(u)) = (&host, line.trim().strip_prefix("user:")) {
            let u = u.trim().trim_matches(['"', '\'']);
            if !u.is_empty() && !out.iter().any(|(oh, _)| oh == h) {
                out.push((h.clone(), u.to_string()));
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HostKind {
    GitHub,
    GitLab,
    Bitbucket,
    BitbucketServer,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RemoteInfo {
    pub kind: HostKind,
    pub hostname: String,
    /// `owner/repo` (more parts for GitLab groups), no `.git`.
    pub path: String,
    pub account_key: String,
    pub account_name: String,
    /// How the account was worked out, in a sentence.
    pub how: String,
    pub web_url: Option<String>,
    /// `host/owner/repo` for `gh pr list -R`, GitHub only.
    pub pr_repo: Option<String>,
}

/// Host, account and web page of a remote URL. None for a local path.
pub fn classify(url: &str, ssh: &[SshHost], gh: &[(String, String)]) -> Option<RemoteInfo> {
    let url = url.trim();
    let (is_ssh, host, port, path) = split_url(url)?;
    let alias = is_ssh.then(|| ssh.iter().find(|h| h.alias == host)).flatten();
    let hostname = alias.and_then(|a| a.hostname.clone()).unwrap_or_else(|| host.clone());
    let port = port.or(alias.and_then(|a| a.port));
    let lower = hostname.to_ascii_lowercase();
    let kind = if lower.contains("github") {
        HostKind::GitHub
    } else if lower.contains("gitlab") {
        HostKind::GitLab
    } else if lower == "bitbucket.org" {
        HostKind::Bitbucket
    } else if port == Some(7999) || path.starts_with("scm/") || lower.contains("bitbucket") {
        HostKind::BitbucketServer
    } else {
        HostKind::Other
    };
    let gh_user = gh.iter().find(|(h, _)| h.eq_ignore_ascii_case(&hostname)).map(|(_, u)| u.clone());
    let (account_key, account_name, how) = match alias.filter(|a| a.alias != hostname) {
        Some(a) => {
            let key = a.identity.as_deref().map(|k| format!(", key {}", k.rsplit(['/', '\\']).next().unwrap_or(k))).unwrap_or_default();
            (format!("ssh:{}", a.alias), a.alias.clone(), format!("Uses SSH alias {}{key}.", a.alias))
        }
        None if is_ssh => (
            format!("default:{lower}"),
            gh_user.clone().unwrap_or_else(|| "default key".into()),
            match &gh_user {
                Some(u) => format!("Uses the default {hostname} SSH key. gh is signed in there as {u}."),
                None => format!("Uses the default {hostname} SSH key."),
            },
        ),
        None => (
            format!("default:{lower}"),
            gh_user.clone().unwrap_or_else(|| "HTTPS login".into()),
            match &gh_user {
                Some(u) => format!("Signs in over HTTPS with the gh login {u}."),
                None => "Signs in over HTTPS with your git credential helper.".into(),
            },
        ),
    };
    // A web remote's page is on the same scheme and port; an SSH one's on https.
    let site = match url.split_once("://") {
        Some((scheme @ ("http" | "https"), _)) => match port {
            Some(p) => format!("{scheme}://{hostname}:{p}"),
            None => format!("{scheme}://{hostname}"),
        },
        _ => format!("https://{hostname}"),
    };
    let web_url = match kind {
        HostKind::BitbucketServer => {
            let p = path.strip_prefix("scm/").unwrap_or(&path);
            p.split_once('/').map(|(proj, repo)| format!("{site}/projects/{}/repos/{repo}", proj.to_ascii_uppercase()))
        }
        _ => Some(format!("{site}/{path}")),
    };
    let pr_repo = (kind == HostKind::GitHub).then(|| format!("{lower}/{path}"));
    Some(RemoteInfo { kind, hostname, path, account_key, account_name, how, web_url, pr_repo })
}

/// A remote URL without a password or token: `https://user:secret@h/x` gives
/// `https://h/x`. A user name alone is kept.
pub fn without_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let (auth, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    match auth.rsplit_once('@') {
        Some((cred, host)) if cred.contains(':') => {
            let slash = if rest.contains('/') { "/" } else { "" };
            format!("{scheme}://{host}{slash}{path}")
        }
        _ => url.to_string(),
    }
}

/// (ssh?, host, port, path) of a remote URL; None for local paths.
fn split_url(url: &str) -> Option<(bool, String, Option<u16>, String)> {
    let clean = |p: &str| {
        let p = p.trim_matches('/');
        p.strip_suffix(".git").unwrap_or(p).to_string()
    };
    if let Some((scheme, rest)) = url.split_once("://") {
        let is_ssh = match scheme {
            "ssh" | "git+ssh" | "ssh+git" => true,
            "https" | "http" | "git" => false,
            _ => return None,
        };
        let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
        let hostport = auth.rsplit('@').next().unwrap_or(auth);
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().ok()),
            None => (hostport, None),
        };
        if host.is_empty() || path.is_empty() {
            return None;
        }
        return Some((is_ssh, host.to_string(), port, clean(path)));
    }
    // scp-like: [user@]host:path, with no '/' before the ':'.
    let (before, path) = url.split_once(':')?;
    if before.contains('/') || before.contains('\\') || path.is_empty() {
        return None;
    }
    let host = before.rsplit('@').next().unwrap_or(before);
    if host.len() < 2 {
        return None; // a drive letter: C:\x
    }
    Some((true, host.to_string(), None, clean(path)))
}

/// Whether an address is at a free-mail provider (so personal, not work).
pub fn email_is_personal(email: &str) -> bool {
    const FREE: &[&str] = &[
        "gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "msn.com", "icloud.com", "me.com",
        "mac.com", "proton.me", "protonmail.com", "pm.me", "aol.com", "yandex.com", "mail.com", "zoho.com",
    ];
    let domain = email.rsplit('@').next().unwrap_or("").trim().to_ascii_lowercase();
    FREE.contains(&domain.as_str())
        || domain.starts_with("yahoo.")
        || domain.starts_with("gmx.")
        || domain.ends_with("noreply.github.com")
}

/// Output of [`PRS`]: repo → open count, None when unknown.
pub fn parse_prs(out: &str) -> HashMap<String, Option<u32>> {
    out.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(r, n)| (r.to_string(), n.trim().parse().ok()))
        .collect()
}

// ---- One list of projects from folders and probes ----

use crate::error::CoreError;
use crate::index::Index;
use rusqlite::params;
use std::collections::HashSet;
use std::path::Path;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS git_labels (key TEXT PRIMARY KEY, label TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS project_email_ok (path TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS made_projects (path TEXT PRIMARY KEY, config_dir TEXT NOT NULL, created_at TEXT NOT NULL);
";

/// A folder where Claude Code ran, with its newest session's config dir.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Folder {
    pub cwd: String,
    pub config_dir: String,
    pub last: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Project {
    /// The repo's top folder, or the folder itself outside git.
    pub path: String,
    pub name: String,
    /// The session folders it stands for, newest first.
    pub folders: Vec<String>,
    pub config_dir: String,
    /// The WSL distro, or `native`.
    pub place: String,
    pub last: Option<String>,
    /// Whether git facts are in yet.
    pub probed: bool,
    pub exists: bool,
    pub git: bool,
    pub url: Option<String>,
    pub remote: Option<RemoteInfo>,
    pub branch: Option<String>,
    pub upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    pub changed: u32,
    pub commits: Option<u32>,
    pub email: Option<String>,
    pub email_personal: Option<bool>,
    /// The account's label: `personal` or `work`.
    pub label: Option<String>,
    /// `work-personal`: a Work repo commits with a personal email; or `personal-work`.
    pub mismatch: Option<String>,
    pub suggest_email: Option<String>,
    pub ai: [bool; 5],
    pub made: bool,
    pub prs: Option<u32>,
    /// Why `prs` is unknown, when it is.
    pub prs_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GitAccount {
    pub key: String,
    pub kind: HostKind,
    pub name: String,
    /// `ssh alias github-personal`, `default key · gh login`, …
    pub via: String,
    pub label: Option<String>,
}

pub struct Inputs<'a> {
    pub folders: &'a [Folder],
    /// Probe results by place.
    pub facts: &'a HashMap<String, PlaceFacts>,
    pub prs: &'a HashMap<String, Option<u32>>,
    pub labels: &'a HashMap<String, String>,
    pub email_ok: &'a HashSet<String>,
    pub made: &'a HashSet<String>,
}

/// The WSL distro a config dir lives in, or `native`.
pub fn place_of(config_dir: &str) -> String {
    crate::trash::wsl_distro(Path::new(config_dir)).unwrap_or_else(|| "native".into())
}

fn last_part(p: &str) -> String {
    p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(p).to_string()
}

fn host_label(k: HostKind) -> &'static str {
    match k {
        HostKind::GitHub => "GitHub",
        HostKind::GitLab => "GitLab",
        HostKind::Bitbucket => "Bitbucket",
        HostKind::BitbucketServer => "Bitbucket Server",
        HostKind::Other => "this host",
    }
}

pub fn assemble(i: &Inputs) -> (Vec<Project>, Vec<GitAccount>) {
    let mut out: Vec<Project> = Vec::new();
    for f in i.folders {
        let place = place_of(&f.config_dir);
        let facts = i.facts.get(&place);
        let probe = facts.and_then(|x| x.probes.iter().find(|p| p.dir == f.cwd));
        // Git for Windows says C:/x; sessions and Ezzio say C:\x.
        let top = probe.and_then(|p| p.top.clone()).map(|t| if place == "native" { t.replace('/', "\\") } else { t });
        let path = top.unwrap_or_else(|| f.cwd.clone());
        if let Some(p) = out.iter_mut().find(|p| p.path == path && p.place == place) {
            p.folders.push(f.cwd.clone());
            continue;
        }
        let remote = probe.and_then(|p| p.url.as_deref()).and_then(|u| classify(u, &facts.unwrap().ssh, &facts.unwrap().gh));
        let label = remote.as_ref().and_then(|r| i.labels.get(&r.account_key).cloned());
        let email = probe.and_then(|p| p.email.clone());
        let (prs, prs_note) = match &remote {
            None => (None, None),
            Some(r) => match &r.pr_repo {
                None => (None, Some(format!("unknown (connect {} to see)", host_label(r.kind)))),
                Some(repo) => match i.prs.get(repo) {
                    Some(Some(n)) => (Some(*n), None),
                    Some(None) => (None, Some("unknown (gh can't see this repo)".into())),
                    None if facts.is_some_and(|x| !x.gh.iter().any(|(h, _)| h.eq_ignore_ascii_case(&r.hostname))) => {
                        (None, Some("unknown (sign in with gh to see)".into()))
                    }
                    None => (None, Some("checking…".into())),
                },
            },
        };
        let p = probe.cloned().unwrap_or_default();
        out.push(Project {
            name: last_part(&path),
            made: i.made.contains(&path),
            folders: vec![f.cwd.clone()],
            config_dir: f.config_dir.clone(),
            place,
            last: f.last.clone(),
            probed: probe.is_some(),
            exists: probe.is_none_or(|p| p.exists),
            git: p.top.is_some(),
            url: p.url.clone(),
            remote,
            branch: p.branch.clone(),
            upstream: p.upstream,
            ahead: p.ahead,
            behind: p.behind,
            changed: p.changed,
            commits: p.commits,
            email_personal: email.as_deref().map(email_is_personal),
            email,
            label,
            mismatch: None,
            suggest_email: None,
            ai: p.ai,
            prs,
            prs_note,
            path,
        });
    }
    // The email check, once every project's label and email are known.
    for n in 0..out.len() {
        let p = &out[n];
        let (Some(label), Some(personal)) = (p.label.as_deref(), p.email_personal) else { continue };
        let mismatch = match (label, personal) {
            ("work", true) => "work-personal",
            ("personal", false) => "personal-work",
            _ => continue,
        };
        if i.email_ok.contains(&p.path) {
            continue;
        }
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for o in &out {
            if o.label.as_deref() == Some(label) && o.email_personal == Some(!personal) {
                *counts.entry(o.email.as_deref().unwrap_or("")).or_default() += 1;
            }
        }
        let best = counts.into_iter().filter(|(e, _)| !e.is_empty()).max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|(e, _)| e.to_string());
        out[n].mismatch = Some(mismatch.into());
        out[n].suggest_email = best;
    }
    (out, accounts(i))
}

/// Git accounts: SSH aliases for git hosts, gh logins, and every account a
/// remote uses.
fn accounts(i: &Inputs) -> Vec<GitAccount> {
    let mut out: Vec<GitAccount> = Vec::new();
    let mut add = |a: GitAccount| match out.iter_mut().find(|x| x.key == a.key) {
        Some(x) => {
            for part in a.via.split(" · ") {
                if !x.via.split(" · ").any(|v| v == part) {
                    x.via = format!("{} · {part}", x.via);
                }
            }
        }
        None => out.push(a),
    };
    let mut facts: Vec<(&String, &PlaceFacts)> = i.facts.iter().collect();
    facts.sort_by(|a, b| a.0.cmp(b.0));
    let mut used: HashSet<String> = HashSet::new();
    for (_, f) in &facts {
        for p in &f.probes {
            if let Some(r) = p.url.as_deref().and_then(|u| classify(u, &f.ssh, &f.gh)) {
                used.insert(r.account_key.clone());
                let via = if r.account_key.starts_with("ssh:") {
                    format!("ssh alias {}", r.account_name)
                } else if r.how.contains("SSH key") {
                    "default key".to_string()
                } else {
                    "HTTPS".to_string()
                };
                add(GitAccount { label: i.labels.get(&r.account_key).cloned(), key: r.account_key, kind: r.kind, name: r.account_name, via });
            }
        }
        for h in &f.ssh {
            let Some(r) = classify(&format!("git@{}:x/y", h.alias), &f.ssh, &f.gh) else { continue };
            let git_host = r.kind != HostKind::Other;
            if !r.account_key.starts_with("ssh:") || !(git_host || used.contains(&r.account_key)) {
                continue;
            }
            add(GitAccount { label: i.labels.get(&r.account_key).cloned(), key: r.account_key, kind: r.kind, name: r.account_name.clone(), via: format!("ssh alias {}", r.account_name) });
        }
        for (host, user) in &f.gh {
            let key = format!("default:{}", host.to_ascii_lowercase());
            let kind = classify(&format!("https://{host}/x/y"), &[], &[]).map(|r| r.kind).unwrap_or(HostKind::Other);
            add(GitAccount { label: i.labels.get(&key).cloned(), key, kind, name: user.clone(), via: "gh login".into() });
        }
    }
    out.sort_by(|a, b| (a.kind as u8, &a.name).cmp(&(b.kind as u8, &b.name)));
    out
}

// ---- New project folders ----

/// One folder level: letters, digits, `.`, `_`, `-`; not `.` or `..`; at most
/// 100; not a name Windows keeps for devices (`con`, `nul`, `com1`…) and not
/// ending in `.`.
pub fn valid_project_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&base.as_str())
        || ((base.starts_with("com") || base.starts_with("lpt")) && base.len() == 4 && base.as_bytes()[3].is_ascii_digit() && base.as_bytes()[3] != b'0');
    !name.is_empty()
        && name.len() <= 100
        && !name.ends_with('.')
        && !device
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn check_new(parent: &Path, name: &str) -> Result<(), CoreError> {
    if !valid_project_name(name) {
        return Err(CoreError::Invalid("Use letters, numbers, dots, dashes or underscores for the name.".into()));
    }
    if !parent.is_dir() {
        return Err(CoreError::Invalid(format!("That folder doesn't exist: {}", parent.display())));
    }
    Ok(())
}

fn candidate(name: &str, n: u32) -> String {
    if n == 1 { name.to_string() } else { format!("{name}-{n}") }
}

/// The name a new folder would get: `name`, else `name-2`, `name-3`, …
pub fn next_free_name(parent: &Path, name: &str) -> Result<String, CoreError> {
    check_new(parent, name)?;
    (1..1000).map(|n| candidate(name, n)).find(|c| !parent.join(c).exists()).ok_or_else(|| CoreError::Invalid("No free name left.".into()))
}

/// Creates a new, empty folder in `parent` and returns the name it got. Never
/// reuses an existing folder.
pub fn create_project_dir(parent: &Path, name: &str) -> Result<String, CoreError> {
    check_new(parent, name)?;
    for n in 1..1000 {
        let c = candidate(name, n);
        match std::fs::create_dir(parent.join(&c)) {
            Ok(()) => return Ok(c),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(CoreError::Invalid("No free name left.".into()))
}

// ---- Stored choices ----

fn is_temp(cwd: &str) -> bool {
    let l = cwd.to_ascii_lowercase();
    l == "/tmp" || l.starts_with("/tmp/") || l.contains(r"\temp\") || l.ends_with(r"\temp")
}

impl Index {
    /// Each folder where Claude Code ran, once, newest first, with the config
    /// dir of its newest session. Temp folders are left out.
    pub fn project_folders(&self) -> Result<Vec<Folder>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT cwd, config_dir, last_activity FROM sessions
             WHERE cwd IS NOT NULL AND cwd != ''
             ORDER BY COALESCE(last_activity, started_at, '') DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok(Folder { cwd: r.get(0)?, config_dir: r.get(1)?, last: r.get(2)? }))?;
        let mut out: Vec<Folder> = Vec::new();
        for f in rows {
            let f = f?;
            if !is_temp(&f.cwd) && !out.iter().any(|o| o.cwd == f.cwd) {
                out.push(f);
            }
        }
        Ok(out)
    }

    pub fn git_labels(&self) -> Result<HashMap<String, String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT key, label FROM git_labels")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// `personal`, `work`, or None to clear.
    pub fn set_git_label(&self, key: &str, label: Option<&str>) -> Result<(), CoreError> {
        match label {
            None => self.conn.execute("DELETE FROM git_labels WHERE key = ?1", params![key])?,
            Some(l @ ("personal" | "work")) => self.conn.execute(
                "INSERT INTO git_labels (key, label) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET label = excluded.label",
                params![key, l],
            )?,
            Some(other) => return Err(CoreError::Invalid(format!("Not a label: {other}"))),
        };
        Ok(())
    }

    pub fn set_email_ok(&self, path: &str) -> Result<(), CoreError> {
        self.conn.execute("INSERT OR IGNORE INTO project_email_ok (path) VALUES (?1)", params![path])?;
        Ok(())
    }

    pub fn email_ok(&self) -> Result<HashSet<String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT path FROM project_email_ok")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_made_project(&self, path: &str, config_dir: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO made_projects (path, config_dir, created_at) VALUES (?1, ?2, ?3)",
            params![path, config_dir, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn made_projects(&self) -> Result<HashSet<String>, CoreError> {
        let mut stmt = self.conn.prepare("SELECT path FROM made_projects")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

// ---- Part 2: Connect to (spec 2026-12-15-ezzio-projects-part2-design.md) ----

/// Files a first commit would hold (args: folder), each ended by a NUL so
/// names git would escape come out as they are. Changes nothing: in a folder
/// that isn't a repo, it reads through a throwaway git dir.
pub const FIRST_FILES: &str = r#"cd "$1" || exit 1
if git rev-parse --git-dir >/dev/null 2>&1; then
git ls-files -z --cached --others --exclude-standard
else
t=$(mktemp -d) || exit 1
git init -q --bare "$t" && git --git-dir="$t" --work-tree=. ls-files -z --others --exclude-standard
r=$?
rm -rf "$t"
exit $r
fi
"#;

/// Files that must not go into a commit: `.env` files (not examples), keys.
pub fn secret_files(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|f| {
            let base = f.rsplit(['/', '\\']).next().unwrap_or(f).to_ascii_lowercase();
            let env = base == ".env"
                || (base.starts_with(".env.") && ![".env.example", ".env.sample", ".env.template"].contains(&base.as_str()));
            let key = (base.ends_with(".pem") || base.ends_with(".key"))
                || (["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"].iter().any(|k| base.starts_with(k)) && !base.ends_with(".pub"));
            env || key
        })
        .cloned()
        .collect()
}

/// One step of "Connect to". Each runs as its own script, folder first.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Init,
    FirstCommit,
    GhCreate { name: String, private: bool },
    AddRemote { url: String },
    Push,
}

impl Step {
    /// The command as shown to the person.
    pub fn label(&self) -> String {
        match self {
            Step::Init => "git init -b main".into(),
            Step::FirstCommit => "git add -A && git commit -m \"First commit\"".into(),
            Step::GhCreate { name, private } => format!("gh repo create {name} --{}", if *private { "private" } else { "public" }),
            Step::AddRemote { url } => format!("git remote add origin {url}"),
            Step::Push => "git push -u origin HEAD".into(),
        }
    }

    /// The script, run through [`stdin_script`]; prints its errors.
    pub fn script(&self) -> &'static str {
        match self {
            Step::Init => r#"git -C "$1" init -q -b main 2>&1"#,
            Step::FirstCommit => r#"cd "$1" && git add -A 2>&1 && git commit -q -m "First commit" 2>&1"#,
            Step::GhCreate { .. } => r#"cd "$1" && GH_PROMPT_DISABLED=1 gh repo create "$2" "--$3" 2>&1"#,
            Step::AddRemote { .. } => r#"git -C "$1" remote add origin "$2" 2>&1"#,
            Step::Push => r#"export GIT_TERMINAL_PROMPT=0; git -C "$1" push -q -u origin HEAD 2>&1"#,
        }
    }

    pub fn args(&self, dir: &str) -> Vec<String> {
        let mut a = vec![dir.to_string()];
        match self {
            Step::GhCreate { name, private } => {
                a.push(name.clone());
                a.push(if *private { "private" } else { "public" }.into());
            }
            Step::AddRemote { url } => a.push(url.clone()),
            _ => {}
        }
        a
    }
}

/// What "Connect to" runs, given what the folder has.
pub fn connect_steps(git: bool, commits: bool, gh_create: Option<(String, bool)>, url: &str) -> Vec<Step> {
    let mut s = Vec::new();
    if !git {
        s.push(Step::Init);
    }
    if !commits {
        s.push(Step::FirstCommit);
    }
    if let Some((name, private)) = gh_create {
        s.push(Step::GhCreate { name, private });
    }
    s.push(Step::AddRemote { url: url.to_string() });
    s.push(Step::Push);
    s
}

fn host_of(kind: HostKind) -> &'static str {
    match kind {
        HostKind::GitHub => "github.com",
        HostKind::GitLab => "gitlab.com",
        _ => "bitbucket.org",
    }
}

/// The remote for a new repo: `via` is `ssh:<alias>`, `ssh` (default key) or `https`.
pub fn remote_url(kind: HostKind, via: &str, owner: &str, name: &str) -> String {
    let host = host_of(kind);
    match via.strip_prefix("ssh:") {
        Some(alias) => format!("git@{alias}:{owner}/{name}.git"),
        None if via == "https" => format!("https://{host}/{owner}/{name}.git"),
        None => format!("git@{host}:{owner}/{name}.git"),
    }
}

/// The host's page for creating a repository.
pub fn new_repo_page(kind: HostKind) -> &'static str {
    match kind {
        HostKind::GitHub => "https://github.com/new",
        HostKind::GitLab => "https://gitlab.com/projects/new",
        _ => "https://bitbucket.org/repo/create",
    }
}

/// Whether a pasted address is a repository on that kind of host: the host
/// itself (github.com, gitlab.com, bitbucket.org), or an SSH alias from the
/// person's own config that leads to that kind of host.
pub fn url_matches(url: &str, kind: HostKind, ssh: &[SshHost]) -> bool {
    let fold = |k: HostKind| if k == HostKind::BitbucketServer { HostKind::Bitbucket } else { k };
    if url.starts_with('-') {
        return false;
    }
    let Some((is_ssh, host, _, _)) = split_url(url) else { return false };
    let Some(r) = classify(url, ssh, &[]) else { return false };
    let alias = is_ssh && ssh.iter().any(|h| h.alias == host);
    let exact = r.hostname.eq_ignore_ascii_case(host_of(fold(kind)));
    fold(r.kind) == fold(kind) && r.path.contains('/') && (exact || alias)
}

// ---- Part 2: Add missing pieces ----

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ConnectOptions {
    /// The gh login for github.com in that place.
    pub gh_user: Option<String>,
    /// SSH aliases there that lead to github.com.
    pub aliases: Vec<String>,
}

/// How a project in one place can be put on GitHub.
pub fn connect_options(facts: &PlaceFacts) -> ConnectOptions {
    ConnectOptions {
        gh_user: facts.gh.iter().find(|(h, _)| h.eq_ignore_ascii_case("github.com")).map(|(_, u)| u.clone()),
        aliases: facts
            .ssh
            .iter()
            .filter(|h| h.hostname.as_deref().is_some_and(|n| n.eq_ignore_ascii_case("github.com")))
            .map(|h| h.alias.clone())
            .collect(),
    }
}

/// `parent` + `name` with the separator its place uses.
pub fn join_child(parent: &str, sep: char, name: &str) -> String {
    format!("{}{sep}{name}", parent.trim().trim_end_matches(['/', '\\']))
}

/// Shell function: whether .gitignore already covers a line (`$1`). In a
/// repo, git decides (so `/.env` or `.env*` count); elsewhere the lines are
/// compared without `\r` and a leading `/`.
const COVERED: &str = r#"covered() {
if git rev-parse --git-dir >/dev/null 2>&1; then
case $1 in */) git check-ignore -q --no-index "$1x" ;; *) git check-ignore -q --no-index "$1" ;; esac
else
[ -f .gitignore ] && tr -d '\r' < .gitignore | sed 's|^/||; s|/\*$|/|' | grep -qxF "$1"
fi
}
"#;

/// What is already there (args: folder): `claude`, `check`, and an
/// `ignore <line>` for each .gitignore line still missing.
pub fn pieces_look() -> String {
    format!(
        r#"cd "$1" || exit 1
{COVERED}[ -e CLAUDE.md ] && echo claude
[ -e scripts/check ] && echo check
for l in .env .audit/ .claude/settings.local.json; do covered "$l" || printf 'ignore %s\n' "$l"; done
true
"#
    )
}

/// `scripts/check` as Ezzio writes it: runs the tests of the stacks it finds.
pub const CHECK_TEMPLATE: &str = r#"#!/bin/sh
# One command to run before saying "done": format, lint, types, tests.
# Made by Ezzio (see docs/ai-project-structure.md). Replace or extend these
# lines with this project's real checks.
set -e
cd "$(dirname "$0")/.."
ran=0
if [ -f package.json ]; then npm test --if-present; ran=1; fi
if [ -f Cargo.toml ]; then cargo test; ran=1; fi
if [ -f composer.json ] && grep -q '"test"' composer.json; then composer test; ran=1; fi
if [ -f pyproject.toml ] || [ -f pytest.ini ]; then python3 -m pytest; ran=1; fi
if [ -f go.mod ]; then go test ./...; ran=1; fi
[ "$ran" = 1 ] || echo "scripts/check: no checks yet. Add this project's tests here."
"#;

/// Writes the simple pieces (args: folder, then `1`/`0` for CLAUDE.md,
/// .gitignore lines, scripts/check), printing `wrote <file>` for each. Never
/// replaces a file (`set -C`), only appends missing lines to `.gitignore`, and
/// never writes through a link that could lead out of the folder.
pub fn pieces_script() -> String {
    format!(
        r#"cd "$1" || exit 1
set -C
{COVERED}nolink() {{ if [ -L "$1" ]; then echo "$1 is a link; Ezzio won't write through it."; exit 1; fi; }}
if [ "$2" = 1 ] && [ ! -e CLAUDE.md ]; then nolink CLAUDE.md; printf '%s\n' '@AGENTS.md' > CLAUDE.md || exit 1; echo 'wrote CLAUDE.md'; fi
if [ "$3" = 1 ]; then
nolink .gitignore
added=0
for l in .env .audit/ .claude/settings.local.json; do
covered "$l" && continue
if [ $added = 0 ] && [ -s .gitignore ] && [ -n "$(tail -c 1 .gitignore)" ]; then printf '\n' >> .gitignore; fi
printf '%s\n' "$l" >> .gitignore || exit 1
added=1
done
[ $added = 1 ] && echo 'wrote .gitignore'
fi
if [ "$4" = 1 ] && [ ! -e scripts/check ]; then
nolink scripts
mkdir -p scripts && cat > scripts/check <<'EZZIO_EOF' || exit 1
{CHECK_TEMPLATE}EZZIO_EOF
chmod +x scripts/check
echo 'wrote scripts/check'
fi
true
"#
    )
}

/// The first prompt for the Claude session that writes the pieces needing
/// judgement, in one line; empty when none is missing. `ai` as in [`Probe`].
pub fn pieces_prompt(ai: [bool; 5], claude_exists: bool, app: &str) -> String {
    let mut asks: Vec<String> = Vec::new();
    if !ai[0] {
        asks.push("Write AGENTS.md (under about 150 lines), the one instruction file every AI tool reads: what the project is in two sentences; how to install, run it and run scripts/check; where things live (point to folders, don't copy code); conventions tools can't enforce; a never-do list (for example never commit .env); and the line \"To prove a change works, use the verify-APP skill.\"".replace("APP", app));
    }
    if !ai[1] && claude_exists {
        asks.push("Add the line @AGENTS.md at the top of CLAUDE.md, keeping everything else in it as it is.".into());
    }
    if !ai[2] {
        asks.push(format!("Create the verify skill .claude/skills/verify-{app}/SKILL.md with YAML frontmatter (name: verify-{app}, and a description naming the app and when to use it) and the sections Run, Isolate, Drive, Evidence and Cleanup, written from this repo's real commands with no placeholders; plus the feature map in .claude/skills/verify-{app}/features/: a README.md index and one file for each of the top 3 to 5 user-facing features, each with the sections Sub-features, How to get to it (user POV), Driving it, and Gotchas. Then run the skill once end to end; if a journey can't pass, note why under Gotchas instead of weakening it. The verify skill follows Lauren Tan's pstack (MIT, github.com/cursor/plugins/tree/main/pstack): credit it in SKILL.md."));
    }
    if asks.is_empty() {
        return String::new();
    }
    format!(
        "Set up this project for AI tools, following the AI-ready project structure. Read the code first so everything you write is true for this project. {} Don't change any other file, and show me each file before writing it.",
        asks.join(" ")
    )
}
