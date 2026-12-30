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

1. Download `Ezzio_<version>_x64-setup.exe` from the
   [latest release](https://github.com/Julynard/ezzio/releases/latest) and run
   it. No administrator rights needed.
2. Follow the short setup. Ezzio finds your Claude Code sessions by itself. No
   Claude Code yet? Ezzio can install it in WSL for you.

**"Windows protected your PC"?** The installer isn't code-signed yet. Click
**More info**, then **Run anyway**. It is built from this repository by
[GitHub Actions](.github/workflows/release.yml).

Ezzio offers new versions when they are out.

## What you get

- **See what each session is doing.** Dots: working. Orange: waiting for you.
  Green: idle. A notification tells you when one is done.
- **Find any session again.** Full-text search (Ctrl+K), also after Claude
  Code's 30-day cleanup.
- **A terminal made for Claude Code.** Command buttons, find, image paste,
  clickable links, tabs in their own window, and your plan usage.
- **Files, photos and links** from all sessions in one place, with searchable
  text in screenshots.
- **Skills and projects.** Which skills you use, with an off switch, and every
  project with its git status.
- **Protected.** Lock keys and passwords found in your sessions behind a PIN.
  Forget the PIN and they're gone for good.
- **Eight color themes,** light and dark, or one that follows Windows. Switch
  with Ctrl+Alt+T.
- **More than one Claude account,** if you have them.

![Session list with a session's latest turn](docs/media/sessions.png)

![Claude Code running in an Ezzio tab, with plan usage on the right](docs/media/terminal.png)

Screenshots show made-up sample data.

## Move to a new computer

1. **Old computer:** Settings → **Export setup…**, tick what to take, save the
   file. With more than one account, nothing is ticked until you pick one.
2. **New computer:** install Ezzio. **This computer** (in its setup and in
   Settings) installs the latest WSL, Claude Code and Node.js if they're
   missing, then helps you sign in. You see each command first.
3. Settings → **Import setup…**, open the file, check the changes, import.
4. Install your plugins with the button shown after the import.

| Moves | Doesn't move |
|---|---|
| `CLAUDE.md`, settings, skills, commands, agents, hooks, memories | Sign-ins and chats |
| The list of your plugins | Files that seem to hold a key or password (they're listed) |
| Ezzio's account names, folder rules and groups | MCP servers in `.claude.json`, `.bashrc`, git settings, SSH keys |

The file isn't encrypted and memories can be private: delete it afterwards.
Moving works from WSL to WSL, or from Windows to Windows.

## What it changes on your computer

- **Claude Code's `settings.json`:** a `Stop` hook and a wrapper around your
  status line, which keeps working. You see the change first, and a backup is
  kept.
- **Its own data folder,** chosen at setup: search index, transcript copies,
  images and pastes.
- **Only when you ask:** an imported setup (replaced files are copied to
  `~/.claude/ezzio-import-backup-<time>`), programs and plugins you have it
  install, and project files after a preview.

Transcripts are only read. Claude Code's permission prompts stay on; the **Skip
permissions** switch turns them off for new tabs.

## Privacy

No server, no sign-up, no telemetry, no open network ports. Ezzio goes online
only to look for a new version, for `git` and `gh` in Projects, and to install
what you ask for.

Its copies of your sessions are as private as Claude Code's own files: anything
running as you can read them. Lock your PC and turn on device encryption.
See also [SECURITY.md](SECURITY.md).

## Build from source

On Windows, you need [Git](https://git-scm.com), [Rust](https://rustup.rs) (stable,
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
[`docs/`](docs/).

## License

[MIT](LICENSE). The wordmark font, Space Grotesk, is under the SIL Open Font
License 1.1 (`assets/brand/src/SpaceGrotesk-OFL.txt`). Other third-party
licenses: [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
