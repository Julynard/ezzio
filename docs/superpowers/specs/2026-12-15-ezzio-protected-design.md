# Ezzio: protected section (approved 2026-12-15)

**Why:** Ezzio keeps copies of prompts, pastes, photos and sessions past Claude
Code's 30-day cleanup, so a key or password pasted once now stays on disk and
in search for good.

**Goal:** find them, encrypt Ezzio's copies, take them out of search, and show
them only after a PIN.

## Decided by the author
- Real protection (encryption), not a hidden screen.
- Claude Code's own files are never changed. Ezzio says where a secret is and
  advises replacing it.
- Forgotten PIN: the protected items are erased. Ezzio finds them again only
  where Claude Code's files still have them.

## Approaches
| | Approach | Trade-off |
|---|---|---|
| **Chosen** | PIN is part of the encryption; a public key seals new finds | Works while locked. A forgotten PIN loses the items. |
| B | Windows account key only, PIN guards the screen | PIN can be reset, but anything in the same Windows account gets past it. |
| C | Encrypt the whole database | Every start needs the PIN; search and alerts stop while locked. |

## How it works
- **Keys.** An X25519 key pair. The public half seals values at any time. The
  private half is encrypted with Argon2id(PIN, salt), then with Windows DPAPI
  (current user). A separate DPAPI-wrapped key makes an id for each value
  (HMAC), so a value is recognised without being readable.
- **Labels.** A secret becomes `[protected: GitHub token · 3f9a1c2b4d5e]`
  everywhere Ezzio keeps text. The id leads back to the sealed value.
- **At every read.** Claude Code's files are read again whenever they change,
  so masking happens as text comes in: titles, prompts, replies, history,
  files, links, photo text, archive copies and the transcript view.
- **Rules.** Known key formats count everywhere. `password=…` style text counts
  only in what the person typed, pasted, attached or photographed. Once known,
  a value is masked wherever it appears.
- **Photos** with a secret in their text are encrypted whole.
- **Sweep.** When the set of secrets changes, a background pass goes over the
  database and every archive copy. If it changed rows, search is optimised, the
  database is vacuumed and its log truncated, so old text doesn't linger.
- **By hand.** "Protect this" on a file or on selected transcript text;
  "Not a secret" puts the text back.
- PIN: 6 to 32 digits. Five wrong tries, then a 30 second wait. Locks again
  5 minutes after last use.

## Limits, said on screen
- Nothing is protected until a PIN is chosen.
- No defence against software running as the same Windows user.
- Claude Code's own files keep the originals.
- PDFs, Office files and photos Windows can't read are not searched for
  secrets; they can be protected by hand.

## Rules for the builder
- Never print or log a secret. Tests build fake keys at run time, so the public
  repo never holds a string in a real key format.
