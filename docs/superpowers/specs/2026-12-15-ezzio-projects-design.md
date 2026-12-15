# Ezzio Projects & git — part 1 (look only)

Approved 2026-12-15 ("ok build the look-only part first"). Covers spec §5.12
and the read side of §5.13, following `docs/design/mockup/Projects.dc.html`.

## Why

Every folder where Claude Code runs is a project. Today Ezzio shows sessions
but not the state of the projects behind them: which git account a repo uses,
whether it has changes, open PRs, and whether the folder is set up for AI
tools. The author works with Personal and Work accounts side by side, so
seeing which account and which email a repo uses is the main point.

## Goals

- A **Projects** tab (between Sessions and Files) listing every folder from
  session `cwd`s, with host, account, branch, status and AI-setup score.
- A **Git accounts found** list built offline from `~/.ssh/config`, the `gh`
  login and the remotes; the author labels each Personal or Work.
- Project detail: remote, how the account was worked out, branch, status,
  open PRs, the email it commits as, the 5 AI-setup checks.
- **Email check**: a Work repo committing with a personal email (or the other
  way round) shows the warning from the mockup. "Use work email here" sets
  `user.email` in that repo only, after a confirm that shows the exact
  command; "It's fine" hides the warning for that repo.
- Actions: New Claude session here, Open on <host>, Fetch.

## Non-goals (part 2 or later)

- "Connect to" (create repo, add remote, push) and "Add missing pieces".
  In part 1 the not-connected card shows its status and says connecting comes
  next; the "Add missing pieces" button shows disabled with that note.
- Adding folders by hand (no control for it in the mockup).
- The verify skill's "draft" mark.
- Pull, push or any other write to a repo besides the one `user.email`.

## Anti-goals

- No network call to work out accounts. Network only for Fetch and open PRs.
- Never read or show a token: from `gh`'s `hosts.yml` only the host and
  `user:` lines are read.
- The tab never waits on git: rows show at once, git facts fill in after.
- Ezzio never writes to Claude Code's files.

## How it works

**Folders.** Distinct `cwd`s of all sessions in Ezzio's list (archived ones too: the folder is still a project; deleted ones are already gone from it), each with its newest
session's config dir (that tells WSL distro or native Windows, and which
account starts "New Claude session here"). Folders inside the same git
repo merge into one project at the repo's top level.

**One probe per place.** Git facts come from one `sh` script per WSL distro
(`wsl.exe -d <distro> -e sh -c <script>`, folders on stdin), and for native
Windows folders from Git for Windows' `sh.exe` (skipped with a note when Git
isn't installed). Folders reach the script on stdin, one per line, never pasted into it or put on the command line (Git for Windows' `sh.exe` treats `'` in an argument as a quote). The probe sets `GIT_OPTIONAL_LOCKS=0` so it never locks a repo. Remote URLs lose any password or token before they are kept. The
script prints, per folder: exists, top level, branch, origin URL, effective
`user.email`, changed-file count, ahead/behind, commit count, and the 5
AI-setup checks; then `~/.ssh/config` and the safe lines of `gh`'s
`hosts.yml`. Rust parses it (pure functions in `ezzio-core::projects`, unit
tested with real git repos under `sh`). Timeout 20 s per probe; results are
kept in memory and re-probed when the tab opens and after Fetch or an email
change.

**Host and account.** The remote URL's host is matched to an `~/.ssh/config`
`Host` alias (its `HostName`, `Port`, `IdentityFile`). Host kind: GitHub,
GitLab, Bitbucket (Cloud, or Server when the port is 7999 or the path starts
`/scm/`), Other. Account key: the SSH alias; or the host's default key; or for
HTTPS the `gh` login. The "how" line says which, e.g. "Uses SSH alias
github-personal, key id_ed25519_github_personal." Labels (Personal / Work /
not set) are stored in Ezzio's database; clicking an account card picks one.

**Email kind.** An address at a free-mail domain (gmail.com, outlook.com,
hotmail.com, live.com, yahoo.*, icloud.com, me.com, proton.me, protonmail.com,
gmx.*, aol.com, *.noreply.github.com) is personal; any other is work. The
warning shows when the account's label and the email kind disagree. "Use
work email here" proposes the work address most used by other Work repos
(editable).

**Open PRs.** For GitHub repos only, after the probe: one `gh pr list` per
repo in a single background call to the same place, 20 s budget. Shown as
"N open", or "unknown" with the reason (no `gh` login, no access, GitLab or
Bitbucket not connected).

**Actions.** Fetch runs `git fetch --prune` with `GIT_TERMINAL_PROMPT=0`
(60 s), then re-probes. Open on <host> opens the web page worked out from the
remote. New Claude session here opens a tab in that folder with the folder
rule's account, else the account of the folder's newest session.

## New session: pick a project (added 2026-12-15 at the author's request)

The **+ New session** dialog starts with two choices:

```
New session
[ Existing project | New project ]
 Existing: search box + every project folder, once each, newest first.
           Typing a path (starting / or ~ or a drive) uses that path.
 New:      Name [ezzio-project]   Create in [/home/nardo/personal]
           -> /home/nardo/personal/ezzio-project
Account [Work v]                         [Cancel] [Start]
```

- Existing replaces "Recent folders" and "Other folder"; the list comes from
  the same folders as the Projects tab, without duplicates.
- New creates the folder, then starts the session in it. Default name
  `ezzio-project`, then `ezzio-project-2`, … if taken. Names are one folder
  level: letters, digits, `-`, `_`, `.`; no `..`.
- "Create in" defaults to the parent folder holding most project folders of
  the chosen account (Work and Personal usually differ), else the home
  folder. Editable. The full path shows below.
- WSL folders are created through `\\wsl.localhost\<distro>\…`; native ones
  directly. An existing folder is never reused or changed: Ezzio picks the
  next free name.
- "Made by Ezzio": recorded in Ezzio's database (`made_projects` table: path,
  config dir, created at), shown as a tag in the Projects table and detail.
  Nothing is written inside the folder.
- Folder rules still pick the account for an existing folder, as today.

## Screen

As the mockup: host filter sidebar with counts and the accounts list; the
table (Project / Remote · account / Branch · status / AI setup); the detail
panel. The header search box filters by name, path, remote and branch.
Missing folders show "Folder not found". An "Other" host filter shows only
when some repo uses another host.

## Approaches considered

1. **One probe script per place (chosen).** About 0.5 s per `wsl.exe` start,
   so batching all folders into one call keeps the tab fast.
2. Read `.git` files directly over `\\wsl.localhost` (as `git.rs` does for
   branch). No process, but status and ahead/behind need git itself.
3. One `wsl.exe` call per folder and command: simple, ~8 s for 16 folders.

## Left to the builder

Exact probe output format, CSS, toast wording, test fixtures.
