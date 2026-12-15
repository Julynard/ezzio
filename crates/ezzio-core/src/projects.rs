//! Projects & git (spec §5.12): what git says about each folder where Claude
//! Code ran, and which git account each repo uses, worked out offline.
//!
//! Git facts come from [`PROBE`], one `sh` run per place (a WSL distro, or
//! native) with the folders as arguments; this module parses what it prints.

use serde::Serialize;
use std::collections::HashMap;

/// Prints, for each folder argument, a block starting `@<folder>`, then
/// `H <home>`, the lines of `~/.ssh/config` as `S <line>`, and from `gh`'s
/// `hosts.yml` only host and `user:` lines as `G <line>` (never a token).
pub const PROBE: &str = r#"for d in "$@"; do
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
[ -f "$HOME/.ssh/config" ] && sed 's/^/S /' "$HOME/.ssh/config"
[ -f "$HOME/.config/gh/hosts.yml" ] && grep -E '^[^[:space:]#]|^[[:space:]]+user:' "$HOME/.config/gh/hosts.yml" | grep -v token | sed 's/^/G /'
true
"#;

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
            "url" => p.url = Some(val.to_string()),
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
    let web_url = match kind {
        HostKind::BitbucketServer => {
            let p = path.strip_prefix("scm/").unwrap_or(&path);
            p.split_once('/').map(|(proj, repo)| format!("https://{hostname}/projects/{}/repos/{repo}", proj.to_ascii_uppercase()))
        }
        _ => Some(format!("https://{hostname}/{path}")),
    };
    let pr_repo = (kind == HostKind::GitHub).then(|| format!("{lower}/{path}"));
    Some(RemoteInfo { kind, hostname, path, account_key, account_name, how, web_url, pr_repo })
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
