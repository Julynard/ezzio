# AI-ready project structure (any framework)

The standard layout Ezzio's "Add missing pieces" sets up. It only adds an AI
layer on top of a project; the framework's own folders (`src/`, `app/`, …) stay
exactly as the framework wants them.

The verify skill and the decision log follow Lauren Tan's pstack
(`/create-verification-skill`, `/show-me-your-work`, MIT,
github.com/cursor/plugins/tree/main/pstack), adapted from `.cursor/` to
`.claude/`. The rest is common convention, not hers.

```text
my-project/
├── AGENTS.md                     # the one instruction file every AI tool reads
├── CLAUDE.md                     # one line: @AGENTS.md  (plus Claude-only notes)
├── README.md                     # for humans: what it is, how to run it
├── .claude/
│   ├── settings.json             # shared permissions and hooks (committed)
│   ├── settings.local.json       # your personal overrides (gitignored)
│   ├── agents/                   # project sub-agents
│   └── skills/
│       └── verify-<app>/         # how to prove the app works (pstack style)
│           ├── SKILL.md          # Run · Isolate · Drive · Evidence · Cleanup
│           └── features/
│               ├── README.md     # index of user-facing features
│               └── <feature>.md  # one file per feature
├── docs/
│   ├── specs/                    # designs: what and why   (YYYY-MM-DD-topic.md)
│   └── plans/                    # step-by-step build plans (YYYY-MM-DD-topic.md)
├── scripts/
│   └── check                     # ONE command: format, lint, types, tests
├── tests/
├── .audit/                       # decision logs, one TSV per task (gitignored)
├── .env.example                  # names of settings, never real values
└── .gitignore                    # .env, .audit/, .claude/settings.local.json, build output
```

## The pieces

### AGENTS.md (keep it under ~150 lines)
The cross-tool standard (Codex, Cursor, Copilot and others). Claude Code reads
it when a folder has no `CLAUDE.md` (since v2.1.277).

1. What the project is, in two sentences.
2. How to install, run, and run `scripts/check`.
3. Where things live (point to folders; don't copy code).
4. Conventions that tools can't enforce yet.
5. Never-do list (for example: never commit `.env`, never edit generated files).
6. "To prove a change works, use the `verify-<app>` skill."

### CLAUDE.md
If both files exist, Claude Code reads only `CLAUDE.md` by default, so it
imports `AGENTS.md` instead of repeating it:

```markdown
@AGENTS.md

<!-- Claude-only notes below, if any -->
```

### Verify skill: `.claude/skills/verify-<app>/`
How an agent proves a change works in the **running app**, not just in tests.

`SKILL.md` needs YAML frontmatter (`name: verify-<app>` and a `description`
naming the app and when to use it; without it the skill never registers) and
these sections, written from this repo's real commands, with no placeholders:

- **Run**: how the app starts locally: dev command, ports, env vars, seed data,
  login.
- **Isolate**: whether two copies can run side by side; if not, say so.
- **Drive**: how to use the app like a user would (browser automation, CLI,
  API calls), with real selectors, routes or commands.
- **Evidence**: what to capture as proof (screenshots, output, rows written)
  and where it is saved. Use the real user path, not test-only shortcuts.
- **Cleanup**: stop only what the run started; keep the evidence.

The **feature map** lives in `features/`: a `README.md` index plus one file
per user-facing feature (start with the top 3–5). Each feature file has four
sections:

```markdown
## Sub-features
## How to get to it (user POV)
## Driving it with <harness>
## Gotchas
```

If a journey can't pass with the current seed data, it reports a failure and
the reason goes in Gotchas; never weaken the journey to make it pass. Run the
skill once end to end before calling it done.

### Decision log: `.audit/<task>.tsv`
A reviewable trail for long or unattended work: one row per decision, cells on
one line, evidence as a pointer (commit SHA, PR number, `file:line`, screenshot
path), never a paragraph.

```text
ts	phase	decision	why	evidence	result
2026-12-13T09:02:00Z	frame	counted the work first	know the size before a long run	commit 3a9f1c2	5 open questions found
```

Kept out of git by default. Commit a log (for example as
`docs/decisions/<task>.tsv`) only when a reviewer needs the trail to trust the
result. GitHub renders a committed TSV as a table; in a terminal use
`column -s$'\t' -t <file>.tsv`.

### docs/specs and docs/plans
Keep the "why" and the "how" out of chat history so any session or person can
pick up the work. Big decisions are explained in the spec they belong to.

### scripts/check
One command the agent always runs before saying "done". Rules that can be
checked belong here (lint rules, type checks, tests), not in prose.

## The habit that keeps it small

When you correct an agent twice for the same thing, fix it at the highest
level that works: the code's design, then types, then a lint rule or test in
`scripts/check`. Add a line to `AGENTS.md` only when nothing else can enforce
it.

## What Ezzio checks (the 5 pieces)

1. `AGENTS.md`
2. `CLAUDE.md` that imports `@AGENTS.md`
3. `.claude/skills/verify-<app>/` with a feature map
4. `scripts/check`
5. `.gitignore` covering `.env`, `.audit/` and `.claude/settings.local.json`
