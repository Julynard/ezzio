# Bellhop: notes and decisions so far (2026-12-13)

## Facts about the current setup

- Both accounts currently write to one folder: `~/.claude/projects` (WSL).
- Each session file (`*.jsonl`) has `session-owner` records with `accountUuid`
  and `organizationUuid`, so each account can be detected automatically.
- Many projects and some single sessions were used by both accounts, so a
  session can carry both badges.
- Sessions with an AI title have `{"type":"ai-title","aiTitle":"…"}` records;
  the last one wins.
- Claude Code deletes transcripts after `cleanupPeriodDays` (default 30) but
  keeps every prompt in `~/.claude/history.jsonl`.
- No `Stop` hook is configured yet. `powershell.exe` is reachable from WSL.

## Features to adopt from Omnilogue (MIT, Tauri + Rust)

Repo: https://github.com/jhlee0409/omnilogue

Must have:
1. Live refresh: watch `~/.claude/projects`; update the open session and list.
2. Ctrl+K search across titles, prompts and replies; tolerate typos and
   abbreviations.
3. Clean transcripts: collapse injected context (`<system-reminder>`, hook
   output); show messages sent while Claude was working (stored as
   queued-command attachments, not user lines).
4. Resume with custom flags per CLI and "Open in terminal".
5. Show prompts of deleted sessions from `history.jsonl`.

Nice to have:
6. Tool-call and file-edit cards.
7. Sub-agent runs in their own panel.
8. Correct token counts: a streamed turn is written as several rows with
   growing `output_tokens`; count each turn's final usage once.
9. Non-blocking WSL reads (`\\wsl.localhost\...`).

Skip: other assistants, claude.ai exports, dollar cost estimates, multi-window,
Session Board.

Possible reuse: Omnilogue's Claude Code loader is Rust and MIT-licensed; reuse
with attribution instead of rewriting the parser.

## Ours only

Done tray badge and unread count, P/W account badges, one-click account switch,
resume as a chosen account.

## Open decisions

- Build approach: Tauri 2 (recommended) vs pure Rust GUI vs minimal tray-only.
- Account switch: swap logins in one `~/.claude` vs one config dir per account
  with a shared `projects/` folder (recommended). Deferred until after the app.
