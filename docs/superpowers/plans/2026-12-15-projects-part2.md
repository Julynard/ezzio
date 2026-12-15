# Projects & git part 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** "Connect to" and "Add missing pieces" on the Projects tab.

**Architecture:** Scripts and pure helpers in `ezzio-core::projects` (tested with real `sh` and git); commands in `app/src-tauri/src/projects_cmds.rs` through the part 1 runner; dialogs in `app/src/projects/`. A new tab can carry a first prompt (`LaunchSpec.prompt`).

**Spec:** `docs/superpowers/specs/2026-12-15-ezzio-projects-part2-design.md`

## Global Constraints

- Values reach scripts only on stdin (`stdin_script`); `GIT_TERMINAL_PROMPT=0`; only folders in the project list.
- Templates written with `set -C`; only `.gitignore` may be appended to.
- No first commit when a secrets file would go in (spec list).
- Repo names `[A-Za-z0-9._-]+`, max 100, not `.`/`..`.

## Review Focus

- Folder with spaces/`'` through every step (Task 1 tests).
- Existing `CLAUDE.md`/`scripts/check` never replaced; `.gitignore` without trailing newline (Task 2 test).
- A `.env` among untracked files blocks the commit step; `.env.example` doesn't (Task 1 test).
- Pasted URL for another host refused (Task 1 test).
- Push failure after repo creation reports what was done (Task 3 manual on Windows).

---

### Task 1: core — connect plan and steps
**Files:** `crates/ezzio-core/src/projects.rs`, `tests/projects.rs`.
**Produces:** `pub const FIRST_FILES: &str` (args: folder; prints untracked non-ignored files, through a throwaway git dir when the folder isn't a repo); `pub fn secret_files(files: &[String]) -> Vec<String>`; `pub enum Step { Init, FirstCommit, GhCreate { name, private }, AddRemote { url }, Push }` with `label()` (the command shown) and `script()` + `args(dir)`; `pub fn connect_steps(git: bool, commits: bool, gh_create: Option<(String, bool)>, url: &str) -> Vec<Step>`; `pub fn remote_url(kind: HostKind, via: &str /*ssh:<alias>|ssh|https*/, owner: &str, name: &str) -> String`; `pub fn new_repo_page(kind: HostKind) -> &'static str`; `pub fn url_matches(url: &str, kind: HostKind, ssh: &[SshHost]) -> bool`.
- [ ] Tests: steps for no-git / git-no-commits / git-with-commits; FIRST_FILES over a non-git folder and a repo (ignored file left out, folder untouched: no `.git` created); secret_files flags `.env`, `a/.env.local`, `k.pem`, `id_ed25519`, not `.env.example`; remote_url forms; url_matches GitLab vs GitHub; running Init+FirstCommit+AddRemote+Push scripts against a bare repo in a folder named `a b'c` ends with the commit on the bare repo.

### Task 2: core — missing pieces
**Produces:** `pub const PIECES: &str` (args: folder, `claude`, `ignore`, `check` flags as `1`/`0`; writes with `set -C`, appends missing `.gitignore` lines); `pub const CHECK_TEMPLATE: &str`; `pub fn pieces_prompt(missing: &[usize], claude_exists: bool, app: &str) -> String` (one paragraph, credits pstack).
- [ ] Tests: on an empty folder writes the three files (check executable, CLAUDE.md = `@AGENTS.md\n`); existing CLAUDE.md and scripts/check untouched; `.gitignore` without trailing newline gets lines appended on new lines, lines already present not repeated; prompt mentions only missing pieces.

### Task 3: app — commands, launch prompt, dialogs
**Files:** `core launch.rs` (+test), `app/src-tauri/src/lib.rs`, `projects_cmds.rs`, `app/src/api.ts`, `term/tabs.ts`, `projects/Connect.tsx`, `projects/Pieces.tsx`, `projects/Projects.tsx`, `styles.css`.
**Produces:** commands `connect_preview(place, path, host, url?, name, private, via) -> {steps: [label], files: [..], file_count, blocked: Option<String>}`, `connect_run(... same) -> {done: [label], error: Option<String>}`, `add_pieces(place, path, claude, ignore, check)`, `pieces_prompt(path) -> String`; `TabTarget::New { prompt?: string }`.
- [ ] `LaunchSpec.prompt` test in `tests/launch.rs` (WSL quoting, native arg last); tsc; vitest; Windows build.

### Task 4: Windows check
- [ ] Real app: connect a scratch folder to a scratch bare remote via pasted URL path? (GitLab/Bitbucket flow needs a host URL — check preview only); Add missing pieces on a scratch project folder; no page errors. Ask before push.
