//! The protected section, end to end: a Claude Code folder is read, and the
//! data folder is searched for the secret byte by byte.
//! Fake keys are built at run time; none is written out here.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use chrono::{DateTime, TimeDelta, Utc};
use ezzio_core::error::CoreError;
use ezzio_core::files::{store_dir, FileRow};
use ezzio_core::index::Index;
use ezzio_core::scan::scan_dir;
use ezzio_core::sources::ConfigDir;
use serde_json::{json, Value};

const PIN: &str = "481592";

fn token() -> String {
    format!("ghp_{}", "a1B2c3D4e5F6".repeat(3))
}
fn password() -> String {
    ["Tr0ub4dor", "3x"].join("&")
}
fn photo() -> Vec<u8> {
    b"not really a png, but its own bytes".to_vec()
}

struct World {
    tmp: tempfile::TempDir,
    index: Index,
    cfg: ConfigDir,
    now: DateTime<Utc>,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("claude");
        fs::create_dir_all(root.join("projects/-home-dev-shop")).unwrap();
        fs::create_dir_all(tmp.path().join("data")).unwrap();
        let index = Index::open(&tmp.path().join("data/ezzio.db")).unwrap();
        let w = World { index, cfg: ConfigDir { path: root, label: "t".into() }, now: Utc::now(), tmp };
        w.session("s1", &format!("deploy with DB_PASSWORD={} please", password()));
        let paste = format!("DB_PASSWORD={}\nGH={}\nkeep this line", password(), token());
        let lines = [
            json!({"display":format!("password: {}", password()),"pastedContents":{},"project":"/home/dev/shop","sessionId":"s1","timestamp":1764579600000i64}),
            json!({"display":"look at [Pasted text #1 +3 lines]","pastedContents":{"1":{"id":1,"type":"text","content":paste}},"project":"/home/dev/shop","sessionId":"s1","timestamp":1764579700000i64}),
        ];
        fs::write(w.cfg.path.join("history.jsonl"), lines.map(|l| l.to_string() + "\n").concat()).unwrap();
        w
    }

    fn data(&self) -> PathBuf {
        self.tmp.path().join("data")
    }

    fn source(&self, id: &str) -> PathBuf {
        self.cfg.path.join(format!("projects/-home-dev-shop/{id}.jsonl"))
    }

    fn session(&self, id: &str, prompt: &str) {
        let at = |m: u32| format!("2026-12-01T09:{m:02}:00Z");
        let img = base64::engine::general_purpose::STANDARD.encode(photo());
        let rows = [
            json!({"type":"user","sessionId":id,"cwd":"/home/dev/shop","timestamp":at(1),"message":{"role":"user","content":[{"type":"text","text":prompt},{"type":"image","source":{"type":"base64","media_type":"image/png","data":img}}]}}),
            json!({"type":"assistant","sessionId":id,"timestamp":at(2),"message":{"role":"assistant","content":[{"type":"text","text":format!("I used {} and it worked", password())},{"type":"tool_use","id":"t","name":"Bash","input":{"command":"cat .env"}}],"stop_reason":"end_turn"}}),
            json!({"type":"user","sessionId":id,"timestamp":at(3),"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":format!("TOKEN \"{}\"", token())}]}}),
        ];
        fs::write(self.source(id), rows.iter().map(|r| r.to_string() + "\n").collect::<String>()).unwrap();
    }

    fn read(&mut self) {
        self.now += TimeDelta::minutes(5);
        scan_dir(&self.index, &self.data().join("archive"), &self.cfg, self.now).unwrap();
        while self.index.scan_files(&self.data(), 9, self.now).unwrap() > 0 {}
        self.index.scan_pastes(&self.data(), &self.cfg.path, self.now).unwrap();
        self.sweep();
    }

    fn sweep(&self) {
        while self.index.sweep_rows(&self.data()).unwrap() || self.index.sweep_archives(5).unwrap() > 0 {}
        assert!(self.index.purge().unwrap());
        assert!(!self.index.vault_state().unwrap().working);
    }

    /// Files under the data folder that hold `needle`, archives unpacked.
    fn holding(&self, needle: &[u8]) -> Vec<String> {
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            for e in fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() { walk(&e.path(), out) } else { out.push(e.path()) }
            }
        }
        let mut all = Vec::new();
        walk(&self.data(), &mut all);
        all.into_iter()
            .filter(|p| {
                let mut b = fs::read(p).unwrap();
                if p.extension().is_some_and(|e| e == "gz") {
                    let mut t = Vec::new();
                    flate2::read::GzDecoder::new(&b[..]).read_to_end(&mut t).unwrap();
                    b = t;
                }
                b.windows(needle.len()).any(|w| w == needle)
            })
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn files(&self, kind: &str) -> Vec<FileRow> {
        self.index.files("", None).unwrap().into_iter().filter(|f| f.kind == kind).collect()
    }

    fn id_of(&self, value: &str) -> String {
        let key = self.index.unlock(PIN).unwrap();
        let all = self.index.secrets().unwrap();
        let hit = all.iter().find(|s| self.index.reveal(&s.id, &key).unwrap() == value);
        hit.map(|s| s.id.clone()).unwrap_or_default()
    }
}

#[test]
fn nothing_changes_until_a_pin_is_chosen() {
    let mut w = World::new();
    w.read();
    assert!(!w.index.vault_state().unwrap().has_pin);
    assert!(!w.holding(password().as_bytes()).is_empty());
    assert!(matches!(w.index.unlock(PIN), Err(CoreError::Invalid(_))));
    for bad in ["12345", "12345a", "111111", "123456", "654321"] {
        assert!(w.index.set_pin(bad).is_err(), "{bad}");
    }
}

#[test]
fn what_was_kept_before_the_pin_is_taken_out_everywhere() {
    let mut w = World::new();
    w.read();
    // Claude Code deleted this one: only Ezzio's copy is left.
    w.session("old", &format!("the password is {}", password()));
    w.read();
    fs::remove_file(w.source("old")).unwrap();
    w.read();
    w.index.set_pin(PIN).unwrap();
    w.read();
    assert_eq!(w.holding(password().as_bytes()), Vec::<String>::new());
    assert_eq!(w.holding(token().as_bytes()), Vec::<String>::new());
    assert!(w.index.search("Tr0ub4dor", 9).unwrap().is_empty());
    assert!(!w.index.search("deploy with", 9).unwrap().is_empty(), "the rest is still found");

    let (p, t) = (w.id_of(&password()), w.id_of(&token()));
    let all = w.index.secrets().unwrap();
    assert_eq!(all.len(), 2, "each secret once");
    let find = |id: &str| all.iter().find(|s| s.id == id).unwrap();
    assert_eq!((find(&p).kind.as_str(), find(&p).hint.as_str()), ("Password", ""));
    assert_eq!(find(&t).kind, "GitHub token");
    assert!(find(&p).places.iter().any(|x| x.session_id == "old"));
    assert!(find(&p).places.iter().any(|x| x.place == "paste"));

    let paste = &w.files("paste")[0];
    let saved = w.index.file_place(&w.data(), paste.id).unwrap().saved.unwrap();
    assert_eq!(fs::read_to_string(saved).unwrap(), format!("DB_PASSWORD=[protected: Password · {p}]\nGH=[protected: GitHub token · {t}]\nkeep this line"));
    // Claude Code's own files are as they were.
    assert!(fs::read_to_string(w.source("s1")).unwrap().contains(&token()));
}

#[test]
fn reading_again_keeps_it_out_and_adds_no_copies() {
    let mut w = World::new();
    w.index.set_pin(PIN).unwrap();
    w.read();
    assert_eq!(w.holding(password().as_bytes()), Vec::<String>::new());
    let row = w.files("paste")[0].id;
    w.index.delete_files(&w.data(), &[row]).unwrap();
    w.session("s1", &format!("again DB_PASSWORD={}", password()));
    let h = w.cfg.path.join("history.jsonl");
    fs::write(&h, fs::read_to_string(&h).unwrap() + "{}\n").unwrap();
    w.read();
    assert!(w.files("paste").is_empty(), "a deleted paste stays deleted");
    assert_eq!(w.files("photo").len(), 1);
    assert_eq!(w.holding(password().as_bytes()), Vec::<String>::new());
}

#[test]
fn a_deleted_paste_stays_deleted_when_the_pin_comes_later() {
    let mut w = World::new();
    w.read();
    w.index.delete_files(&w.data(), &[w.files("paste")[0].id]).unwrap();
    w.index.set_pin(PIN).unwrap();
    w.read();
    assert!(w.files("paste").is_empty());
}

#[test]
fn only_the_right_pin_opens_it() {
    let mut w = World::new();
    w.index.set_pin(PIN).unwrap();
    w.read();
    assert!(matches!(w.index.unlock("481593"), Err(CoreError::WrongPin)));
    assert!(w.index.set_pin("907134").is_err(), "a PIN can't be replaced without the old one");
    assert!(w.index.change_pin("481593", "907134").is_err());
    w.index.change_pin(PIN, "907134").unwrap();
    assert!(w.index.unlock(PIN).is_err());
    let key = w.index.unlock("907134").unwrap();
    let values: Vec<String> = w.index.secrets().unwrap().iter().map(|s| w.index.reveal(&s.id, &key).unwrap()).collect();
    assert!(values.contains(&password()) && values.contains(&token()));
}

#[test]
fn a_photo_with_a_secret_is_encrypted_whole() {
    let mut w = World::new();
    w.index.set_pin(PIN).unwrap();
    w.read();
    let (key, path) = w.index.next_unread_photo(&w.data()).unwrap().unwrap();
    w.index.set_photo_text(&w.data(), &key, &format!("Login password: {}", password())).unwrap();
    w.sweep();
    assert!(!path.exists());
    assert!(w.files("photo")[0].locked);
    let encoded = base64::engine::general_purpose::STANDARD.encode(photo());
    assert_eq!(w.holding(&photo()), Vec::<String>::new());
    assert_eq!(w.holding(encoded.as_bytes()), Vec::<String>::new(), "also out of the session copy");

    let saved = w.index.file_place(&w.data(), w.files("photo")[0].id).unwrap().saved.unwrap();
    assert!(matches!(w.index.file_content(&saved, None), Err(CoreError::Locked)));
    let open = w.index.unlock(PIN).unwrap();
    assert_eq!(w.index.file_content(&saved, Some(&open)).unwrap(), photo());

    // The same photo sent again is never saved in the open.
    w.session("s2", "same picture");
    w.read();
    assert!(w.files("photo").iter().all(|f| f.locked));
    assert_eq!(w.holding(&photo()), Vec::<String>::new());

    // Not a secret after all: an ordinary photo again.
    w.index.not_a_secret(&w.data(), &w.id_of(&password()), &open).unwrap();
    w.sweep();
    assert!(w.files("photo").iter().all(|f| !f.locked));
    assert_eq!(w.holding(&photo()).len(), 1);
}

#[test]
fn a_forgotten_pin_erases_and_claude_codes_files_bring_back_what_they_have() {
    let mut w = World::new();
    w.session("old", "my api_key: 0ldK3yOnlyHere9");
    w.index.set_pin(PIN).unwrap();
    w.read();
    let (key, _) = w.index.next_unread_photo(&w.data()).unwrap().unwrap();
    w.index.set_photo_text(&w.data(), &key, &format!("password: {}", password())).unwrap();
    fs::remove_file(w.source("old")).unwrap();
    w.read();
    assert_eq!(w.index.secrets().unwrap().len(), 3);
    let id = w.id_of(&password());

    w.index.erase_protected(&w.data()).unwrap();
    w.read();
    assert!(w.index.secrets().unwrap().is_empty());
    assert!(w.index.unlock(PIN).is_err());
    assert!(w.files("photo").is_empty());
    assert!(!fs::read_dir(store_dir(&w.data())).unwrap().flatten().any(|d| fs::read_dir(d.path()).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "sealed"))));
    assert_eq!(w.holding(password().as_bytes()), Vec::<String>::new(), "still kept out meanwhile");

    w.index.set_pin("907134").unwrap();
    w.read();
    let open = w.index.unlock("907134").unwrap();
    assert_eq!(w.index.reveal(&id, &open).unwrap(), password());
    assert_eq!(w.index.secrets().unwrap().len(), 2, "the one Claude Code deleted is lost");
    assert_eq!(w.index.vault_state().unwrap().erased, 1);
    assert_eq!(w.files("paste").len(), 1);
    assert_eq!(w.files("photo").len(), 1, "the photo is back, to be read again");
    assert!(w.index.next_unread_photo(&w.data()).unwrap().is_some());
}

#[test]
fn not_a_secret_puts_the_text_back() {
    let mut w = World::new();
    w.index.set_pin(PIN).unwrap();
    w.read();
    let open = w.index.unlock(PIN).unwrap();
    for v in [password(), token()] {
        w.index.not_a_secret(&w.data(), &w.id_of(&v), &open).unwrap();
    }
    w.read();
    assert!(w.index.secrets().unwrap().is_empty());
    assert_eq!(w.holding(b"[protected: "), Vec::<String>::new());
    assert!(!w.index.search("Tr0ub4dor", 9).unwrap().is_empty());
    // Read again from Claude Code: no second entry, and it stays in the open.
    fs::write(w.cfg.path.join("history.jsonl"), fs::read_to_string(w.cfg.path.join("history.jsonl")).unwrap() + "{}\n").unwrap();
    w.read();
    assert_eq!(w.files("paste").len(), 1);
    assert!(w.index.secrets().unwrap().is_empty());
}

#[test]
fn text_and_files_can_be_protected_by_hand() {
    let mut w = World::new();
    w.session("s1", "the door code word is bluefalcon for now");
    assert!(w.index.protect_text("bluefalcon", "").is_err(), "needs a PIN");
    w.index.set_pin(PIN).unwrap();
    w.read();
    assert!(w.index.protect_text("is", "").is_err());
    w.index.protect_text(" bluefalcon ", "").unwrap();
    w.sweep();
    assert_eq!(w.holding(b"bluefalcon"), Vec::<String>::new());
    w.session("s1", "bluefalcon still");
    w.read();
    assert_eq!(w.holding(b"bluefalcon"), Vec::<String>::new());

    let id = w.files("photo")[0].id;
    w.index.protect_file(&w.data(), id).unwrap();
    w.sweep();
    assert!(w.files("photo")[0].locked);
    let open = w.index.unlock(PIN).unwrap();
    w.index.unprotect_file(&w.data(), id, &open).unwrap();
    assert!(!w.files("photo")[0].locked);
}

#[test]
fn a_secret_cut_off_in_a_title_goes_too() {
    let mut w = World::new();
    w.session("s1", &format!("{} password={}{}", "please fix the deploy on staging", password(), "LongTail7".repeat(12)));
    w.read();
    let before = w.index.get("s1").unwrap().unwrap().title;
    assert!(before.contains("Tr0ub"), "the test needs a cut title: {before}");
    w.index.set_pin(PIN).unwrap();
    w.read();
    let after = w.index.get("s1").unwrap().unwrap().title;
    assert!(after.contains("[protected: Password") && !after.contains("Tr0ub"), "{after}");
}

#[test]
fn a_shown_transcript_is_masked_and_forgetting_a_session_drops_its_secrets() {
    let mut w = World::new();
    w.index.set_pin(PIN).unwrap();
    w.session("only", "my api_key: 0nlyInTh1sOne");
    w.read();
    let mut v: Value = json!({"text": format!("x {} y", token())});
    let g = w.index.guard().unwrap().unwrap();
    assert!(g.mask_json(&mut v, "session", &mut Default::default()));
    assert!(!v.to_string().contains(&token()));
    let n = w.index.secrets().unwrap().len();
    w.index.forget(&["only".into()]).unwrap();
    assert_eq!(w.index.secrets().unwrap().len(), n - 1);
}
