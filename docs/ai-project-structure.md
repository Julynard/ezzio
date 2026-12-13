# AI-ready project structure (any framework)

The standard layout Ezzio's "Add missing pieces" sets up. It only adds an AI
layer on top of a project; the framework's own folders (`src/`, `app/`, …) stay
exactly as the framework wants them.

```text
my-project/
├── AGENTS.md                 # the one instruction file every AI tool reads
├── CLAUDE.md                 # one line: @AGENTS.md  (plus Claude-only notes)
├── README.md                 # for humans: what it is, how to run it
├── .claude/
│   ├── settings.json         # shared permissions and hooks (committed)
│   ├── settings.local.json   # your personal overrides (gitignored)
│   ├── skills/               # skills only this project needs
│   └── agents/               # project sub-agents
├── docs/
│   ├── specs/                # designs: what and why   (YYYY-MM-DD-topic.md)
│   ├── plans/                # step-by-step build plans (YYYY-MM-DD-topic.md)
│   ├── decisions/            # one short record per big decision (0001-….md)
│   └── features.md           # what users can do, and how to check each works
├── scripts/
│   └── check                 # ONE command: format, lint, types, tests
├── tests/
├── .env.example              # names of settings, never real values
└── .gitignore                # .env, .claude/settings.local.json, build output
```

## Why each piece

- **`AGENTS.md`** is the cross-tool standard (Codex, Cursor, Copilot and
  others). Claude Code reads it too when a folder has no `CLAUDE.md`
  (since v2.1.277).
- **`CLAUDE.md` with `@AGENTS.md`**: if both files exist, Claude Code reads
  `CLAUDE.md` by default, so it should import `AGENTS.md` rather than repeat
  it. Keep only Claude-specific notes below the import.
- **`docs/specs` and `docs/plans`** keep the "why" and the "how" out of chat
  history, so any session (or person) can pick up the work.
- **`docs/features.md`** is a feature map: each user-visible feature and how to
  prove it works. Agents use it to verify in the running app, not just in tests.
- **`scripts/check`**: one command the agent always runs before saying "done".
  Rules that can be checked belong here (lint rules, tests), not in prose.

## What goes in AGENTS.md (keep it under ~150 lines)

1. What the project is, in two sentences.
2. How to install, run, and run `scripts/check`.
3. Where things live (point to folders; don't copy code).
4. Conventions that tools can't enforce yet.
5. Never-do list (for example: never commit `.env`, never edit generated
   files).
6. Links to `docs/` for anything longer.

When you correct an agent twice for the same thing, turn the correction into a
check in `scripts/check` (a lint rule or a test) instead of adding another line
to `AGENTS.md`.
