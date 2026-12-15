# Projects & git part 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Projects tab (look only, plus one `user.email` write and Fetch) and a New session dialog that picks an existing project or creates a new folder.

**Architecture:** Pure parsing and assembly in `ezzio-core::projects`; one `sh` probe per place (WSL distro or native) run by `app/src-tauri/src/projects_cmds.rs` in a background thread, cached in memory, announced with a `projects-changed` event; React tab `app/src/projects/`.

**Tech Stack:** Rust (rusqlite), Tauri 2, React/TS, vitest.

**Spec:** `docs/superpowers/specs/2026-12-15-ezzio-projects-design.md`

## Global Constraints

- No network to work out accounts; network only for Fetch and `gh pr list`.
- From `gh`'s `hosts.yml` read only non-indented host lines and `user:` lines; drop any line containing `token`.
- Folder paths go to scripts as arguments, never pasted into script text.
- Probe timeout 20 s per place; PR call 30 s; Fetch 60 s with `GIT_TERMINAL_PROMPT=0`.
- Only write to a repo: `git config user.email <email>` (repo-local), after a confirm showing the command.
- New project names: `[A-Za-z0-9._-]+`, not `.`/`..`, max 100; default `ezzio-project`, then `-2`, `-3`…; never reuse an existing folder.
- Folders under `/tmp/` or a Windows `\Temp\` folder are not projects.
- Debug builds only on Windows (C: nearly full).

## Review Focus

- Remote URL forms: scp-like `git@alias:o/r.git`, `ssh://git@h:7999/p/r.git`, `https://user@h/o/r`, local path. Each must classify without panicking (Task 1 tests).
- A repo with no commits yet (`rev-list` fails) and a detached HEAD (Task 1 probe test).
- A folder path with spaces and a `'` (Task 1 probe test).
- Two session folders inside one repo merge into one project (Task 2 test).
- New project name already taken, twice (Task 2 test).

---

### Task 1: `ezzio-core::projects` parsing

**Files:** Create `crates/ezzio-core/src/projects.rs`, `crates/ezzio-core/tests/projects.rs`; modify `lib.rs`.

**Produces:**
- `pub const PROBE: &str` (sh script; args = folders) printing per folder a block `@<dir>` then `exists 0|1`, `top <p>`, `url <u>`, `email <e>`, `commits <n>`, `ai <5 chars 0/1>`, `changed <n>`, and the `# branch.*` lines of `git status --porcelain=v2 --branch`; at the end `H <home>`, `S <ssh config line>`…, `G <safe hosts.yml line>`….
- `pub const PRS: &str` (args = `host/owner/repo`; prints `<arg>\t<n|?>`).
- `pub struct Probe { dir, exists: bool, top: Option<String>, url: Option<String>, email: Option<String>, branch: Option<String>, upstream: bool, ahead: u32, behind: u32, changed: u32, commits: Option<u32>, ai: [bool; 5] }`
- `pub struct PlaceFacts { probes: Vec<Probe>, home: Option<String>, ssh: Vec<SshHost>, gh: Vec<(String, String)> }`; `pub fn parse_probe(out: &str) -> PlaceFacts`
- `pub struct SshHost { alias, hostname: Option<String>, port: Option<u16>, identity: Option<String> }`; `pub fn parse_ssh_config(lines: &[String]) -> Vec<SshHost>` (exact names only, skip wildcards)
- `pub fn parse_gh_hosts(lines: &[String]) -> Vec<(String /*host*/, String /*user*/)>`
- `pub enum HostKind { GitHub, GitLab, Bitbucket, BitbucketServer, Other }` (serde lowercase)
- `pub struct RemoteInfo { kind, hostname, path, account_key, account_name, how, web_url: Option<String>, pr_repo: Option<String> }`; `pub fn classify(url: &str, ssh: &[SshHost], gh: &[(String,String)]) -> Option<RemoteInfo>`
- `pub fn email_is_personal(email: &str) -> bool`
- `pub fn parse_prs(out: &str) -> HashMap<String, Option<u32>>`

- [ ] Tests: `classify` of the four URL forms (kind, account_key `ssh:github-personal` / `default:github.com`, web_url, Bitbucket Server → `https://h/projects/CP/repos/client-portal`); `parse_gh_hosts` ignores token lines; `email_is_personal` for gmail, `x@users.noreply.github.com`, `a@company.com`; `probe_real_repos`: runs `sh -c PROBE` over temp dirs (repo with commit + upstream ahead 1 + 1 changed file + AGENTS.md; empty repo; detached HEAD; non-git dir named `a b'c`; missing dir) and checks every field.
- [ ] Implement until `cargo test -p ezzio-core --test projects` passes. Commit.

### Task 2: assembly, database and new folders

**Files:** `projects.rs`, `index.rs` (schema), tests in `tests/projects.rs`.

**Produces:**
- Tables `git_labels(key PRIMARY KEY, label)`, `project_email_ok(path PRIMARY KEY)`, `made_projects(path PRIMARY KEY, config_dir, created_at)`.
- `Index::project_folders() -> Vec<(String cwd, String config_dir, Option<String> last)>` (newest config dir per cwd, newest first, temp folders dropped); `git_labels() -> HashMap<String,String>`; `set_git_label(key, Option<&str>)` (`personal`|`work`); `set_email_ok(path)`; `email_ok() -> HashSet<String>`; `add_made_project(path, config_dir)`; `made_projects() -> HashSet<String>`.
- `pub fn place_of(config_dir: &str) -> String` (distro or `native`).
- `pub struct Project { path, name, config_dir, place, last, exists, git, remote: Option<RemoteInfo>, branch, upstream, ahead, behind, changed, commits, email, email_personal: Option<bool>, label: Option<String>, mismatch: Option<String> /*"work-personal"|"personal-work"*/, suggest_email: Option<String>, ai, made, probed: bool, prs: Option<Option<u32>> }`
- `pub struct GitAccount { key, kind, name, how, label }`
- `pub fn assemble(folders, facts: &HashMap<String, PlaceFacts>, prs, labels, email_ok, made) -> (Vec<Project>, Vec<GitAccount>)`: merges folders sharing `top`; `mismatch` only when label set, email set, not in `email_ok`; `suggest_email` = most common email of other projects with the wanted kind and label.
- `pub fn valid_project_name(&str) -> bool`; `pub fn create_project_dir(parent: &Path, name: &str) -> Result<String, CoreError>` (returns the final name; `fs::create_dir`, next suffix on `AlreadyExists`; parent must exist).
- [ ] Tests: merge of two folders in one repo; mismatch both ways and suppressed by `email_ok`; suggest_email; accounts list holds ssh aliases with git HostNames even when unused, plus gh logins; `create_project_dir` with `ezzio-project` and `ezzio-project-2` taken gives `ezzio-project-3`; bad names refused; DB round trips. Commit.

### Task 3: Tauri commands

**Files:** Create `app/src-tauri/src/projects_cmds.rs`; modify `lib.rs`, `setup_cmds.rs` (no), `api.ts`.

**Produces:** commands `list_projects() -> {projects, accounts, busy}`, `refresh_projects()` (background; emits `projects-changed` after the probe and again after PRs), `fetch_project(path) -> String` (git output on failure), `set_repo_email(path, email)`, `set_git_label(key, label: Option<String>)`, `email_is_fine(path)`, `project_folder_preview(config_dir, parent, name) -> String` (final path or Err), `create_project_folder(config_dir, parent, name) -> String` (path as the session sees it; records made). Runner: WSL `wsl.exe -d <distro> -e sh -c <script> sh <args>`; native Windows `<Git>\bin\sh.exe` found next to `git.exe` on PATH or in `Program Files\Git`; other OS `sh`.
- [ ] `cargo build -p ezzio-app` clean; api.ts wrappers + `onProjectsChanged`. Commit.

### Task 4: Projects tab

**Files:** Create `app/src/projects/model.ts`, `model.test.ts`, `Projects.tsx`; modify `App.tsx` (view `"projects"`), `shell/Header.tsx` (tab after Sessions; search hint "Search projects, remotes, branches"), `styles.css`.

- `statusText(p)`: "Folder not found" | "Not a git repository" | "Git, but no remote · N commits" | `[N changed|Clean] · [ahead A][behind B]|up to date|no upstream`; `aiText(p)` "N of 5" + " ✓" at 5; `hostCounts`, `filterProjects(list, host, query)` (name, path, url, branch).
- Screen per mockup; account card click shows Personal / Work / Not set; "+" opens a dialog explaining ssh alias / `gh auth login`; mismatch card with confirm dialog showing `git config user.email <email>` in that folder (editable email); not-connected card shows status and "Connecting comes in the next update."; "Add missing pieces" disabled with that title; "Made by Ezzio" tag.
- [ ] vitest for model; tsc clean. Commit.

### Task 5: New session dialog

**Files:** `app/src/term/NewSession.tsx`, `app/src/term/newSession.ts` (+ test).

- Two buttons Existing project / New project. Existing: search field + list from `list_projects` (path, name); a typed absolute path is offered as "Use <path>". New: Name (default `ezzio-project`), Create in (default `defaultParent(projects, dirsOfAccount, home)`), preview line from `project_folder_preview`. Start creates then opens the tab.
- `defaultParent(paths: string[], home: string): string` = most common parent among paths that is inside `home` and not `home`'s ancestors; else `home`.
- [ ] vitest for `defaultParent`; tsc. Commit.

### Task 6: Windows check

- [ ] Sync, build, run; headless check of the Projects tab with the real app on port 9333 (counts, no page errors); create a project folder in a scratch parent and remove it. Update memory. Ask before push.
