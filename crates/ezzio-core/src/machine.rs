//! Set up this computer: what Claude Code needs in WSL, whether it is there,
//! and the exact commands that install the latest of what is missing. The
//! commands run in an Ezzio terminal tab, where the person sees them, can type
//! a password for `sudo` and can stop them.

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::launch::Launch;

/// nvm's own releases are pinned in its install address; the Node it installs
/// is always the latest LTS.
const NVM_INSTALL: &str = "https://raw.githubusercontent.com/nvm-sh/nvm/v0.42.0/install.sh";
const CLAUDE_INSTALL: &str = "https://claude.ai/install.sh";

/// The distro `wsl --install` is asked for.
pub const DISTRO: &str = "Ubuntu";

/// Something to install. The window names one of these, never a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// curl and git: the installers and plugins are fetched with them.
    Basics,
    Claude,
    Node,
}

pub const TOOLS: [Tool; 3] = [Tool::Basics, Tool::Claude, Tool::Node];

impl Tool {
    /// What the person approves, and exactly what runs.
    pub fn command(self) -> String {
        match self {
            Tool::Basics => "sudo apt-get update && sudo apt-get install -y curl git ca-certificates".into(),
            Tool::Claude => format!("curl -fsSL {CLAUDE_INSTALL} | bash"),
            // Node needs libatomic, which a bare Ubuntu doesn't have: it installs
            // but doesn't start. So it is started once, and that added if needed.
            Tool::Node => format!(
                "mkdir -p ~/.nvm && export NVM_DIR=~/.nvm && {{ [ -s ~/.nvm/nvm.sh ] || curl -fsSL {NVM_INSTALL} | bash; }} && . ~/.nvm/nvm.sh && nvm install --lts && {{ node --version || {{ sudo apt-get update && sudo apt-get install -y libatomic1 && node --version; }}; }}"
            ),
        }
    }
}

/// What was found inside one WSL distro.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Found {
    /// Set up for root only: nobody has made their Linux user yet.
    pub root: bool,
    /// `apt-get` is there, so Ezzio can install curl and git.
    pub apt: bool,
    pub basics: bool,
    /// The version, when it is installed.
    pub claude: Option<String>,
    pub node: Option<String>,
}

/// Prints one marked line per fact; `.bashrc` may print lines of its own. A
/// program under /mnt/ is Windows' own, which WSL puts on its PATH too: it
/// doesn't count. Nor does one that can't say its version: it doesn't start.
pub const PROBE: &str = r#"own() { p=$(command -v "$1" 2>/dev/null) || return 1; case "$p" in /mnt/*) return 1;; esac; }
ver() { own "$1" && v=$("$1" --version </dev/null 2>/dev/null | head -n 1) && [ -n "$v" ] && printf '@ezzio %s %s\n' "$1" "$v"; }
printf '\n@ezzio uid %s\n' "$(id -u)"
own apt-get && printf '@ezzio apt yes\n'
own curl && own git && printf '@ezzio basics yes\n'
ver claude
ver node
printf '@ezzio end\n'"#;

/// None when the answer is not complete: then nothing is known, and nothing
/// may be offered as missing.
pub fn parse_probe(out: &str) -> Option<Found> {
    let mut f = Found::default();
    let mut ended = false;
    for line in out.lines() {
        let Some(rest) = line.trim_end().strip_prefix("@ezzio ") else { continue };
        let (what, value) = rest.split_once(' ').unwrap_or((rest, ""));
        let version = || (!value.is_empty()).then(|| value.chars().take(60).collect());
        match what {
            "uid" => f.root = value == "0",
            "apt" => f.apt = true,
            "basics" => f.basics = true,
            "claude" => f.claude = version(),
            "node" => f.node = version(),
            "end" => ended = true,
            _ => {}
        }
    }
    ended.then_some(f)
}

/// Runs the tools' commands in order and stops at the first that fails.
pub fn install_script(tools: &[Tool]) -> String {
    let mut tools = tools.to_vec();
    tools.sort();
    tools.dedup();
    // Without pipefail a failed download would count as installed.
    let mut s = String::from("set -o pipefail\nfail() { printf '\\nThat did not work. See the messages above, then try again.\\n'; exit 1; }\n");
    for t in tools {
        let c = t.command();
        s.push_str(&format!("printf '\\n$ %s\\n' {}\n{{ {c}; }} || fail\n", crate::launch::shell_quote(&c)));
    }
    s + "printf '\\nDone. You can close this tab.\\n'\n"
}

/// Runs every command, also after one failed (a private marketplace must not
/// stop the rest), and ends with the ones that didn't work.
pub fn plugin_script(commands: &[String]) -> String {
    let mut s = String::from("bad=''\n");
    for c in commands {
        let q = crate::launch::shell_quote(c);
        s.push_str(&format!("printf '\\n$ %s\\n' {q}\n{{ {c}; }} || bad=\"$bad\"{q}'\n'\n"));
    }
    s + "if [ -n \"$bad\" ]; then printf '\\nThese did not work:\\n%s' \"$bad\"; exit 1; fi\nprintf '\\nDone. You can close this tab.\\n'\n"
}

/// Signing in is Claude Code's own first start.
pub const SIGN_IN: &str = "exec claude";

/// A tab that runs `script` in the person's login shell in WSL, like the tabs
/// that run Claude Code (see launch.rs).
pub fn in_wsl(distro: &str, script: &str) -> Launch {
    // Encoded: wsl.exe reads its own command line, and quotes and line breaks
    // may not survive that. `source` leaves the terminal free for questions.
    let encoded = format!("source <(echo {} | base64 -d)", base64::engine::general_purpose::STANDARD.encode(script));
    let args = ["-d", distro, "--cd", "~", "-e", "bash", "-lic", &encoded];
    Launch { program: "wsl.exe".into(), args: args.map(str::to_string).to_vec(), cwd: None }
}
