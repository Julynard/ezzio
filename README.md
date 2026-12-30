# Ezzio

![Ezzio](assets/brand/banner/social-preview-1280x640.png)

A desktop home for Claude Code. Run your sessions in tabs, see at a glance
which one is working and which one is waiting for you, and find any past
session again.

![Tabs show which session is working (dots), waiting for you (orange) or idle (green)](docs/media/tabs.gif)

**Windows** (Claude Code in WSL or on Windows itself). macOS and Linux:
coming soon. Ezzio is early (v0.1) and an independent project, not made by
or affiliated with Anthropic.

## Install

You need [Claude Code](https://docs.claude.com/en/docs/claude-code), signed in
once. Don't have it yet? Ezzio can install it in WSL for you, during its setup.

1. Download `Ezzio_<version>_x64-setup.exe` from the
   [latest release](https://github.com/Julynard/ezzio/releases/latest).
2. Run it. No administrator rights needed.
3. Follow the short setup. Ezzio finds your Claude Code sessions by itself.

**"Windows protected your PC"?** The installer isn't code-signed yet, so
Windows warns about it. Click **More info**, then **Run anyway**. The
installer is built from this repository by
[GitHub Actions](.github/workflows/release.yml).

Ezzio updates itself: when a new version is out, it offers to install it.

## What you get

**Know what each session is doing.** Every Claude Code session runs in its
own tab. Bouncing dots mean Claude is working, orange means it finished and
is waiting for you, green means idle. A desktop notification and the tray
icon tell you when a session is done, even when Ezzio is in the background.

**Find any session again.** All your sessions in one list, with clean
transcripts and full-text search (Ctrl+K). Ezzio keeps a copy of each one,
so they stay readable after Claude Code's 30-day cleanup.

![Session list with a session's latest turn](docs/media/sessions.png)

**A terminal made for Claude Code.** Buttons for common slash commands; find in
the session (Ctrl+Shift+F); paste images; Ctrl+click links; drag a tab out
into its own window. A side panel shows your plan usage and when it resets,
how full the session's context is, and your recent copies.

![Claude Code running in an Ezzio tab, with plan usage on the right](docs/media/terminal.png)

**Files, photos and links.** Every screenshot, paste and file from your
sessions in one place, and every link grouped by site. Text inside
screenshots is searchable.

![Links from all sessions, grouped by site](docs/media/links.png)

**Also:**
- **Skills:** which skills you actually use, and a switch to turn each off.
- **Projects:** every folder you used Claude Code in, with its git status.
  Start a new session there in one click.
- **Protected:** keys and passwords found in your sessions can be locked
  behind a PIN. Forget the PIN and they're gone for good.
- **Set up this computer:** Ezzio checks for WSL, Claude Code and Node.js, and
  installs the latest of what's missing once you agree. You see each command
  first and it runs in a tab.
- **Move to another computer:** export your Claude Code setup (instructions,
  settings, skills, hooks, memories, plugin list) to one file and import it on
  the next one. You pick what goes in, account by account, and see every
  change before it's made. Paths are changed to the new home folder.
- **More than one Claude account?** Ezzio shows which account each session
  used and lets you start or resume a session as either one. Optional; with
  one account you never need it.

Screenshots show made-up sample data.

**Permission prompts stay on.** Claude Code asks before it runs commands or
edits files, as usual. The **Skip permissions** switch in the header turns that
off for new tabs (`--dangerously-skip-permissions`); it is off by default.

## What it changes on your computer

- **Claude Code's `settings.json`:** Ezzio adds a `Stop` hook and a status
  line wrapper, so it knows when a session is done and what its usage is. It
  shows you the exact change first and keeps a backup. Your own status line
  keeps working.
- **Its own data folder,** chosen at setup: the search index, copies of
  transcripts, saved images and pastes.
- **An imported setup, if you ask for one:** the files you tick are written to
  your Claude Code folders. You see the changes first, and replaced files are
  copied to `~/.claude/ezzio-import-backup-<time>`.
- **Programs, if you ask for them:** WSL, Claude Code, Node.js, curl, git and
  plugins, each with its own official installer. You see the command first.
- **Nothing else.** Transcripts are only read. Your project files change only
  when you ask, after a preview.

## Privacy

Everything stays on your computer: no server, no sign-up, no telemetry.
Ezzio goes online only to check this repository for a new version, when you use
`git` or `gh` features in Projects, and when you have it install something
(from Microsoft, claude.ai, GitHub, nodejs.org, Ubuntu or a plugin's own source). It opens no network ports, so
other computers and other programs can't connect to it.

Ezzio's copies of your sessions are as private as Claude Code's own files:
other Windows users can't read them by default, but anything running as you
can. Lock your PC when you step away, and turn on device encryption (BitLocker) so a
lost laptop doesn't expose them. Keys and passwords can additionally be
locked behind a PIN in **Protected**.

A setup file made by **Export setup** never holds sign-ins or chats, and files
that seem to hold a key or password are left out. It isn't encrypted, and
memories can be private: keep the file to yourself.

## Build from source

For working on Ezzio itself (Windows).

You need [Git](https://git-scm.com), [Rust](https://rustup.rs) (stable,
MSVC), [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with "Desktop development with C++", and [Node.js](https://nodejs.org) 20.19
or newer.

```powershell
git clone https://github.com/Julynard/ezzio.git
cd ezzio\app
npm install
npm run tauri dev      # run it
npm run tauri build    # or make an installer (target\release\bundle)
```

Tests: `npm test` (in `app`) and `cargo test` (repo root). Design notes:
[`docs/`](docs/). README images come from [`scripts/media/`](scripts/media/),
which runs the app's UI with made-up data.

## License

[MIT](LICENSE). The wordmark font, Space Grotesk, is under the SIL Open Font
License 1.1 (`assets/brand/src/SpaceGrotesk-OFL.txt`). Other third-party
licenses: [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
