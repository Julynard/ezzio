# Ezzio

![Ezzio](assets/brand/banner/social-preview-1280x640.png)

A desktop home for Claude Code on Windows: run your sessions in tabs, get told
when one is done, find any past session, and switch between Claude accounts.

Ezzio is an independent project. It is not made by or affiliated with
Anthropic.

**Status: early (v0.1).** It runs every day on its author's machine, on
Windows with Claude Code in WSL and natively. macOS and Linux are not
supported yet.

## What it does

### Sessions
- Every Claude Code session from your config folders (`~/.claude` and any
  others you add), with titles, clean transcripts and live updates.
- Full-text search across titles, prompts and replies (Ctrl+K), including the
  prompts of sessions Claude Code has already deleted.
- Rename, pin, archive, group (like labels), hide, or delete (to the Recycle
  Bin, after asking).
- Ezzio keeps a copy of each transcript, so old sessions stay readable and
  searchable after Claude Code's 30-day cleanup.

### Built-in terminal
- Each session runs in its own tab, a real Claude Code process.
- Each tab shows the session's own name and how it is doing: bouncing dots
  while Claude works, green when idle, orange when a turn has finished and is
  waiting for you.
- Drag a tab out of the strip to give it its own window.
- A status bar (folder, branch, model, context %, plan usage), quick-command
  buttons, all slash commands with Ctrl+/, and a find bar (Ctrl+Shift+F) that
  searches the scrollback, the whole session or all sessions.
- Paste images and text as in any terminal; right-click pastes; drop files to
  type their paths; Ctrl+click a link to open it in the browser you used last.
- A side panel with plan usage per account and your last 20 text copies.

### Done alerts
- A tray icon with an unread count, and a desktop notification when a session
  finishes its turn. Click it to jump to that session.

### Accounts
- If you use more than one Claude account, each session shows which account it
  ran on. You name and colour your accounts.
- Start new sessions as any account, resume a session as another account, and
  set rules such as "folders under `~/work` use the Work account".
- Signing in happens in Claude Code itself; Ezzio never sees passwords or
  tokens.

### Files, photos & links
- Every image, long paste and file from your sessions in one place, and every
  link, grouped by site.
- Text inside photos is searchable (Windows' built-in text recognition).
- **Protected**: keys and passwords found in your sessions can be sealed
  behind a PIN, encrypted and kept out of search. If you forget the PIN, the
  protected items are erased; there is no way to recover them.

### Skills
- Your skills and plugin skills per account: how often and when each was used,
  which are unused, and a switch to turn each on or off.

### Projects
- Every folder where Claude Code has run: git branch, changes, ahead/behind,
  open pull requests (GitHub, through `gh`), and which git account and email
  the repo uses, with a warning when they don't match.
- Start a session in a project, connect a folder to a GitHub, GitLab or
  Bitbucket repo, or add missing AI-setup files (`AGENTS.md`, `CLAUDE.md`, a
  check script) after a preview.

## What it changes on your computer

- **Claude Code settings.** To know when a session is done and what its usage
  is, Ezzio adds a `Stop` hook and a status line wrapper to each account's
  `settings.json`. It shows you the exact change first and keeps a backup.
  Your own status line keeps working: the wrapper runs it and passes its
  output through. Turning a skill on or off also edits `settings.json`, the
  same way.
- **Its own data folder**, chosen at first start: the search index, the
  copies of transcripts, and saved images and pastes.
- **Nothing else** in Claude Code's files: transcripts are only read. Files in
  your projects are only changed when you ask (for example "Add missing
  pieces"), after a preview.

## Privacy

Ezzio runs on your computer and has no server and no telemetry. It does not
fetch links you haven't clicked. It reaches the internet only to check this
repository's GitHub Releases for a new version when it starts, and through
tools you already use: `git` when you click Fetch or connect a repo, and `gh`
for pull request counts and creating GitHub repos.

## Install (Windows)

You need [Claude Code](https://docs.claude.com/en/docs/claude-code) on
Windows or in WSL, signed in at least once. Nothing else.

1. Download `Ezzio_<version>_x64-setup.exe` from the latest
   [release](https://github.com/Julynard/ezzio/releases/latest).
2. Run it. It installs for your user only, no administrator rights needed.
3. Ezzio starts and walks you through four steps: where to keep its data,
   which Claude Code folders to read, naming your accounts, and connecting to
   Claude Code (the settings change described above).

**"Windows protected your PC"**: the installer is not code-signed yet, so
Windows SmartScreen warns about it. Click **More info**, then **Run anyway**.
The installer is built from this repository's source by
[GitHub Actions](.github/workflows/release.yml) and attached to the release
as is.

**Updates**: Ezzio checks for a new version when it starts and offers to
install it. Installing closes Ezzio and the Claude Code sessions open in it,
then starts it again. Updates are signed, and Ezzio refuses one whose
signature doesn't match.

## Build from source (Windows)

For working on Ezzio itself.

### Prerequisites

Install these first:

- [Claude Code](https://docs.claude.com/en/docs/claude-code), on Windows or
  in WSL, signed in at least once
- [Git](https://git-scm.com)
- [Rust](https://rustup.rs), stable, with the MSVC toolchain (the default on
  Windows)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
  with the "Desktop development with C++" workload (Rust needs it on Windows)
- [Node.js](https://nodejs.org) 20.19 or newer (or 22.12+)
- Microsoft Edge WebView2 (already part of Windows 10 and 11)

Optional: [GitHub CLI](https://cli.github.com) (`gh`), signed in, for pull
request counts and creating GitHub repos in Projects.

### Build and run

```powershell
git clone https://github.com/Julynard/ezzio.git
cd ezzio\app
npm install
npm run tauri dev      # run it
npm run tauri build    # or make an installer (target\release\bundle)
```

Run the tests with `npm test` (in `app`) and `cargo test` (in the repo root).

## Design

- Design: [`docs/superpowers/specs/`](docs/superpowers/specs/)
- Mockups: [`docs/design/mockup/`](docs/design/mockup/)
- Notes and decisions: [`docs/notes.md`](docs/notes.md)

## License

[MIT](LICENSE). The wordmark font, Space Grotesk, is under the SIL Open Font
License 1.1 (`assets/brand/src/SpaceGrotesk-OFL.txt`). Other third-party
licenses: [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
