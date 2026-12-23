# Security

## Report a problem privately

Please don't open a public issue for a security problem. Use
[**Report a vulnerability**](https://github.com/Julynard/ezzio/security/advisories/new)
instead: only the maintainer can see it. You need a GitHub account.

Say what happens, how to reproduce it, and your Ezzio and Windows versions.
**Don't include real transcripts, keys or passwords**; made-up data is enough.

Ezzio is maintained by one person in their spare time, so there is no
guaranteed response time. You're welcome to be credited in the release notes.

## Supported versions

Only the [latest release](https://github.com/Julynard/ezzio/releases/latest)
gets fixes. Ezzio offers updates by itself.

## What counts

Especially useful to hear about:

- Text shown in a terminal, transcript, link or file name that makes Ezzio run
  a program or command.
- Protected keys or passwords readable without the PIN, or left behind in
  Ezzio's search, logs or saved copies.
- Ezzio sending your data anywhere, or accepting connections.
- An update that installs without a valid signature.
- Ezzio changing or deleting files you didn't ask it to.

Known limits, not vulnerabilities:

- Programs running as your Windows user can read Ezzio's copies of your
  sessions, just as they can read Claude Code's own files. Protected items are
  encrypted, but can't be kept from software that watches you type the PIN.
- With **Skip permissions** on, Claude Code acts without asking. It is off by
  default.
- The installer isn't code-signed yet, so Windows warns about it.

Problems in Claude Code itself go to
[Anthropic](https://www.anthropic.com/responsible-disclosure-policy).
