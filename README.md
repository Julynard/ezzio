# Ezzio

Tray app and session hub for Claude Code: done alerts, session history,
one-click account switch.

Status: **design stage**. No app code yet.

Ezzio is an independent project. It is not made by or affiliated with
Anthropic.

## What it does

- **Session hub**: browse and search your recent Claude Code sessions, with
  titles and transcripts, read from `~/.claude/projects` and updated live.
- **Done alerts**: a tray icon with an unread count, and a desktop
  notification when a session finishes ("1 · Next steps is done").
- **Account badges**: if you use more than one Claude account, each session
  shows which account(s) it ran on. Accounts are detected from the session
  files; you name and colour them.
- **One-click account switch** for new sessions, and **Resume as <account>**
  for an existing one.
- **Prompts of deleted sessions**: Claude Code removes old transcripts, but
  keeps your prompts in `~/.claude/history.jsonl`; Ezzio still shows them.

## Platforms (planned)

Windows (including Claude Code running in WSL), macOS and Linux.

## Design

- Mockup source files: [`docs/design/mockup/`](docs/design/mockup/)
- Research notes and decisions so far: [`docs/notes.md`](docs/notes.md)

## Planned stack

Tauri 2: a Rust core (session parsing, file watching, tray, notifications,
account switching) with a web UI. Not final until the design doc is approved.

## License

[MIT](LICENSE). The wordmark font, Space Grotesk, is under the SIL Open Font
License 1.1 (`assets/brand/src/SpaceGrotesk-OFL.txt`).
