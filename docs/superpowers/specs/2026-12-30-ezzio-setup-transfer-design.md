# Ezzio: export and import a setup (2026-12-30)

**Why:** a Claude Code setup (instructions, settings, skills, hooks, memories)
grows on one computer and has to be rebuilt by hand on the next one.

**Goal:** one file, made in Settings on one computer and imported in Settings
on another. Taking a second account (work) along is optional and never the
default.

## Approaches
| | Approach | Trade-off |
|---|---|---|
| **Chosen** | One zip file, picked and previewed in Ezzio | Moves only when asked. No server, no account. |
| B | A private git repository with an install script | Keeps computers in step, but needs git and every secret kept out by hand. |
| C | Copy all of `~/.claude` | Brings sign-ins, chats and hundreds of MB along; paths break. |

## How it works
- **A fixed list says what may travel** (`place_of` in `transfer.rs`), used for
  export and again for import. Everything else in a zip file stops the import.
- **Never in the file:** sign-ins, chats, `settings.local.json`, Ezzio's own
  hook, the "skip permissions" consent. Files that look like they hold a secret,
  by content or by name, are left out and listed without their value.
- **More than one account:** nothing is ticked until an account is picked. A
  memory belongs to the account whose folder rule covers its project, else to
  the account signed in to its folder.
- **Links:** linked skills travel as real folders. WSL is asked where they
  point, because Windows can't follow its links.
- **Import:** the old home folder becomes the new one in texts and in project
  names. `settings.json` is merged: imported values win, lists are joined, Ezzio
  stays connected. Replaced files are copied to a backup folder first. Anything
  that changed since the preview stops the whole import. Links are never
  written through.
- **Plugins** travel as a list; the commands to install them are shown.

## Limits
- One home folder per file: the first WSL one, else the first found.
- WSL to WSL or Windows to Windows, not across.
- The file isn't encrypted.
- MCP servers in `.claude.json` don't travel: that file also holds the sign-in.
- Shell files (`.bashrc`) and git settings aren't Claude Code's: not included.
