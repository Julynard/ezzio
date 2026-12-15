//! The protected section: secrets found in Ezzio's copies are sealed and
//! replaced by a label. Sealing needs no PIN, so it works at every read;
//! opening does. Claude Code's own files are never changed.
//!
//! Never log or print a value from here.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use chrono::{DateTime, Utc};
use crypto_box::aead::{Aead, AeadCore, KeyInit, OsRng};
use crypto_box::{PublicKey, SecretKey};
use crypto_secretbox::XSalsa20Poly1305;
use flate2::write::GzEncoder;
use flate2::Compression;
use hmac::{Hmac, Mac};
use regex::Regex;
use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::error::CoreError;
use crate::files::{store_dir, stored_path};
use crate::index::Index;
use crate::secrets::{detect, keep_apart, Found};
use crate::transcript::open_lines;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS vault (key TEXT PRIMARY KEY, value BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS secrets (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    hint TEXT NOT NULL,
    len INTEGER NOT NULL,
    roll INTEGER NOT NULL,
    manual INTEGER NOT NULL DEFAULT 0,
    -- protected, erased (known, but its value is gone) or ignored (not a secret)
    status TEXT NOT NULL,
    sealed BLOB,
    value TEXT,
    found_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS secret_places (
    secret_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    place TEXT NOT NULL,
    at TEXT,
    UNIQUE (secret_id, session_id, place)
);
CREATE TABLE IF NOT EXISTS archive_sweeps (path TEXT PRIMARY KEY, epoch INTEGER NOT NULL);
";

/// Shortest text that can be protected by hand: shorter pieces turn up inside
/// ordinary words.
const MANUAL_MIN: usize = 6;
const MANUAL_MAX: usize = 200_000;
const SEALED_EXT: &str = ".sealed";
/// Stands in an archive copy where a protected photo was.
const PHOTO_MARK: &str = "ezzio-protected:";

static LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[protected: [^\]\n]{1,60} · ([0-9a-f]{12})\]").expect("label"));

fn label(kind: &str, id: &str) -> String {
    format!("[protected: {kind} · {id}]")
}

fn lost() -> CoreError {
    CoreError::Invalid("The protected section can't be opened: its data is damaged.".into())
}

/// Text the person wrote or sent, where `password=…` counts too.
fn own(place: &str) -> bool {
    !matches!(place, "reply" | "session" | "link")
}

pub(crate) fn sealed(stored: &str) -> bool {
    stored.ends_with(SEALED_EXT)
}

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    fn run(data: &[u8], wrap: bool) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: `input` outlives the call; Windows allocates `out`, which is
        // copied and then freed once.
        unsafe {
            let (none, nul) = (std::ptr::null(), std::ptr::null_mut());
            let ok = if wrap {
                CryptProtectData(&input, none, std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, nul, std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            };
            if ok == 0 || out.pbData.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
            LocalFree(out.pbData as _);
            Some(bytes)
        }
    }
    /// Encrypts for the current Windows user.
    pub fn wrap(data: &[u8]) -> Option<Vec<u8>> {
        run(data, true)
    }
    pub fn unwrap(data: &[u8]) -> Option<Vec<u8>> {
        run(data, false)
    }
}

/// Ezzio ships for Windows; elsewhere (tests) there is no account key and the
/// PIN is the only lock.
#[cfg(not(windows))]
mod os {
    pub fn wrap(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }
    pub fn unwrap(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }
}

fn pin_key(pin: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, CoreError> {
    let mut key = Zeroizing::new([0u8; 32]);
    let cost = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|_| lost())?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, cost).hash_password_into(pin.as_bytes(), salt, key.as_mut()).map_err(|_| lost())?;
    Ok(key)
}

fn check_pin(pin: &str) -> Result<(), CoreError> {
    if !(6..=32).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CoreError::Invalid("Use 6 to 32 digits.".into()));
    }
    let b = pin.as_bytes();
    let steps: HashSet<i16> = b.windows(2).map(|w| i16::from(w[1]) - i16::from(w[0])).collect();
    if steps.len() == 1 && matches!(steps.iter().next(), Some(-1..=1)) {
        return Err(CoreError::Invalid("That PIN is too easy to guess.".into()));
    }
    Ok(())
}

/// The private key, held only while the section is open.
pub struct Unlocked(SecretKey);

impl Unlocked {
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.0.unseal(sealed).map_err(|_| lost())
    }
}

#[derive(Debug, Clone)]
struct Known {
    id: String,
    kind: String,
    len: usize,
    roll: u64,
    manual: bool,
}

/// What masking one or more texts turned up.
#[derive(Default)]
pub struct Hits {
    values: HashMap<String, (Found, String)>,
    known: Vec<Known>,
    places: HashSet<(String, &'static str)>,
}

impl Hits {
    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }
}

/// Everything needed to mask text, without the database and without the PIN.
pub struct Guard {
    mac: Zeroizing<[u8; 32]>,
    base: u64,
    known: Vec<Known>,
    /// Not secrets, with their text: labels of these turn back into it.
    ignored: HashMap<String, String>,
    /// Content keys of photos and documents encrypted whole.
    photos: HashSet<String>,
    pub epoch: i64,
    /// False when this PC can't read the keys: text is still masked, but
    /// nothing can be kept.
    records: bool,
}

impl Guard {
    fn tag(&self, data: &[u8]) -> String {
        let mut m = <Hmac<Sha256> as Mac>::new_from_slice(self.mac.as_ref()).expect("any length");
        m.update(data);
        m.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
    }

    fn id(&self, value: &str) -> String {
        self.tag(value.as_bytes())[..12].to_string()
    }

    /// Names a masked file: its plain hash would let short secrets be guessed.
    pub(crate) fn file_key(&self, bytes: &[u8]) -> String {
        self.tag(bytes)
    }

    fn roll(&self, value: &[u8]) -> u64 {
        value.iter().fold(0u64, |h, b| h.wrapping_mul(self.base).wrapping_add(u64::from(*b) + 1))
    }

    /// Known values anywhere in `text`, checked with a rolling hash first.
    fn known_in(&self, text: &str, hits: &Hits) -> Vec<Found> {
        let mut by_len: HashMap<usize, Vec<&Known>> = HashMap::new();
        for k in self.known.iter().chain(&hits.known).filter(|k| k.len <= text.len()) {
            by_len.entry(k.len).or_default().push(k);
        }
        if by_len.is_empty() {
            return Vec::new();
        }
        let b = text.as_bytes();
        let mut sums = Vec::with_capacity(b.len() + 1);
        sums.push(0u64);
        for c in b {
            sums.push(sums[sums.len() - 1].wrapping_mul(self.base).wrapping_add(u64::from(*c) + 1));
        }
        let mut out = Vec::new();
        for (len, known) in by_len {
            let shift = (0..len).fold(1u64, |p, _| p.wrapping_mul(self.base));
            for start in 0..=b.len() - len {
                let end = start + len;
                let h = sums[end].wrapping_sub(sums[start].wrapping_mul(shift));
                for k in known.iter().filter(|k| k.roll == h) {
                    let joined = |i: usize| i > 0 && i < b.len() && b[i - 1].is_ascii_alphanumeric() && b[i].is_ascii_alphanumeric();
                    // A long value is that secret even glued to a word.
                    let whole = k.manual || k.len >= 16 || !(joined(start) || joined(end));
                    if whole && text.is_char_boundary(start) && text.is_char_boundary(end) && self.id(&text[start..end]) == k.id {
                        out.push(Found { at: start..end, kind: "", name: String::new(), hint: "" });
                    }
                }
            }
        }
        out
    }

    /// Puts back the text of labels that turned out not to be secrets.
    fn restore(&self, text: &str) -> Option<String> {
        if self.ignored.is_empty() || !text.contains("[protected: ") {
            return None;
        }
        let out = LABEL.replace_all(text, |c: &regex::Captures| self.ignored.get(&c[1]).cloned().unwrap_or_else(|| c[0].to_string()));
        (out != text).then(|| out.into_owned())
    }

    /// `text` with every secret replaced by its label, or None when nothing
    /// changes. `place` says where it comes from: title, prompt, reply, paste,
    /// doc, photo, link or session.
    pub fn mask(&self, text: &str, place: &'static str, hits: &mut Hits) -> Option<String> {
        let restored = self.restore(text);
        let t = restored.as_deref().unwrap_or(text);
        let mut found = detect(t, own(place));
        found.extend(self.known_in(t, hits));
        let labels: Vec<_> = if t.contains("[protected: ") { LABEL.find_iter(t).map(|m| m.range()).collect() } else { Vec::new() };
        found.retain(|f| !labels.iter().any(|l| f.at.start < l.end && l.start < f.at.end));
        let mut out = String::new();
        let mut from = 0;
        for f in keep_apart(found) {
            let value = &t[f.at.clone()];
            let id = self.id(value);
            if self.ignored.contains_key(&id) {
                continue;
            }
            let kind = self.note(&id, value, &f, place, hits);
            out.push_str(&t[from..f.at.start]);
            out.push_str(&label(&kind, &id));
            from = f.at.end;
        }
        if from == 0 {
            return restored;
        }
        out.push_str(&t[from..]);
        Some(out)
    }

    /// Remembers a find; returns the kind its label says.
    fn note(&self, id: &str, value: &str, f: &Found, place: &'static str, hits: &mut Hits) -> String {
        hits.places.insert((id.to_string(), place));
        let known = self.known.iter().chain(&hits.known).find(|k| k.id == id).map(|k| k.kind.clone());
        let kind = known.clone().unwrap_or_else(|| if f.kind.is_empty() { "Protected text".into() } else { f.kind.into() });
        if known.is_none() {
            hits.known.push(Known { id: id.into(), kind: kind.clone(), len: value.len(), roll: self.roll(value.as_bytes()), manual: false });
        }
        hits.values.entry(id.to_string()).or_insert_with(|| (f.clone(), value.to_string()));
        kind
    }

    /// [`mask`](Self::mask) for text that was shortened to `limit` characters:
    /// a secret cut in half no longer matches, so a tail that begins one of
    /// the secrets just seen is taken out as well.
    pub fn mask_cut(&self, text: &str, place: &'static str, limit: usize, hits: &mut Hits) -> Option<String> {
        let masked = self.mask(text, place, hits);
        let t = masked.as_deref().unwrap_or(text);
        let body = t.trim_end_matches('…');
        if body.len() == t.len() && text.chars().count() < limit {
            return masked;
        }
        let mut best: Option<(usize, String)> = None;
        for (id, (f, value)) in &hits.values {
            for (n, _) in value.char_indices().filter(|(n, _)| *n >= 4) {
                if body.ends_with(&value[..n]) && best.as_ref().is_none_or(|(at, _)| body.len() - n < *at) {
                    let kind = self.known.iter().chain(&hits.known).find(|k| k.id == *id).map_or(f.kind, |k| &k.kind);
                    best = Some((body.len() - n, label(kind, id)));
                }
            }
        }
        match best {
            Some((at, l)) => Some(format!("{}{l}", &body[..at])),
            None => masked,
        }
    }

    /// Masks every string of a record. Returns whether anything changed.
    pub fn mask_json(&self, v: &mut Value, place: &'static str, hits: &mut Hits) -> bool {
        match v {
            Value::String(s) => match self.mask(s, place, hits) {
                Some(m) => {
                    *s = m;
                    true
                }
                None => false,
            },
            Value::Array(a) => a.iter_mut().fold(false, |c, x| self.mask_json(x, place, hits) | c),
            Value::Object(o) => {
                if o.get("type").and_then(Value::as_str) == Some("base64") && o.get("data").is_some_and(Value::is_string) {
                    return self.mask_photo(o);
                }
                // Claude's signed thinking is random text, never a secret.
                o.iter_mut().filter(|(k, _)| *k != "signature").fold(false, |c, (_, x)| self.mask_json(x, place, hits) | c)
            }
            _ => false,
        }
    }

    fn mask_photo(&self, o: &mut serde_json::Map<String, Value>) -> bool {
        if self.photos.is_empty() {
            return false;
        }
        let Some(data) = o.get("data").and_then(Value::as_str) else { return false };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else { return false };
        let key: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if !self.photos.contains(&key) {
            return false;
        }
        o.insert("data".into(), Value::String(format!("{PHOTO_MARK}{key}")));
        true
    }

    /// Copies session lines with their secrets masked. Returns whether any were.
    pub(crate) fn copy_lines(&self, from: &mut dyn BufRead, to: &mut dyn Write, hits: &mut Hits) -> Result<bool, CoreError> {
        let mut changed = false;
        let mut raw = Vec::new();
        loop {
            raw.clear();
            if from.read_until(b'\n', &mut raw)? == 0 {
                return Ok(changed);
            }
            match serde_json::from_slice::<Value>(&raw) {
                Ok(mut v) => {
                    if self.mask_json(&mut v, "session", hits) {
                        changed = true;
                        raw = serde_json::to_vec(&v)?;
                        raw.push(b'\n');
                    }
                }
                // Half a line, still being written.
                Err(_) => {
                    if let Some(m) = self.mask(&String::from_utf8_lossy(&raw), "session", hits) {
                        changed = true;
                        raw = m.into_bytes();
                    }
                }
            }
            to.write_all(&raw)?;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VaultState {
    /// A PIN has been chosen.
    pub has_pin: bool,
    /// Made under another Windows account or PC: nothing in it can be opened.
    pub unreadable: bool,
    pub count: u32,
    /// Known secrets whose value was erased with a forgotten PIN.
    pub erased: u32,
    /// Ezzio's copies are still being gone through.
    pub working: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SecretRow {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub hint: String,
    pub found_at: Option<DateTime<Utc>>,
    /// Where it is, newest first.
    pub places: Vec<SecretPlace>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SecretPlace {
    pub session_id: String,
    pub place: String,
    pub at: Option<DateTime<Utc>>,
}

fn parse(at: Option<String>) -> Option<DateTime<Utc>> {
    at.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|t| t.with_timezone(&Utc))
}

impl Index {
    fn vault_get(&self, key: &str) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.conn.query_row("SELECT value FROM vault WHERE key = ?1", params![key], |r| r.get(0)).optional()?)
    }

    fn vault_set(&self, key: &str, value: &[u8]) -> Result<(), CoreError> {
        self.conn.execute("INSERT INTO vault (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", params![key, value])?;
        Ok(())
    }

    fn vault_number(&self, key: &str) -> Result<i64, CoreError> {
        Ok(self.vault_get(key)?.and_then(|v| String::from_utf8(v).ok()).and_then(|s| s.parse().ok()).unwrap_or(0))
    }

    /// The set of secrets changed: Ezzio's copies need another pass.
    fn bump(&self) -> Result<(), CoreError> {
        let next = self.vault_number("epoch")? + 1;
        self.vault_set("epoch", next.to_string().as_bytes())
    }

    fn public_key(&self) -> Result<Option<PublicKey>, CoreError> {
        match self.vault_get("pub")? {
            Some(b) => Ok(Some(PublicKey::from(<[u8; 32]>::try_from(b.as_slice()).map_err(|_| lost())?))),
            None => Ok(None),
        }
    }

    /// What masks text, or None until a PIN was first chosen. Kept until the
    /// set of secrets changes.
    pub fn guard(&self) -> Result<Option<Arc<Guard>>, CoreError> {
        let Some(wrapped) = self.vault_get("mac")? else { return Ok(None) };
        let epoch = self.vault_number("epoch")?;
        if let Some(g) = self.guard.borrow().as_ref().filter(|g| g.epoch == epoch) {
            return Ok(Some(g.clone()));
        }
        let opened = os::unwrap(&wrapped).map(Zeroizing::new).and_then(|k| <[u8; 32]>::try_from(k.as_slice()).ok());
        let records = opened.is_some();
        let mac = Zeroizing::new(opened.unwrap_or([7; 32]));
        let mut guard = Guard { mac, base: 0, known: Vec::new(), ignored: HashMap::new(), photos: HashSet::new(), epoch, records };
        // Odd, so it keeps every bit of the hash.
        guard.base = u64::from_str_radix(&guard.tag(b"rolling")[..16], 16).unwrap_or(3) | 1;
        if records {
            let mut stmt = self.conn.prepare("SELECT id, kind, len, roll, manual, status, value FROM secrets")?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                let id: String = r.get(0)?;
                if r.get::<_, String>(5)? == "ignored" {
                    guard.ignored.insert(id, r.get::<_, Option<String>>(6)?.unwrap_or_default());
                } else {
                    guard.known.push(Known { id, kind: r.get(1)?, len: r.get::<_, i64>(2)? as usize, roll: r.get::<_, i64>(3)? as u64, manual: r.get(4)? });
                }
            }
        }
        let mut stmt = self.conn.prepare("SELECT DISTINCT key FROM files WHERE stored LIKE '%.sealed'")?;
        for k in stmt.query_map([], |r| r.get(0))? {
            guard.photos.insert(k?);
        }
        let guard = Arc::new(guard);
        *self.guard.borrow_mut() = Some(guard.clone());
        Ok(Some(guard))
    }

    /// Seals what masking found and notes where. Call it before writing the
    /// masked text, so a value is never dropped without being kept.
    pub fn save_hits(&self, guard: &Guard, hits: &Hits, session: &str, at: Option<DateTime<Utc>>) -> Result<(), CoreError> {
        if hits.is_empty() || !guard.records {
            return Ok(());
        }
        let key = self.public_key()?;
        let mut new = false;
        for (id, (f, value)) in &hits.values {
            let status: Option<String> = self.conn.query_row("SELECT status FROM secrets WHERE id = ?1", params![id], |r| r.get(0)).optional()?;
            let seal = || key.as_ref().map(|k| k.seal(&mut OsRng, value.as_bytes())).transpose().map_err(|_| lost());
            match status.as_deref() {
                // Found again after the PIN was forgotten.
                Some("erased") if key.is_some() => {
                    self.conn.execute("UPDATE secrets SET status = 'protected', sealed = ?2 WHERE id = ?1", params![id, seal()?])?;
                }
                Some(_) => {}
                None => {
                    let kind = guard.known.iter().chain(&hits.known).find(|k| k.id == *id).map_or(f.kind, |k| &k.kind);
                    self.conn.execute(
                        "INSERT INTO secrets (id, kind, name, hint, len, roll, status, sealed, found_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![id, kind, f.name, f.hint, value.len() as i64, guard.roll(value.as_bytes()) as i64, if key.is_some() { "protected" } else { "erased" }, seal()?, Utc::now().to_rfc3339()],
                    )?;
                    new = true;
                }
            }
        }
        for (id, place) in &hits.places {
            self.conn.execute(
                "INSERT INTO secret_places (secret_id, session_id, place, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (secret_id, session_id, place) DO UPDATE SET at = coalesce(min(at, excluded.at), at, excluded.at)",
                params![id, session, place, at.map(|t| t.to_rfc3339())],
            )?;
        }
        // Also when the set changed while this text was being read: the pass
        // that followed the change may have missed it.
        if new || self.vault_number("epoch")? != guard.epoch {
            self.bump()?;
        }
        Ok(())
    }

    pub fn vault_state(&self) -> Result<VaultState, CoreError> {
        let count = |status: &str| self.conn.query_row("SELECT count(*) FROM secrets WHERE status = ?1", params![status], |r| r.get::<_, u32>(0));
        let files: u32 = self.conn.query_row("SELECT count(*) FROM files WHERE deleted = 0 AND stored LIKE '%.sealed' AND coalesce(text, '') NOT LIKE '%[protected: %'", [], |r| r.get(0))?;
        let mac = self.vault_get("mac")?;
        let epoch = self.vault_number("epoch")?;
        Ok(VaultState {
            has_pin: self.vault_get("pub")?.is_some(),
            unreadable: mac.as_ref().is_some_and(|m| os::unwrap(m).is_none()),
            count: count("protected")? + files,
            erased: count("erased")?,
            working: mac.is_some() && (self.vault_number("swept")? != epoch || self.vault_number("purge")? != 0 || !self.unswept(epoch, 1)?.is_empty()),
        })
    }

    /// Chooses the PIN: at first, and after a forgotten one was erased.
    pub fn set_pin(&self, pin: &str) -> Result<(), CoreError> {
        check_pin(pin)?;
        if self.vault_get("pub")?.is_some() {
            return Err(CoreError::Invalid("There is a PIN already.".into()));
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        if self.vault_get("mac")?.is_none() {
            let mac = Zeroizing::new(SecretKey::generate(&mut OsRng).to_bytes());
            self.vault_set("mac", &os::wrap(mac.as_ref()).ok_or_else(lost)?)?;
        }
        let secret = SecretKey::generate(&mut OsRng);
        self.wrap_key(pin, &secret)?;
        self.vault_set("pub", secret.public_key().as_bytes())?;
        // Read Claude Code's files again: the only place an erased value can
        // still be found.
        tx.execute("UPDATE sessions SET mtime_ms = -1, indexed_at = '1970-01-01T00:00:00Z' WHERE from_archive = 0", [])?;
        tx.execute("DELETE FROM file_stamps WHERE path LIKE '%history.jsonl'", [])?;
        tx.execute("DELETE FROM file_scans", [])?;
        tx.execute("DELETE FROM archive_sweeps", [])?;
        self.bump()?;
        self.vault_set("purge", b"1")?;
        tx.commit()?;
        Ok(())
    }

    fn wrap_key(&self, pin: &str, secret: &SecretKey) -> Result<(), CoreError> {
        let salt = SecretKey::generate(&mut OsRng).to_bytes();
        let nonce = XSalsa20Poly1305::generate_nonce(&mut OsRng);
        let mut out = nonce.to_vec();
        out.extend(XSalsa20Poly1305::new(pin_key(pin, &salt)?.as_ref().into()).encrypt(&nonce, secret.to_bytes().as_slice()).map_err(|_| lost())?);
        self.vault_set("salt", &salt)?;
        self.vault_set("key", &os::wrap(&out).ok_or_else(lost)?)
    }

    pub fn unlock(&self, pin: &str) -> Result<Unlocked, CoreError> {
        let (Some(salt), Some(key)) = (self.vault_get("salt")?, self.vault_get("key")?) else { return Err(CoreError::Invalid("Choose a PIN first.".into())) };
        let key = os::unwrap(&key).filter(|k| k.len() > 24).ok_or_else(lost)?;
        let (nonce, body) = key.split_at(24);
        let open = XSalsa20Poly1305::new(pin_key(pin, &salt)?.as_ref().into()).decrypt(nonce.into(), body).map(Zeroizing::new);
        let bytes = open.map_err(|_| CoreError::WrongPin)?;
        Ok(Unlocked(SecretKey::from(<[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| lost())?)))
    }

    pub fn change_pin(&self, old: &str, new: &str) -> Result<(), CoreError> {
        check_pin(new)?;
        let Unlocked(secret) = self.unlock(old)?;
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        self.wrap_key(new, &secret)?;
        tx.commit()?;
        Ok(())
    }

    /// Forgotten PIN: every protected value and photo is deleted for good.
    /// Their labels stay, and Ezzio still recognises the values, so ones that
    /// turn up again in Claude Code's files are kept again under a new PIN.
    pub fn erase_protected(&self, data_dir: &Path) -> Result<(), CoreError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let gone: Vec<String> = tx.prepare("SELECT DISTINCT stored FROM files WHERE stored LIKE '%.sealed'")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        tx.execute("UPDATE files SET stored = NULL, text = NULL WHERE stored LIKE '%.sealed'", [])?;
        tx.execute("UPDATE secrets SET status = 'erased', sealed = NULL WHERE status = 'protected'", [])?;
        if self.vault_get("mac")?.is_some_and(|m| os::unwrap(&m).is_none()) {
            // From another PC: its values can't be recognised either.
            tx.execute("DELETE FROM secrets", [])?;
            tx.execute("DELETE FROM secret_places", [])?;
            tx.execute("DELETE FROM vault WHERE key = 'mac'", [])?;
        }
        tx.execute("DELETE FROM vault WHERE key IN ('pub', 'key', 'salt')", [])?;
        self.bump()?;
        tx.commit()?;
        for s in gone {
            remove(&stored_path(data_dir, &s))?;
        }
        Ok(())
    }

    /// What is protected, newest first.
    pub fn secrets(&self) -> Result<Vec<SecretRow>, CoreError> {
        let mut places: HashMap<String, Vec<SecretPlace>> = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT p.secret_id, p.session_id, p.place, coalesce(p.at, (SELECT max(last_activity) FROM sessions s WHERE s.id = p.session_id)) AS t
             FROM secret_places p ORDER BY t DESC, p.rowid",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            places.entry(r.get(0)?).or_default().push(SecretPlace { session_id: r.get(1)?, place: r.get(2)?, at: parse(r.get(3)?) });
        }
        let mut stmt = self.conn.prepare("SELECT id, kind, name, hint, found_at FROM secrets WHERE status = 'protected'")?;
        let rows = stmt.query_map([], |r| Ok(SecretRow { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, hint: r.get(3)?, found_at: parse(r.get(4)?), places: Vec::new() }))?;
        let mut out: Vec<SecretRow> = rows.collect::<Result<_, _>>()?;
        for s in &mut out {
            s.places = places.remove(&s.id).unwrap_or_default();
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.places.first().and_then(|p| p.at).or(s.found_at)));
        Ok(out)
    }

    pub fn reveal(&self, id: &str, key: &Unlocked) -> Result<String, CoreError> {
        let sealed: Option<Vec<u8>> = self.conn.query_row("SELECT sealed FROM secrets WHERE id = ?1 AND status = 'protected'", params![id], |r| r.get(0)).optional()?.flatten();
        let sealed = sealed.ok_or_else(|| CoreError::Invalid("That item is no longer protected.".into()))?;
        String::from_utf8(key.open(&sealed)?).map_err(|_| lost())
    }

    /// Protects a text by hand, wherever Ezzio has it. The next pass takes it out.
    pub fn protect_text(&self, text: &str, name: &str) -> Result<(), CoreError> {
        let text = text.trim();
        if text.chars().count() < MANUAL_MIN {
            return Err(CoreError::Invalid(format!("Pick at least {MANUAL_MIN} characters: anything shorter turns up inside other words.")));
        }
        if text.len() > MANUAL_MAX {
            return Err(CoreError::Invalid("That's too much text to protect at once.".into()));
        }
        let (Some(key), Some(guard)) = (self.public_key()?, self.guard()?) else { return Err(CoreError::Invalid("Choose a PIN first, under Files › Protected.".into())) };
        if !guard.records {
            return Err(lost());
        }
        if LABEL.is_match(text) {
            return Err(CoreError::Invalid("Part of that is protected already. Pick the rest without it.".into()));
        }
        let sealed = key.seal(&mut OsRng, text.as_bytes()).map_err(|_| lost())?;
        let found = detect(text, true).into_iter().find(|f| f.at == (0..text.len()));
        let (kind, hint) = found.map_or(("Protected text", ""), |f| (f.kind, f.hint));
        self.conn.execute(
            "INSERT INTO secrets (id, kind, name, hint, len, roll, manual, status, sealed, found_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 'protected', ?7, ?8)
             ON CONFLICT (id) DO UPDATE SET manual = 1, status = 'protected', sealed = excluded.sealed, value = NULL",
            params![guard.id(text), kind, name, hint, text.len() as i64, guard.roll(text.as_bytes()) as i64, sealed, Utc::now().to_rfc3339()],
        )?;
        self.bump()
    }

    /// "Not a secret": its text goes back where it was, and is left alone from now on.
    pub fn not_a_secret(&self, data_dir: &Path, id: &str, key: &Unlocked) -> Result<(), CoreError> {
        let value = self.reveal(id, key)?;
        self.conn.execute("UPDATE secrets SET status = 'ignored', sealed = NULL, value = ?2 WHERE id = ?1", params![id, value])?;
        self.conn.execute("DELETE FROM secret_places WHERE secret_id = ?1", params![id])?;
        self.bump()?;
        // A photo protected only because of this one is an ordinary photo again.
        let ignored: HashSet<String> = self.conn.prepare("SELECT id FROM secrets WHERE status = 'ignored'")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let photos: Vec<(i64, String)> =
            self.conn.prepare("SELECT id, text FROM files WHERE stored LIKE '%.sealed' AND text LIKE '%[protected: %'")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (file, text) in photos {
            if LABEL.captures_iter(&text).all(|c| ignored.contains(&c[1])) {
                self.unprotect_file(data_dir, file, key)?;
            }
        }
        Ok(())
    }

    /// Protects a saved file by hand: its text wherever Ezzio has it, or the
    /// whole file when it isn't text.
    pub fn protect_file(&self, data_dir: &Path, id: i64) -> Result<(), CoreError> {
        let place = self.file_place(data_dir, id)?;
        let path = place.saved.ok_or_else(|| CoreError::Invalid("That file isn't saved in Ezzio.".into()))?;
        let photo: bool = self.conn.query_row("SELECT kind = 'photo' FROM files WHERE id = ?1", params![id], |r| r.get(0))?;
        let text = Some(()).filter(|_| !photo).and_then(|_| fs::read(&path).ok()).and_then(|b| String::from_utf8(b).ok()).filter(|t| !sealed(&path.to_string_lossy()) && t.len() <= MANUAL_MAX && !LABEL.is_match(t));
        match text {
            Some(t) => self.protect_text(&t, &place.name),
            None => {
                self.seal_file(data_dir, id)?;
                self.conn.execute("UPDATE files SET text = '' WHERE stored = (SELECT stored FROM files WHERE id = ?1)", params![id])?;
                self.vault_set("purge", b"1")
            }
        }
    }

    /// Encrypts a saved file whole.
    pub(crate) fn seal_file(&self, data_dir: &Path, id: i64) -> Result<(), CoreError> {
        let key = self.public_key()?.ok_or_else(|| CoreError::Invalid("Choose a PIN first, under Files › Protected.".into()))?;
        let (stored, origin): (Option<String>, Option<String>) = self.conn.query_row("SELECT stored, origin FROM files WHERE id = ?1 AND deleted = 0", params![id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let stored = stored.ok_or_else(|| CoreError::Invalid("That file isn't saved in Ezzio.".into()))?;
        if sealed(&stored) {
            return Ok(());
        }
        let plain = stored_path(data_dir, &stored);
        let name = stored.clone() + SEALED_EXT;
        write_new(&stored_path(data_dir, &name), &key.seal(&mut OsRng, &fs::read(&plain)?).map_err(|_| lost())?)?;
        self.conn.execute("UPDATE files SET stored = ?2 WHERE stored = ?1", params![stored, name])?;
        self.bump()?;
        remove(&plain)?;
        remove_pasted(data_dir, origin.as_deref())
    }

    /// Stops protecting a file that was encrypted whole.
    pub fn unprotect_file(&self, data_dir: &Path, id: i64, key: &Unlocked) -> Result<(), CoreError> {
        let stored: Option<String> = self.conn.query_row("SELECT stored FROM files WHERE id = ?1 AND deleted = 0", params![id], |r| r.get(0)).optional()?.flatten();
        let Some((stored, plain)) = stored.as_ref().and_then(|s| Some((s, s.strip_suffix(SEALED_EXT)?))) else { return Ok(()) };
        let from = stored_path(data_dir, stored);
        write_new(&stored_path(data_dir, plain), &key.open(&fs::read(&from)?)?)?;
        // A photo's text was removed if it was protected by hand: read it again.
        self.conn.execute("UPDATE files SET stored = ?2, text = CASE WHEN kind = 'photo' AND text = '' THEN NULL ELSE text END WHERE stored = ?1", params![stored, plain])?;
        self.bump()?;
        remove(&from)
    }

    /// The content of a saved file. A protected one needs the section open.
    pub fn file_content(&self, path: &Path, key: Option<&Unlocked>) -> Result<Vec<u8>, CoreError> {
        let bytes = fs::read(path)?;
        if !sealed(&path.to_string_lossy()) {
            return Ok(bytes);
        }
        key.ok_or(CoreError::Locked)?.open(&bytes)
    }

    /// Takes secrets out of every row Ezzio has, after the set of secrets
    /// changed. Returns whether there was anything to do.
    pub fn sweep_rows(&self, data_dir: &Path) -> Result<bool, CoreError> {
        let Some(guard) = self.guard()? else { return Ok(false) };
        if self.vault_number("swept")? == guard.epoch {
            return Ok(false);
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let mut changed = 0;
        // Full texts first, so shortened copies of them are recognised after.
        let mut seen: HashMap<String, (Found, String)> = HashMap::new();
        let mut one = |session: &str, at: Option<DateTime<Utc>>, texts: &[(&str, &'static str, usize)]| -> Result<Option<Vec<String>>, CoreError> {
            let mut hits = Hits { values: std::mem::take(&mut seen), ..Default::default() };
            let masked: Vec<Option<String>> = texts.iter().map(|(t, place, limit)| guard.mask_cut(t, place, *limit, &mut hits)).collect();
            self.save_hits(&guard, &hits, session, at)?;
            seen = hits.values;
            Ok(masked.iter().any(Option::is_some).then(|| masked.into_iter().zip(texts).map(|(m, (t, ..))| m.unwrap_or_else(|| t.to_string())).collect()))
        };

        // FTS5 keeps deleted words in its index unless told otherwise.
        tx.execute("INSERT INTO search (search, rank) VALUES ('secure-delete', 1)", [])?;
        let rows: Vec<(i64, String, String, String)> =
            tx.prepare("SELECT rowid, session_id, kind, text FROM search")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (id, session, kind, text) in &rows {
            let place = match kind.as_str() {
                "title" | "name" => "title",
                "reply" => "reply",
                _ => "prompt",
            };
            if let Some(m) = one(session, None, &[(text, place, usize::MAX)])? {
                changed += tx.execute("UPDATE search SET text = ?2 WHERE rowid = ?1", params![id, m[0]])?;
            }
        }
        drop(rows);
        let rows: Vec<(i64, String, String, Option<String>)> =
            tx.prepare("SELECT rowid, session_id, text, at FROM history_prompts")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (id, session, text, at) in rows {
            if let Some(m) = one(&session, parse(at), &[(&text, "prompt", usize::MAX)])? {
                changed += tx.execute("UPDATE history_prompts SET text = ?2 WHERE rowid = ?1", params![id, m[0]])?;
            }
        }
        let rows: Vec<(String, String, String, String)> =
            tx.prepare("SELECT path, id, title, background FROM sessions")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (path, session, title, background) in rows {
            if let Some(m) = one(&session, None, &[(&title, "title", usize::MAX), (&background, "session", usize::MAX)])? {
                changed += tx.execute("UPDATE sessions SET title = ?2, background = ?3 WHERE path = ?1", params![path, m[0], m[1]])?;
            }
        }
        for (table, column) in [("session_meta", "name"), ("unread", "title")] {
            // The unread list has its own store, which may not exist yet.
            if !tx.prepare("SELECT 1 FROM sqlite_master WHERE name = ?1")?.exists([table])? {
                continue;
            }
            let rows: Vec<(String, String)> =
                tx.prepare(&format!("SELECT session_id, {column} FROM {table} WHERE {column} IS NOT NULL"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            for (session, text) in rows {
                if let Some(m) = one(&session, None, &[(&text, "title", usize::MAX)])? {
                    changed += tx.execute(&format!("UPDATE {table} SET {column} = ?2 WHERE session_id = ?1"), params![session, m[0]])?;
                }
            }
        }
        let rows: Vec<(i64, String, String, String)> =
            tx.prepare("SELECT rowid, session_id, url, title FROM links")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        for (id, session, url, title) in rows {
            if let Some(m) = one(&session, None, &[(&url, "link", usize::MAX), (&title, "link", 200)])? {
                changed += tx.execute("UPDATE OR REPLACE links SET url = ?2, title = ?3 WHERE rowid = ?1", params![id, m[0], m[1]])?;
            }
        }

        struct Row {
            id: i64,
            key: String,
            session: String,
            kind: String,
            name: String,
            renamed: Option<String>,
            message: String,
            text: Option<String>,
            stored: Option<String>,
            at: Option<String>,
        }
        let rows: Vec<Row> = tx
            .prepare("SELECT id, session_id, kind, name, renamed, message, text, stored, at, key FROM files WHERE deleted = 0 AND kind <> 'edited'")?
            .query_map([], |r| {
                Ok(Row { id: r.get(0)?, session: r.get(1)?, kind: r.get(2)?, name: r.get(3)?, renamed: r.get(4)?, message: r.get(5)?, text: r.get(6)?, stored: r.get(7)?, at: r.get(8)?, key: r.get(9)? })
            })?
            .collect::<Result<_, _>>()?;
        let mut old = Vec::new();
        let mut photos = Vec::new();
        for f in rows {
            let at = parse(f.at);
            let place = match f.kind.as_str() {
                "photo" => "photo",
                "paste" => "paste",
                _ => "doc",
            };
            // The whole saved text first: the searchable part may be cut short.
            if let Some(stored) = f.stored.as_ref().filter(|s| place != "photo" && !sealed(s)) {
                if let Ok(Ok(content)) = fs::read(stored_path(data_dir, stored)).map(String::from_utf8) {
                    if let Some(m) = one(&f.session, at, &[(&content, place, usize::MAX)])? {
                        // The key always follows the original content, so reading
                        // Claude Code's file again finds this row.
                        let key = match (LABEL.is_match(&content), LABEL.is_match(&m[0])) {
                            (false, _) => guard.file_key(content.as_bytes()),
                            (true, true) => f.key.clone(),
                            (true, false) => crate::files::hash(m[0].as_bytes()),
                        };
                        let ext = stored.rsplit_once('.').map_or("txt", |(_, e)| e);
                        let name = format!("{}/{key}.{ext}", &key[..2]);
                        write_new(&stored_path(data_dir, &name), m[0].as_bytes())?;
                        if tx.execute("UPDATE OR IGNORE files SET key = ?2, stored = ?3 WHERE id = ?1", params![f.id, key, name])? == 0 {
                            // This session has the masked one already.
                            tx.execute("DELETE FROM files WHERE id = ?1", params![f.id])?;
                        }
                        changed += 1;
                        if name != *stored {
                            old.push(stored.clone());
                        }
                    }
                }
            }
            let (text, renamed) = (f.text.as_deref().unwrap_or(""), f.renamed.as_deref().unwrap_or(""));
            let parts = [(text, place, crate::files::TEXT_LIMIT), (f.message.as_str(), "prompt", crate::files::MESSAGE_LIMIT), (f.name.as_str(), "title", usize::MAX), (renamed, "title", usize::MAX)];
            if let Some(m) = one(&f.session, at, &parts)? {
                changed += tx.execute(
                    "UPDATE files SET text = CASE WHEN text IS NULL THEN NULL ELSE ?2 END, message = ?3, name = ?4, renamed = CASE WHEN renamed IS NULL THEN NULL ELSE ?5 END WHERE id = ?1",
                    params![f.id, m[0], m[1], m[2], m[3]],
                )?;
                if place == "photo" && m[0] != text && LABEL.is_match(&m[0]) && f.stored.is_some_and(|s| !sealed(&s)) {
                    photos.push(f.id);
                }
            }
        }
        tx.execute("INSERT INTO search (search, rank) VALUES ('secure-delete', 0)", [])?;
        self.vault_set("swept", guard.epoch.to_string().as_bytes())?;
        if changed > 0 {
            self.vault_set("purge", b"1")?;
        }
        tx.commit()?;
        for s in old {
            let used: bool = self.conn.query_row("SELECT EXISTS (SELECT 1 FROM files WHERE stored = ?1 AND deleted = 0)", params![s], |r| r.get(0))?;
            if !used {
                remove(&stored_path(data_dir, &s))?;
            }
        }
        for id in photos {
            if self.public_key()?.is_some() {
                self.seal_file(data_dir, id)?;
            }
        }
        Ok(true)
    }

    fn unswept(&self, epoch: i64, max: u32) -> Result<Vec<(String, String)>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT s.archive_path, s.id FROM sessions s LEFT JOIN archive_sweeps a ON a.path = s.archive_path
             WHERE s.archive_path IS NOT NULL AND (a.epoch IS NULL OR a.epoch <> ?1) LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![epoch, max], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Whether an archive copy was ever made with its secrets masked.
    pub(crate) fn archive_is_masked(&self, path: &str) -> Result<bool, CoreError> {
        Ok(self.conn.prepare("SELECT 1 FROM archive_sweeps WHERE path = ?1")?.exists(params![path])?)
    }

    pub(crate) fn archive_swept(&self, path: &str, epoch: i64) -> Result<(), CoreError> {
        self.conn.execute("INSERT INTO archive_sweeps (path, epoch) VALUES (?1, ?2) ON CONFLICT (path) DO UPDATE SET epoch = excluded.epoch", params![path, epoch])?;
        Ok(())
    }

    /// Goes through up to `max` archive copies not yet checked against the
    /// current set of secrets. Returns how many were.
    pub fn sweep_archives(&self, max: u32) -> Result<usize, CoreError> {
        let Some(guard) = self.guard()? else { return Ok(0) };
        let mut done = 0;
        for (path, session) in self.unswept(guard.epoch, max)? {
            let mut hits = Hits::default();
            let file = Path::new(&path);
            match remask(file, &guard, &mut hits, |h| self.save_hits(&guard, h, &session, None)) {
                Ok(()) => {}
                Err(CoreError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                // A damaged copy can't be read for secrets or for anything else.
                Err(CoreError::Io(e)) if matches!(e.kind(), std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidData) => {}
                Err(e) => return Err(e),
            }
            self.archive_swept(&path, guard.epoch)?;
            done += 1;
        }
        Ok(done)
    }

    /// After a pass that changed rows: rewrites the database so the old text
    /// isn't left in its free space. False when something else is reading it;
    /// try again later.
    pub fn purge(&self) -> Result<bool, CoreError> {
        if self.vault_number("purge")? == 0 {
            return Ok(true);
        }
        self.conn.execute("INSERT INTO search (search) VALUES ('optimize')", [])?;
        self.conn.execute_batch("VACUUM")?;
        let busy: i64 = self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
        if busy != 0 {
            return Ok(false);
        }
        self.vault_set("purge", b"0")?;
        Ok(true)
    }

    /// A deleted session's secrets go with it, unless another place has them.
    pub(crate) fn forget_secrets(&self, sessions: &[String]) -> Result<(), CoreError> {
        for s in sessions {
            self.conn.execute(
                "DELETE FROM secrets WHERE manual = 0 AND status <> 'ignored' AND id IN (SELECT secret_id FROM secret_places WHERE session_id = ?1)
                 AND id NOT IN (SELECT secret_id FROM secret_places WHERE session_id <> ?1)",
                params![s],
            )?;
            self.conn.execute("DELETE FROM secret_places WHERE session_id = ?1", params![s])?;
        }
        Ok(())
    }
}

/// Rewrites one archive copy with its secrets masked, only when it has any.
fn remask(path: &Path, guard: &Guard, hits: &mut Hits, keep: impl FnOnce(&Hits) -> Result<(), CoreError>) -> Result<(), CoreError> {
    let before = fs::metadata(path)?.modified()?;
    if !guard.copy_lines(&mut open_lines(path)?, &mut std::io::sink(), hits)? {
        return Ok(());
    }
    keep(hits)?;
    let tmp = path.with_extension("gz.sweep");
    {
        let mut enc = GzEncoder::new(BufWriter::new(File::create(&tmp)?), Compression::default());
        guard.copy_lines(&mut open_lines(path)?, &mut enc, hits)?;
        enc.finish()?.flush()?;
    }
    File::options().write(true).open(&tmp)?.set_modified(before)?;
    // Copied again meanwhile: that copy is newer, and already masked.
    if fs::metadata(path)?.modified()? != before {
        return remove(&tmp);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn remove(path: &Path) -> Result<(), CoreError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// A screenshot pasted into a tab was also saved for Claude Code to read
/// (paste.rs). Claude has it by now; that copy goes too.
fn remove_pasted(data_dir: &Path, origin: Option<&str>) -> Result<(), CoreError> {
    let Some(name) = origin.and_then(|o| o.rsplit(['/', '\\']).next()) else { return Ok(()) };
    let stem = name.split('.').next().unwrap_or("");
    if stem.len() != 16 || !stem.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(());
    }
    let Ok(dirs) = fs::read_dir(data_dir.join("attachments")) else { return Ok(()) };
    for d in dirs.flatten().filter(|d| d.path() != store_dir(data_dir)) {
        remove(&d.path().join(name))?;
    }
    Ok(())
}
