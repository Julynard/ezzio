# Ezzio: design

Date: 2026-12-13 · Status: approved 2026-12-13

Ezzio is a desktop tray app and session hub for Claude Code. It is an
independent project, not made by or affiliated with Anthropic.

- Clickable mockup: `docs/design/mockup/` (also kept as a private design canvas
  by the author)
- Research notes: `docs/notes.md`
- Brand kit: `assets/brand/`

## 1. Why

People who use Claude Code heavily run several sessions at once, often on
more than one Claude account (for example Personal and Work). Today that means:

- no way to tell when a session in another window has finished;
- no overview of past sessions, their titles and what was in them;
- switching accounts by hand (`/login`), and losing a session when one account
  hits its usage limit;
- screenshots and pastes that disappear (Windows clears its screenshot temp
  folder, Claude Code deletes transcripts after 30 days);
- no simple view of how much of the plan limit is left, or how much a planned
  task will use.

Ezzio puts all of this in one place, while Claude Code itself keeps running as
the normal CLI.

Success looks like: the author works a full day without opening a separate
terminal for Claude Code, never misses a finished session, can find any past
session or screenshot in seconds, and moves work between accounts with one
click.

## 2. Goals, non-goals, anti-goals

**Goals**
1. Done alerts: tray unread count and desktop notification when a session
   finishes.
2. Session hub: list, search and read all sessions, live-updating.
3. Built-in terminal that runs the real Claude Code CLI, with tabs.
4. Accounts: one by default, any number added; badges per session; one-click
   default account; resume a session on another account.
5. Plan usage shown as percent of the 5-hour and weekly limits, never raw
   tokens.
6. Attachments kept per session and searchable, including text in screenshots.
7. Works for other people, not just the author: nothing hard-coded to one
   setup.
8. Organise sessions: groups, rename, archive, delete (one or many at once).
9. A Files, photos & links library: browse, search and manage every
   attachment and link across sessions.
10. A Skills tab: see, search and turn on/off installed skills, with a banner
    when a session is using one.
11. A Projects tab: git host and account per project, connect projects that
    have no remote, and check each project's AI-ready structure.

**Non-goals**
- Replacing Claude Code's interface with a chat UI. The terminal runs the real
  CLI.
- Supporting other AI assistants (Codex, Cursor, …).
- Dollar cost estimates (users are on subscriptions).
- Syncing data between machines or to any server.

**Anti-goals** (would make it a failure even if it works)
- Ezzio sending any session content anywhere, or spending Claude tokens on its
  own features.
- Ezzio silently changing the user's Claude Code settings.
- Killing running sessions because the window was closed or the app updated.
- Showing a single confident number for estimates that are really ranges.

## 3. Constraints

- Claude Code stores each session as JSONL under
  `<config dir>/projects/<project>/<session-id>.jsonl`. The default config dir
  is `~/.claude`; `CLAUDE_CONFIG_DIR` points Claude Code at another one.
- The author runs Claude Code inside WSL (Ubuntu) on Windows. Ezzio runs as a
  Windows app and reads WSL files through `\\wsl.localhost\<distro>\...`.
- Ezzio must work offline and keep all data local.
- Must not add tokens to sessions: hooks print nothing back to Claude; the
  optional estimate skill is off by default.
- Open source under MIT (public repo `Julynard/ezzio`).

## 4. Approaches considered

| | Approach | Trade-offs |
|---|---|---|
| **A (chosen)** | **Tauri 2**: Rust core, web UI (TypeScript), xterm.js terminal | Tray, notifications, updater and installers come with Tauri. UI can match the mockup. Omnilogue (MIT, same stack) proves it works and has a Rust Claude Code parser that can be reused with attribution. Bigger than a pure-Rust binary. |
| B | Pure Rust GUI (egui, iced or Slint) | One small binary, all Rust. Tray and notifications need extra crates; matching the mockup and embedding a good terminal is much more work. |
| C | Minimal tray app + use Omnilogue for browsing | Fastest. No account badges, no built-in terminal, no unified search; two apps. |

A is approved by the author (2026-12-13). Ezzio is a native desktop app: Windows installer (`.exe`/`.msi`), its own window, tray and notifications; the UI is drawn by the system WebView2 inside that window, so no browser is involved.

## 5. What it does (by area)

### 5.1 Session hub (main window)
- Left: default-account list ("New sessions use"), **+ Add account**, plan usage
  bars per account, filters (All, Done · unread, Running, Pinned, Deleted ·
  prompts only), projects.
- Middle: session list. Each row: title, project, time, status, account
  badge(s). A session that ran on several accounts shows every badge.
- Right: session detail. Account chips, status, title, turns, "used ~N% of a
  5-hour window", clean transcript (see 5.4), attachments, continue actions:
  **Open in Ezzio terminal**, **Resume as <account>**, resume command with
  user-set extra flags, Mark read, Pin to tray, Copy command.
- Header: Sessions | Projects | Files, photos & links | Skills | Office (v2) tabs, Ctrl+K search, "used today" per
  account as % of week, live indicator.
- Groups and session management: see 5.9.

### 5.2 Built-in terminal
- Tabs, each a real Claude Code process started through a pseudo-terminal:
  `wsl.exe -d <distro> --cd <project> -- env CLAUDE_CONFIG_DIR=<dir> claude
  [--resume <id>] [extra flags]` (the env part only for non-default accounts;
  native Windows Claude Code uses the same idea without `wsl.exe`).
- Status bar from the session's status line data: folder, branch, model ·
  effort, context %, 5h/7d %, PR, time left at this pace.
- Quick-command buttons (`/usage`, `/compact`, `/context`, `/model`, `/clear`,
  `/rewind`, all commands via Ctrl+/) type the command into the terminal.
- Find bar (Ctrl+Shift+F, not Ctrl+F, which the CLI uses) with three scopes:
  Terminal scrollback, Whole session (transcript), All sessions.
- Image paste: Ctrl+V with an image saves it to the session's attachments and
  types its WSL path (for example `/mnt/d/Ezzio/attachments/...png`) into the
  prompt.
- Side panel: simple `/usage` (per-account 5h and weekly bars, "as of" time,
  warning near a limit), this session's share, plan estimate card (v2).
- Transcript tab shows the same clean transcript as the hub.
- Session files sidebar (left, toggled with a Files button): this session's
  photos (thumbnails; click to preview, Insert into prompt, Open), pastes and
  files the user attached, links from the session, and files Claude touched
  as a folder tree with
  lines added/removed (or "read", "new"). A filter box narrows the list.
  Dragging any file onto the terminal types its path into the prompt;
  clicking an edited file shows its changes. "+ Attach" adds a file to the
  session.

### 5.3 Done alerts and tray
- A session counts as done when Claude Code's `Stop` hook fires for it and the
  stop was a normal end of turn (not Ctrl+C or an error; the builder decides how
  to tell them apart from the hook input).
- Tray icon: idle bell (grey button) or unread bell (orange button) plus a
  count badge drawn at runtime; separate art for dark and light taskbars.
- Tray popover: numbered unread list ("1 · Next steps is done"), mark read,
  running and pinned sessions, account switch, 5h bars, Open Ezzio, Mark all
  read.
- Desktop notification per finished session with Open and Mark read. Open
  focuses its terminal tab if it has one, else the session in the hub.
- A session counts as read once its tab or detail has been viewed.

### 5.4 Clean transcripts (from Omnilogue)
- Collapse injected context (`<system-reminder>`, hook output) into one card.
- Show messages sent while Claude was working (stored as queued-command
  attachments, not user lines) with a chip.
- Tool calls and file edits as cards (command + exit code; file + lines
  added/removed). Sub-agent runs (`isSidechain`) in their own panel.

### 5.5 Search
- One local full-text index (SQLite FTS5) over titles, prompts, replies,
  attachment names, the message text an attachment came with, and OCR text from
  images. Tolerates typos and abbreviations (Omnilogue's approach).
- Includes prompts of deleted sessions from `history.jsonl`.

### 5.6 Attachments
- Keep a copy of every transcript in the data folder, so sessions, replies and
  search survive Claude Code's 30-day cleanup (the author has the disk space;
  author's call based on that). Ezzio does not change `cleanupPeriodDays`; it
  may only show a hint.
- Extract pasted images (base64 inside session files) and long pastes
  (`paste-cache/`) into the data folder, stored once by content hash, grouped
  per session. Kept after Claude Code deletes the transcript.
- List files Claude read or edited (paths from tool calls; not copied).
- User can attach any file to a session (drag or "+ Attach file").
- OCR: Windows built-in OCR (v1 on Windows); other platforms later.
- Settings: total size and "clear attachments older than N days".

### 5.7 Accounts
- Two ideas, kept apart:
  - **Identity**: who a session ran as, from its `session-owner` records
    (`organizationUuid`, plus `accountUuid`). Usage limits belong to the
    organisation, so badges and usage are keyed by `organizationUuid`.
  - **Login**: a config dir where Claude Code is signed in as one identity.
- An account in Ezzio = one identity, with zero or one login. Identities found
  only in old session files still get a badge and appear in search, but cannot
  be the default or a resume target until the user adds a login for them.
- Status line data is credited to an identity through its `session_id` (looked
  up in that session's file), not through the config dir, so two identities
  that once shared `~/.claude` are kept apart.
- A login = a Claude Code config dir. The first one is found at setup
  (`~/.claude`); any number can be added.
- Add account: create a new config dir (for example `~/.claude-personal`),
  offer to share the first account's skills, hooks, `CLAUDE.md` and settings
  by linking, and offer one shared sessions folder (see §11); then open a
  terminal tab running `claude` on that dir so the user signs in with Claude
  Code's own browser login. Ezzio never handles passwords or tokens.
- Sessions are attributed to accounts from their `session-owner` records
  (`accountUuid`, `organizationUuid`). The user names and colours each account;
  the badge letter is the name's first letter.
- "New sessions use" sets the default account for New session in Ezzio only.
  It does not change terminals outside Ezzio.
- Resume as <account>: opens a tab running `claude --resume <id>` on that
  account's config dir. How the session file gets there: see §11.1.

### 5.8 Usage and estimates (shown as % only)
- Source: Claude Code's status line JSON, which includes
  `rate_limits.five_hour.used_percentage`,
  `rate_limits.seven_day.used_percentage` and
  `context_window.used_percentage`. Ezzio captures the latest values per
  account; an account shows "as of <time>" until one of its sessions runs
  again.
- v1: per-account bars, context %, "time left at this pace", per-session share
  ("used ~6% of a 5-hour window"), per-project history ("sessions here usually
  use 5–15%").
- v2: plan estimate, for example "Uses about 10–15% of your 5-hour limit ·
  about 2–3% of weekly · fits (54% left)", with testing and checks shown as their
  own share. Optional `ezzio estimate <plan.md>` command and Claude Code skill,
  off by default.
- Rules: always a range; both windows; say whether it fits; "Still learning
  your limits" until there is enough data per account.
- If the status line gives no `rate_limits` (older Claude Code, or a plan
  without them), bars show "unknown" and the rest of Ezzio works as normal.
- Token counting: each assistant message's usage is counted once, from its last
  row (streamed turns repeat rows with growing `output_tokens`). The
  tokens-to-percent mapping is learned per account from status line changes.
  Usage from claude.ai or other machines makes this mapping noisy; the
  percentages themselves come straight from Claude Code.

### 5.9 Organising sessions
- **Groups**: user-made, named and coloured; a session can be in several
  groups (like labels). Add by drag, "+ Add to group", or multi-select. Groups
  appear in the sidebar with counts and work as filters in search and in Files.
- **Rename**: the new name is stored in Ezzio and searchable; the AI title stays
  as a second line. Claude Code's files are not changed (they have no custom
  title record in the author's data; the builder may add writing a title back
  to Claude Code only if Claude Code documents a format for it).
- **Archive**: hides a session from the default lists; still searchable.
- **Delete** (with confirmation): moves the transcript file to the system Recycle
  Bin / Trash and removes it from Ezzio; optional checkbox to delete its saved
  attachments too. "Hide from Ezzio only" keeps the file. Running sessions
  cannot be deleted. Works on a multi-selection.

### 5.10 Files, photos & links
- A second main view listing every attachment across sessions: photos, pastes,
  documents the user attached, and files Claude edited (as links).
- **Links**: every URL from prompts, Claude's replies and its web lookups,
  grouped by site (GitHub, Claude artifacts, docs and articles, …), each with a
  title, where it came from (You, Claude, Web lookup), session and date; Open
  and Copy. Titles come from link text in the session; Ezzio never fetches a
  link unless the user opens it (no network for this feature). Links are also
  listed in the session detail and the session files sidebar, and are covered
  by search and groups.
- Filters: type, account, group; storage used, with "Clean up older than…".
- Search covers file names, the message a file came with, and text inside
  photos (OCR); each result says why it matched.
- Actions: Open, Show in folder, Copy, Rename, Attach to another session, Add to
  group, Delete. Rename and Delete act on Ezzio's saved copy only; files in the
  user's projects are never touched.
- As built (2026-12-15): long pastes come from `history.jsonl`, which also
  covers sessions Claude Code already deleted. Photos Claude itself took or
  read are not collected. Scripts and programs are shown in their folder,
  never opened. Searching files from the Sessions search is not built yet.

### 5.11 Skills
- A third main tab, per account (account switch in its header).
- Sources: the account's own skills folder (`<config dir>/skills/*/SKILL.md`)
  and installed plugins' skills; on/off state from `skillOverrides` in that
  account's `settings.json`; usage from Skill tool calls in session files.
- Sub-tabs instead of one long list: **Used recently** (default: used in the
  last 30 days, most used first, first few rows with "Show all"), All, Yours,
  Plugins, Turned off, Unused (on but unused for 30 days: candidates to turn
  off). Search box for names and descriptions.
- Table: skill, source, times used, last used, on/off switch. Detail: full
  description, status, size it adds to each session (small/medium/large, not
  tokens), file path, recent sessions that used it; Open SKILL.md, Show in
  folder, All sessions using it.
- Turning a skill on or off edits `skillOverrides` with the same consent and
  backup rule as §6.
- Found while building (2026-12-15): Claude Code ignores `skillOverrides` for
  plugin skills, so those switch with their whole plugin (`enabledPlugins`).
  Skills synced from claude.ai are listed but switched there. Uses count both
  Skill tool calls and skills typed as `/name`.
- **Skill in use**: when a live session's file shows a Skill tool call, the
  terminal shows a small banner ("Using skill · superpowers:brainstorming ·
  started 2 min ago") and the status bar shows it; the session detail lists
  "Skills used".

### 5.12 Projects & git
- A Projects tab listing every folder where Claude Code has run (from session
  `cwd`s), plus folders the user adds.
- For each: git host (GitHub, GitLab, Bitbucket Cloud/Server, other, or none),
  the account it uses, branch, status (changed files, ahead/behind), open PRs
  where the host's CLI or token is available, and AI-setup score (5.13).
- **Which account**: worked out locally, no network. Ezzio follows the remote
  URL to its SSH `Host` alias in `~/.ssh/config` and its key (for example
  `github-personal` → `id_ed25519_github_personal`), or to an HTTPS login (gh,
  glab, credential helper). Detected git accounts are listed; the user labels
  each Personal or Work. Every project shows its account, and the detail
  explains how it was worked out.
- **Identity check**: warns when a Work repo commits with a personal email (or
  the other way round) and offers to set `user.email` for that repo only.
- **Not connected** (no git, or git with no remote): "Connect to" GitHub,
  GitLab or Bitbucket with a chosen account, repo name and visibility; runs
  `git init` if needed, creates the repo, adds the remote and pushes, showing
  each step first. Needs that host's CLI login or token; otherwise Ezzio
  explains how to add one.
- Actions: New Claude session here, Open on <host>, Fetch. No pull, push or
  force operations on existing repos from Ezzio in v1.

### 5.13 AI-ready project structure
- The standard is `docs/ai-project-structure.md`: `AGENTS.md` as the single
  cross-tool instruction file, `CLAUDE.md` that imports it, a pstack-style
  verify skill (`.claude/skills/verify-<app>/` with a `features/` map),
  `scripts/check`, `docs/specs` and `docs/plans`, and per-task decision logs
  in `.audit/<task>.tsv` (gitignored; columns ts, phase, decision, why,
  evidence, result). The verify skill and decision log follow Lauren Tan's
  pstack (MIT); credit it in the generated files.
- Each project shows which of the 5 checked pieces exist: `AGENTS.md`,
  `CLAUDE.md` importing it, verify skill with feature map, `scripts/check`,
  `.gitignore` covering `.env`, `.audit/` and local settings. "Add missing
  pieces" creates only what is missing, from templates, after a preview; it
  never overwrites existing files. The verify skill is only a skeleton until
  it has been run once end to end; Ezzio marks it "draft" until then.

### 5.14 Office view (v2)
- An optional tab showing running sessions from above as pixel-art people at
  desks, in Ezzio's own original art. Same live data as the tray and session
  list (hooks, status line, session files); no extra data or tokens.
- Each session is a desk: shirt colour = account, screen colour = state
  (green working, orange done, blue waiting for the user, red near limit,
  dark idle), a speech bubble ("typing…", "Done!" with the bell, "Needs you",
  "88% of 5h"). Sub-agents appear as small grey helpers beside the desk. An
  empty desk starts a new session.
- Click selects a desk (side panel: state, account, project, helpers, what it
  is doing, one main action such as Open terminal, Answer in terminal, Resume
  as Work); double-click opens its terminal tab.
- Options: show helpers, animate (always off when the OS asks for reduced
  motion), keep the office on top as a small window.
- **Built on Pixel Agents** (github.com/pixel-agents-hq/pixel-agents, MIT,
  TypeScript; the author likes its look). Reuse, with credit:
  - its office engine: Canvas 2D rendering, pathfinding, character state
    machines (walk to desk, sit, type, read, idle), sub-agents as their own
    characters, and its office layout format;
  - its character sprites and wardrobe, which are based on JIK-A-4's
    "MetroCity" top-down character pack (itch.io), licensed CC0 1.0;
  - its floors, walls and furniture **only after confirming their source and
    licence** (the repo has no separate asset credits); otherwise draw our own.
- Ezzio's own layer on top: shirts recoloured by account, Ezzio's bell for
  "Done!", state bubbles, the side panel and actions, and Ezzio's data (hooks,
  status line, session files) instead of Pixel Agents' event server.
- Credits go in `THIRD_PARTY_NOTICES.md` (Pixel Agents MIT notice in full;
  MetroCity CC0 credit) and in Settings › About. Track the upstream version
  copied so fixes can be pulled in later.
- Other prior art, ideas only: Pixtuoid (Rust, terminal), Claude Office
  Visualizer. Pixel Agent Desk has no clear licence: do not use.
- The mockup's office art is a placeholder; the real view uses the Pixel
  Agents style.

### 5.15 Phone companion (M6, home-screen web app)
- Ezzio on the PC can serve a phone version of its screens over the home
  Wi-Fi. The phone opens it in its browser and adds it to the home screen
  (a web app, no APK). Decided by the author 2026-12-13.
- Off by default. Turning it on shows a QR code with the address and a
  pairing key; only paired phones get in. Listens on the local network only
  and refuses connections from outside private address ranges.
- On the phone: session list, done alerts, read transcripts, mark read,
  Files/links browsing. Terminal on the phone: later, if wanted.
- Known limits to settle when planning M6:
  - Browsers only allow full web-app features (offline, installable app,
    notifications) on HTTPS. On a plain local address the home-screen icon
    works but behaves like a bookmark. Options: Ezzio creates its own local
    certificate that the phone trusts once, or the user uses Tailscale's
    HTTPS names.
  - Alerts reach the phone while the web app is open. Alerts on a locked
    phone need a push service that goes through the internet (browser
    vendor's servers) or a native app; out of scope unless the author wants
    it.

## 6. Connecting to Claude Code

Ezzio adds two things to each account's `settings.json`, only after showing
the exact change and with a backup:

1. A `Stop` hook that appends one JSON line (session id, time, stop reason,
   cwd) to `<config dir>/ezzio/events.jsonl` and prints nothing.
2. A status line wrapper: it saves the status line JSON to
   `<config dir>/ezzio/statusline/<session-id>.json` (latest only), then runs
   the user's existing status line command and passes its output through
   unchanged. With no existing command it prints nothing extra.

Ezzio watches these files (through `\\wsl.localhost` for WSL). Files rather
than a local network port, because WSL-to-Windows networking differs by setup.

Uninstalling or "Disconnect" in Settings restores the backed-up settings.

## 7. Workflow

**Install (once)**
1. Download the installer from GitHub Releases. (Unsigned at first, so Windows
   SmartScreen warns; see §11.)
2. Installer: install folder, start with Windows, desktop shortcut.
3. First-run setup:
   - Storage: pick drive and folder for Ezzio's data (default the drive with
     most free space; movable later).
   - Sources: detect WSL distros (`wsl.exe -l`) and native Windows, and find
     Claude Code config dirs; user can add folders.
   - Accounts: detect the signed-in default account; optional **+ Add account**.
   - Connect: show and apply the hook and status line changes (§6).
4. First scan in the background: index sessions, extract attachments, OCR. The
   tray shows progress.

**Daily**
5. Ezzio starts with Windows into the tray.
6. New session: pick a recent project; account comes from the default; a
   terminal tab opens.
7. Work in the tab as normal; paste screenshots; use quick commands.
8. A session finishes: tray badge, notification, tab dot. Clicking opens it and
   marks it read.
9. Closing the window minimizes to the taskbar (author's choice, 2026-12-14),
   so the taskbar button keeps its unread count; sessions keep running. Quit is
   in the tray menu and asks first if sessions are running.
10. Near a limit: the usage panel warns; Resume as <other account> continues
    the session there.
11. Next day: Ctrl+K finds any session or screenshot; Resume reopens it in a
    tab.

**Edge cases**
- Sessions started outside Ezzio (Windows Terminal, VS Code) are indexed and
  still raise done alerts through the hook, but Ezzio cannot take over their
  terminal; once closed they can be resumed in Ezzio.
- Updates: Ezzio checks GitHub Releases and asks; never restarts while sessions
  run.

## 8. Architecture

**Rust core**
- Source discovery: WSL distros, config dirs, `CLAUDE_CONFIG_DIR`, user-added
  folders.
- Session parser: JSONL records used: `session-owner`, `ai-title` (last one
  wins), user/assistant messages, `usage` (deduplicated by message id),
  `isSidechain`, attachments (queued commands, hook output), base64 images;
  plus `history.jsonl`. Reuse Omnilogue's Claude Code loader where it fits.
- Watcher: file watching over the history folders and Ezzio's event and status
  line files; must not block the UI when WSL is slow.
- Index and store: SQLite (sessions, accounts, attachments, usage samples) with
  FTS5; attachments as content-addressed files in the data folder.
- PTY manager: one pseudo-terminal per tab (ConPTY on Windows).
- Account manager, hook installer, notifier and tray, updater, OCR.

**Web UI**: TypeScript, xterm.js (with its search add-on) for the terminal.
Framework left to the builder.

**Data folder** (chosen at setup): `ezzio.db`, `attachments/`, `logs/`.
Settings live in the normal app config location.

## 9. Look

Mockup in `docs/design/mockup/`: main window, terminal screen, tray popover,
notification, first-run setup. Dark UI; Inter for text, Space Grotesk for
headings, JetBrains Mono for code. Accent orange `#E8964A`; Work blue and
Personal orange are only examples, since account colours are user-set. Icons
and logo: `assets/brand/` (desk bell whose button is the "ding" dot).

## 10. Releases

**v1**
- Windows app reading WSL and native Windows Claude Code.
- Everything in §5 except: plan estimates (5.8 v2), OCR on non-Windows.
- Installer, updater, hooks with consent, accounts, terminal, search,
  attachments, usage bars, done alerts.

**M6** (after M3)
- Phone companion web app (5.15).

**v2**
- Plan estimates and the optional `ezzio estimate` skill.
- Office view (5.14), postponed by the author in favour of the core build.
- macOS and Linux builds (keep v1 code portable: no Windows-only paths outside
  platform modules).

## 11. Risks and open questions

1. **Resume on another account.** `claude --resume <id>` only finds sessions in
   its own config dir. Plan: the first build task is a spike that tests a
   shared `projects/` folder (symlink) between two logins. If it works, offer
   it at Add account (opt-in, with a warning). If it fails or is off, Resume as
   <other account> copies the session file into that account's `projects/`
   (a fork: the original is never changed) and says so in the UI.
   **Outcome (spike, 2026-12-14):** the shared folder works: the other login
   lists the sessions, and Claude Code itself offers "Copy to <account> and
   continue", which forks to a new session id with a `derived-from` link to
   the original. Details in `docs/notes.md`.
2. **Telling a normal stop from Ctrl+C or an error** from the `Stop` hook input
   needs checking against current Claude Code.
3. **Status line fields** are documented by Claude Code but could change.
   Checked 2026-12-13: `rate_limits.five_hour|seven_day` give `used_percentage`
   and `resets_at` (Unix seconds), so the usage panel also shows reset times.
4. **Unsigned installer** triggers SmartScreen; code signing costs money.
5. **Name**: "Ezzio" had a quick check only. A pending "EZIO" application exists
   in class 9 (software). Professional clearance recommended before wide
   release.
6. **Licence**: MIT (decided, `LICENSE`). Code reused from Omnilogue (MIT) must
   keep its copyright notice, for example in `THIRD_PARTY_NOTICES.md`.
7. **Near a limit Ezzio only warns** (author's decision). It never changes the
   default account by itself; the warning offers a one-click "Use Work for new
   sessions".
8. **Privacy**: attachments and transcripts can hold secrets. Everything stays
   local; the data folder needs the same care as `~/.claude`.

## 12. Left to the builder

- UI framework, state management, styling approach.
- Exact crate choices (PTY, file watching, SQLite, OCR bindings).
- How to tell a normal stop from an interrupted one (§11.2), within the rule
  that interrupted sessions do not raise done alerts.
- Index schema, search ranking, typo tolerance method.
- How to render the tray count badge.
- Test strategy, within the rule that features are proven in the running app.
