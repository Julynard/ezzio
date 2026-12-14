# Ezzio M4a: Accounts. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Accounts with names and colours instead of org-id prefixes; a default account for new sessions; "+ Add account" that makes a new Claude Code config folder and opens its login in an Ezzio tab; "Resume as <account>"; the account switch in the tray popover.

**Architecture:** An account is an identity (`organizationUuid`, §5.7) with zero or one login (a config dir). A login's identity comes from Claude Code's own `.claude.json` `oauthAccount` (`~/.claude.json` for `~/.claude`, `<dir>/.claude.json` otherwise); tokens and credentials are never read. Names, colours and the default live in `ezzio.db`. Folder creation and links run inside WSL through `wsl.exe -e`, from argument lists built and tested in the core.

**Spec:** §5.7, §5.1 (left: "New sessions use", + Add account), §5.3 (popover account switch), §11.1 and `docs/notes.md` "Spike: shared projects folder".

## Global Constraints

- Ezzio never reads or writes passwords, tokens or `.credentials.json`; sign-in is Claude Code's own `/login` in an Ezzio tab.
- Ezzio never shows or stores e-mail addresses from `.claude.json`.
- "New sessions use" only affects tabs Ezzio opens.
- Creating folders and links only inside the user's WSL home, after the user confirms the exact list of actions.
- Ask before pushing; screenshots only with the author's yes.

## Review Focus

1. **Two logins signed in to the same organization** (the author's `~/.claude` and `~/.claude-spike` today): one account with one login (the first found), the other listed as an extra folder, never two accounts with one id. Test: Task 2 `two_logins_same_org_make_one_account`.
2. **An identity seen only in old sessions:** has a badge and name, but no login, so it can't be the default or a Resume target. Test: Task 2 `identity_without_login_cannot_be_default`.
3. **Add account with a name that has spaces or shell characters:** the folder name is a safe slug; every command is an argument list, never a shell string. Test: Task 3 `slug_and_argument_lists_are_safe`.
4. **Resume as an account whose folder doesn't share the projects folder:** the session file is copied (never moved or edited) into that account's projects folder first; an existing copy is not overwritten. Test: Task 4 `copy_first_when_not_shared_and_never_overwrite`.
5. **`.claude.json` missing, half-written or without `oauthAccount`** (not signed in yet): the folder shows as "Not signed in", no error. Test: Task 1 `identity_missing_or_unsigned`.

---

### Task 1: Find every config folder and its signed-in identity (core)

- `find_config_dirs` also accepts a root with `.claude.json` but no `projects/` yet (a freshly added account).
- `pub fn sibling_roots(home: &Path) -> Vec<PathBuf>`: `home/.claude` first, then `home/.claude-*` folders, sorted.
- `pub struct Identity { pub org: String, pub account_uuid: Option<String>, pub org_name: Option<String> }`; `pub fn login_identity(dir: &ConfigDir) -> Option<Identity>`: reads `oauthAccount` from `<home>/.claude.json` for a `…/.claude` dir, else `<dir>/.claude.json`; only `organizationUuid`, `accountUuid`, `organizationName` are read.
- App discovery uses `sibling_roots` for each WSL home; `rediscover()` command.
- Tests: `siblings_default_first`, `fresh_dir_with_claude_json_counts`, `identity_from_home_json_for_default_dir`, `identity_from_dir_json_for_other_dirs`, `identity_missing_or_unsigned`.

### Task 2: Accounts store (core)

- Table `accounts(org PK, name, color)`; setting `default_account`.
- `pub struct Account { org, name, color, letter, login_dir: Option<String>, extra_dirs: Vec<String>, is_default: bool }`
- `Index::accounts(&self, logins: &[(String, Identity)]) -> Vec<Account>`: every org seen in sessions or logins; name from the store, else the login's `org_name`, else `Account <4 chars>`; colour from the store, else the palette by order; default: the stored one if it still has a login, else the first account with a login.
- `Index::set_account(org, name, color)`, `Index::set_default_account(org)` (refused without a login).
- Tests: `two_logins_same_org_make_one_account`, `identity_without_login_cannot_be_default`, `names_from_store_then_org_name_then_id`, `default_falls_back_when_its_login_is_gone`.

### Task 3: Add account (core + app)

- `pub struct AddAccount { pub name: String, pub share_setup: bool, pub share_sessions: bool }`; `pub fn add_account_plan(home_linux: &str, existing: &[String], a: &AddAccount) -> Result<AddPlan, CoreError>`: `AddPlan { dir: String, steps: Vec<Step> }`, `Step { label: String, argv: Vec<String> }`:
  - dir `~/.claude-<slug>` (lowercase letters, digits, `-`; unique among `existing`);
  - `mkdir -p <dir>`; with `share_setup`, `ln -s` from the first account's folder for `skills`, `commands`, `agents`, `CLAUDE.md` and `settings.json` (only those that exist; checked by the app);
  - with `share_sessions`, `ln -s <first>/projects <dir>/projects` (the spike's setup; Claude Code then offers "Copy to <account> and continue").
- App: dialog (name, two checkboxes, the exact steps listed), runs each `argv` with `wsl.exe -d <distro> -e …`, rediscovers, opens a terminal tab on the new folder (Claude Code asks to sign in), and lets the user name and colour it.
- Tests: `slug_and_argument_lists_are_safe`, `slug_is_unique`, `sharing_steps_only_when_asked`.

### Task 4: Resume as another account (core + app)

- `pub enum ResumeAs { Direct, CopyFirst { from: PathBuf, to: PathBuf } }`; `pub fn resume_as(session_file: &Path, project_dir: &str, target_dir: &Path) -> ResumeAs`: Direct when `target/projects/<project_dir>/<id>.jsonl` exists (shared folder or earlier copy), else CopyFirst. App copies with `create_new` (never overwrites), then opens the tab with `--resume` on the target folder.
- Detail: "Resume as <name>" for each other account with a login.
- Tests: `direct_when_file_already_there`, `copy_first_when_not_shared_and_never_overwrite`.

### Task 5: Accounts in the window

- Badges and chips use account names (letter + colour), everywhere (`Badges`, detail chips, usage panel, popover, "Used today").
- Hub sidebar top: "New sessions use" (accounts with a login), "+ Add account", per account 5-hour and weekly bars.
- New session dialog: account picker (default preselected) instead of the raw folder picker; extra folders still listed.
- Settings: Accounts section (rename, colour, folder, signed-in state).
- Tray popover: the account switch row.
- Vitest: `accountBadge(name, color)` (letter, readable text colour), `newSessionDir(accounts, chosen)`.
