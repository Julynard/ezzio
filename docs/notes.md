# Ezzio: notes and decisions so far (2026-12-13)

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

## Spike: Stop hook input (2026-12-13, Claude Code 2.1.346)

- Hook input fields: `session_id`, `transcript_path`, `cwd`, `hook_event_name`,
  `stop_hook_active`, `last_assistant_message`, `context_window.context_window_size`,
  `effort.level`, `model`, `permission_mode`, `prompt_id`, `background_tasks`,
  `session_crons` (headless runs also send `scratchpad_dir`).
- Normal finish: `Stop` fires; the transcript's last main assistant record has
  `stop_reason: "end_turn"`.
- Interrupt with Esc: **no `Stop` event**. The transcript gets a user text
  block `[Request interrupted by user]` (or `... for tool use]`).
- Sub-agents: separate `SubagentStop` events (extra fields `agent_id`,
  `agent_transcript_path`, `agent_type`). Ezzio installs only `Stop`.
- **`Stop` also fires when the main reply ends while a background sub-agent
  is still running** (`background_tasks` has an item with `status: "running"`),
  then again when the work really ends. Ezzio raises a done alert only when
  the stop is `Done` **and** `background_running == 0`.

## Spike: status line limits (2026-12-13, Claude Code 2.1.346)

- `rate_limits.five_hour` and `rate_limits.seven_day`, each with
  `used_percentage` (integer) and `resets_at` (Unix seconds). So Ezzio can show
  "resets at 3:30 PM" as well as the percentage.
- `context_window`: `used_percentage`, `remaining_percentage`,
  `context_window_size`, `total_input_tokens`, `total_output_tokens`,
  `current_usage` (input, output, cache creation, cache read).
- Also `cost` (`total_cost_usd`, `total_duration_ms`, `total_api_duration_ms`,
  `total_lines_added`, `total_lines_removed`), `model` (`id`, `display_name`),
  `workspace` (`current_dir`, `project_dir`, `added_dirs`), `session_id`.
- The status line command runs on the live session and picks up a changed
  `statusLine.command` without a restart.

## Spike: shared projects folder (2026-12-14, Claude Code 2.1.346)

Setup: `~/.claude` logged in to account A; `~/.claude-spike` logged in to
account B, with `~/.claude-spike/projects` a symlink to `~/.claude/projects`.

- `/resume` under B lists A's sessions for the current folder. The list is
  per working folder, so start Claude in the session's folder (or pass
  `--resume <id>`).
- Opening A's session under B does not continue it. Claude Code shows
  "This session belongs to another account" with three choices: Exit, Change
  login, "Copy to <B> and continue".
- "Copy and continue" writes a **new session file with a new id** in the same
  project folder. Its `session-owner` records name B's organization, and it
  starts with a `derived-from` record:
  `{"type":"derived-from","sessions":[{"type":"claude_code_session","id":"<A's id>","via":"resume"}]}`.
  The conversation continues in the new file.
- The original keeps A as owner and gets no new messages (a few bookkeeping
  records such as `cost-state` were appended when it was opened).
- Ezzio already takes the org from `session-owner` records only, so the copy
  shows B's badge and the original keeps A's.

For M3: the shared folder is worth offering at Add account. "Resume as
<other account>" can let Claude Code do the fork itself; Ezzio should link a
copy to its original through `derived-from` instead of showing two unrelated
sessions.

## Spike: pseudo-terminal into WSL (2026-12-14, Claude Code 2.1.346)

Windows build, `portable-pty` 0.9 (ConPTY), `wsl.exe -d Ubuntu --cd /tmp -- …`:

- ConPTY first writes `ESC[6n` (cursor position request) and waits for the
  reply `ESC[<row>;<col>R` before anything else. xterm.js answers it; a raw
  reader must.
- The size given to `openpty` reaches the Linux side (`tput cols` = 100,
  `tput lines` = 30); `TERM=xterm-256color`.
- `claude` is not on the PATH of a plain `wsl.exe -- …` command (it lives in
  `~/.local/bin`, added by the login shell). `bash -lic 'exec claude'` finds it
  and gives Claude the same environment as a normal terminal.
- Claude Code's interactive screen starts and draws (bracketed paste,
  synchronized output `?2026`, focus events `?1004`, a kitty keyboard query
  `>5u` that terminals without it ignore).
