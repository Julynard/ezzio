# Ezzio Projects & git — part 2 (Connect to, Add missing pieces)

Approved 2026-12-15: "templates for simple ones, Claude session for the
rest". Builds on `2026-12-15-ezzio-projects-design.md` (part 1) and follows
the not-connected card and AI-ready card of `docs/design/mockup/Projects.dc.html`.

## Why

Part 1 shows what each project is missing; part 2 fixes it from the same
screen: put a local folder on a git host, and set up the AI-ready pieces of
`docs/ai-project-structure.md`.

## Goals

- **Connect to** for a project with no remote (no git, or git without a
  remote): host buttons GitHub / GitLab / Bitbucket, account, repository
  name (the folder's name, editable), Private (default) / Public, then
  "Create repository and push".
- **Add missing pieces**: a preview of what gets written, then Ezzio writes
  the simple pieces itself and opens a Claude session for the rest.

## Non-goals

- Pull, push or force operations on repos that already have a remote.
- Creating GitLab or Bitbucket repos through their APIs (no CLI login here).
- The verify skill's "draft" mark.

## Anti-goals

- Never overwrite or change an existing file, except appending missing lines
  to `.gitignore` (shown in the preview).
- Never commit a secrets file: no first commit while an unignored `.env`,
  `.env.*` (other than `.env.example` / `.env.sample`), `*.pem`, `*.key` or
  `id_rsa*` / `id_ed25519*` file would go in.
- Never read or show a token.

## Connect to

**GitHub with `gh`:** the account list holds the `gh` login for github.com.
"Push with" picks how the remote URL signs in: an SSH alias for github.com
(first one by default), the default SSH key, or HTTPS through gh. The repo is
created under the gh login.

**GitLab, Bitbucket, or GitHub without gh:** "Create it on <host>" opens the
host's new-repository page; the person pastes the new repository's address;
Ezzio checks it points at that host.

**Steps** (each shown before anything runs, then run one at a time with ✓ or
the error; the first failure stops the rest and says what was done):

1. `git init -b main` — only without git.
2. `git add -A` and `git commit -m "First commit"` — only with no commits.
   The preview lists the files (first 200 and the count), read through a
   throwaway git dir so nothing changes before the person confirms.
3. `gh repo create <name> --private|--public` — GitHub with gh only.
4. `git remote add origin <url>`.
5. `git push -u origin HEAD`.

All run through the part 1 runner (folders and values on stdin,
`GIT_TERMINAL_PROMPT=0`), only for folders Ezzio lists as projects.

## Add missing pieces

| Piece | Who writes it |
|---|---|
| `CLAUDE.md` with `@AGENTS.md` (only when there is no `CLAUDE.md`) | Ezzio, template |
| `.gitignore` lines `.env`, `.audit/`, `.claude/settings.local.json` that aren't there yet (file created if missing) | Ezzio, appended |
| `scripts/check` (executable; runs the tests of the stacks it finds: npm, cargo, composer, pytest, go) | Ezzio, template |
| `AGENTS.md`, the verify skill with its feature map, and `@AGENTS.md` at the top of an existing `CLAUDE.md` | a Claude session |

Templates are written with `set -C` (noclobber), so an existing file is never
replaced. The Claude session opens as a new tab in the project, with the
account New session would pick, and a one-paragraph prompt built from
`docs/ai-project-structure.md` naming only the missing pieces and crediting
Lauren Tan's pstack. A checkbox (on by default) says whether to start it.

Note: the author's global gitignore ignores `AGENTS.md` and `CLAUDE.md` on
purpose; Ezzio doesn't commit them.

## Approaches considered

1. **Templates for simple pieces, Claude for the rest (chosen).** Mechanical
   files are instant; the files that must describe the real project are
   written from the code.
2. Templates for all five: generic `AGENTS.md` and a placeholder verify skill,
   against the structure guide's "no placeholders".
3. Claude for all five: slower for three files that need no judgement.

## Left to the builder

Exact prompt wording, the new-repository page URLs, CSS, toasts.
