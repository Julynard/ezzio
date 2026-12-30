# Ezzio: set up this computer (2026-12-30)

**Why:** a setup can be imported on a new computer, but WSL, Claude Code, Node.js
and the plugins still had to be installed by hand first.

**Goal:** Ezzio says what is missing and installs the latest of it, after the
person has seen the command.

## Approaches
| | Approach | Trade-off |
|---|---|---|
| **Chosen** | Run each official installer when asked | Always the latest, small installer. Needs internet. |
| B | Ship the programs inside Ezzio's installer | Works offline, but goes out of date, and Claude Code isn't ours to ship. |
| C | Only show the commands | Nothing to go wrong, but the person still does the work. |

## How it works
- **Check:** one script in the person's login shell prints marked lines. A
  program under `/mnt/` is Windows' own and doesn't count. An incomplete answer
  means "couldn't check": nothing is offered then.
- **Install:** in a terminal tab, so `sudo` can ask and errors stay readable.
  The window names what to install; the commands are made in `machine.rs`.
- **WSL** needs an administrator, so Windows asks and shows its own window.
- **Plugins** from an imported setup run one by one; one that fails doesn't stop
  the rest.
- **Setup tabs** never become sessions, never answer the trust question and never
  get `--dangerously-skip-permissions`.
- The `Fresh computer` workflow runs the same scripts on a bare Ubuntu.

## Limits
- Claude Code is installed in WSL only. On Windows itself: by hand.
- curl and git are installed only where `apt-get` is.
- nvm's version is fixed in its install address; Node.js is the latest LTS.
