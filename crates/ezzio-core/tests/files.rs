use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use chrono::{DateTime, Duration, TimeZone, Utc};
use ezzio_core::files::{extract, extract_pastes, find_links, host, store_dir};
use ezzio_core::index::{FileStamp, Index, IndexedSession};
use serde_json::{json, Value};

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

fn at(min: u32) -> String {
    format!("2026-12-01T09:{min:02}:00Z")
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 9, 0, 0).unwrap()
}

fn image(data: &str) -> Value {
    json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":b64(data)}})
}

/// A session with everything: photos, a queued photo, a document, edits, links.
fn rows() -> Vec<Value> {
    let user = |min: u32, content: Value| json!({"type":"user","timestamp":at(min),"message":{"role":"user","content":content}});
    let claude = |min: u32, content: Value| json!({"type":"assistant","timestamp":at(min),"message":{"role":"assistant","content":content}});
    let edit = |id: &str, path: &str| json!({"type":"tool_use","id":id,"name":"Edit","input":{"file_path":path}});
    let done = |min: u32, id: &str, result: Value, err: bool| json!({"type":"user","timestamp":at(min),"toolUseResult":result,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"is_error":err}]}});
    vec![
        user(1, json!([{"type":"text","text":"[Image #1] [Image #2] the invoice page looks off"}, image("one"), image("two")])),
        json!({"type":"user","isMeta":true,"timestamp":at(1),"message":{"role":"user","content":[{"type":"text","text":"[Image: source: /tmp/{EC9E-11}.png]"},{"type":"text","text":"[Image: source: /home/dev/mobile view.png]"}]}}),
        json!({"type":"attachment","timestamp":at(2),"attachment":{"type":"queued_command","prompt":[{"type":"text","text":"and this [Image #3]"}, image("three"), image("one")]}}),
        json!({"type":"attachment","timestamp":at(3),"attachment":{"type":"file","filename":"/home/dev/shop/notes.md","content":{"type":"text","file":{"content":"Invoice rules"}}}}),
        json!({"type":"attachment","timestamp":at(3),"attachment":{"type":"file","filename":"/home/dev/.claude/projects/x/memory/a.md","content":{"type":"text","file":{"content":"private"}}}}),
        claude(4, json!([{"type":"text","text":"See [Queues](https://laravel.com/docs/queues) and https://github.com/acme/shop/pull/12."}, edit("e1", "/home/dev/shop/app.php"), edit("e2", "/home/dev/shop/app.php"), edit("e3", "/home/dev/shop/bad.php"), {"type":"tool_use","id":"w","name":"WebSearch","input":{}}])),
        done(5, "e1", json!({"structuredPatch":[{"lines":["+a","+b","-c"," d"]}]}), false),
        done(6, "e2", json!({"structuredPatch":[{"lines":["+x"]}]}), false),
        done(6, "e3", json!("Error"), true),
        done(7, "w", json!({"query":"q","results":[{"content":[{"title":"Laravel - Queues","url":"https://laravel.com/docs/queues"},{"title":"Other","url":"https://other.dev/a"}]},"text"]}), false),
        user(8, json!("look at https://github.com/acme/shop/issues/40 not http://localhost:3000")),
        json!({"type":"user","isSidechain":true,"timestamp":at(9),"message":{"role":"user","content":[image("hidden")]}}),
    ]
}

fn write_session(dir: &Path, id: &str, rows: &[Value]) -> PathBuf {
    let p = dir.join(format!("{id}.jsonl"));
    fs::write(&p, rows.iter().map(|r| r.to_string() + "\n").collect::<String>()).unwrap();
    p
}

fn indexed(index: &Index, id: &str, path: &Path, mtime: i64) {
    let s = IndexedSession {
        id: id.into(), config_dir: "cfg".into(), path: path.to_string_lossy().into_owned(), archive_path: None, from_archive: false,
        project: "p".into(), cwd: None, title: "t".into(), title_is_ai: false, org_ids: vec![], started_at: None, last_activity: None,
        prompts: 1, waiting_on_claude: false, background: vec![], current_skill: None, skills_used: vec![], skill_uses: Default::default(),
        stamp: FileStamp { mtime_ms: mtime, size: fs::metadata(path).unwrap().len() },
    };
    index.upsert_session(&s, now()).unwrap();
}

fn setup() -> (tempfile::TempDir, Index) {
    let t = tempfile::tempdir().unwrap();
    let index = Index::open(&t.path().join("ezzio.db")).unwrap();
    let p = write_session(t.path(), "s1", &rows());
    indexed(&index, "s1", &p, 5);
    (t, index)
}

#[test]
fn finds_photos_documents_and_edited_files() {
    let t = tempfile::tempdir().unwrap();
    let x = extract(&write_session(t.path(), "s1", &rows())).unwrap();
    let got: Vec<(&str, &str, &str)> = x.files.iter().map(|f| (f.kind, f.name.as_str(), f.message.as_str())).collect();
    assert_eq!(got.len(), 5, "{got:?}");
    // A clipboard id isn't a name; "mobile view.png" is. The same photo twice is one.
    assert!(got[0].1.starts_with("Screenshot 2026-12-01"));
    assert_eq!(got[0].2, "the invoice page looks off");
    assert_eq!(got[1], ("photo", "mobile view.png", "the invoice page looks off"));
    assert_eq!((got[2].0, got[2].2), ("photo", "and this"));
    assert_eq!((got[3].0, got[3].1), ("doc", "notes.md"));
    assert_eq!((got[4].0, got[4].1), ("edited", "app.php"));
    let edited = &x.files[4];
    assert_eq!((edited.added, edited.removed, edited.content.is_none()), (3, 1, true));
}

#[test]
fn collects_links_with_titles_and_who_gave_them() {
    let t = tempfile::tempdir().unwrap();
    let x = extract(&write_session(t.path(), "s1", &rows())).unwrap();
    let got: Vec<(&str, &str, &str)> = x.links.iter().map(|l| (l.url.as_str(), l.title.as_str(), l.source)).collect();
    assert_eq!(
        got,
        vec![
            ("https://laravel.com/docs/queues", "Queues", "claude"),
            ("https://github.com/acme/shop/pull/12", "", "claude"),
            ("https://other.dev/a", "Other", "web"),
            ("https://github.com/acme/shop/issues/40", "", "you"),
        ]
    );
}

#[test]
fn link_edges() {
    let urls = |t: &str| find_links(t).into_iter().map(|(u, _)| u).collect::<Vec<_>>();
    assert_eq!(urls("(see https://a.dev/x_(y)), **https://b.dev/**"), ["https://a.dev/x_(y)", "https://b.dev/"]);
    assert_eq!(urls("`https://c.dev/a` <https://d.dev> \"https://e.dev/?q=1&r=2\""), ["https://c.dev/a", "https://d.dev", "https://e.dev/?q=1&r=2"]);
    assert_eq!(urls("```sh\ncurl https://in-code.dev\n```\nhttps://after.dev http httpd"), ["https://after.dev"]);
    assert_eq!(find_links("[https://f.dev](https://f.dev)")[1], ("https://f.dev".into(), String::new()));
    assert_eq!(host("https://me:pw@Host.dev:8080/x"), "Host.dev");
    // Text with letters of more than one byte is cut safely.
    assert_eq!(urls("café → https://é.dev/ü…"), ["https://é.dev/ü"]);
}

#[test]
fn pastes_come_from_the_prompt_history() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir(t.path().join("paste-cache")).unwrap();
    fs::write(t.path().join("paste-cache").join("abc123.txt"), "from the cache\nline two").unwrap();
    let row = |id: &str, p: Value| json!({"display":"why does [Pasted text #1 +2 lines] fail?","sessionId":id,"timestamp":1_796_000_000_000i64,"project":"/p","pastedContents":{"1":p}}).to_string();
    let rows = [
        row("s1", json!({"id":1,"type":"text","content":"inline"})),
        row("s2", json!({"id":1,"type":"text","contentHash":"abc123"})),
        row("s3", json!({"id":1,"type":"text","contentHash":"gone"})),
        row("s4", json!({"id":1,"type":"text","contentHash":"../../secret"})),
    ];
    fs::write(t.path().join("history.jsonl"), rows.join("\n")).unwrap();
    let got = extract_pastes(t.path()).unwrap();
    let brief: Vec<(&str, &str, &str)> = got.iter().map(|(s, f)| (s.as_str(), f.name.as_str(), f.message.as_str())).collect();
    assert_eq!(brief, vec![("s1", "Pasted text · 1 line", "why does fail?"), ("s2", "Pasted text · 2 lines", "why does fail?")]);
}

#[test]
fn scan_saves_once_and_reads_again_only_when_changed() {
    let (t, index) = setup();
    let d = t.path();
    assert_eq!(index.scan_files(d, 10, now()).unwrap(), 1);
    assert_eq!(index.scan_files(d, 10, now()).unwrap(), 0);
    let files = index.files("", None).unwrap();
    assert_eq!(files.len(), 5);
    let photo = files.iter().find(|f| f.name == "mobile view.png").unwrap();
    assert_eq!(fs::read_to_string(index.file_place(d, photo.id).unwrap().saved.unwrap()).unwrap(), "two");

    // The session goes on: read again, but not more than once a minute.
    let p = d.join("s1.jsonl");
    let mut more = rows();
    more.push(json!({"type":"user","timestamp":at(20),"message":{"role":"user","content":[image("four")]}}));
    write_session(d, "s1", &more);
    indexed(&index, "s1", &p, 6);
    assert_eq!(index.scan_files(d, 10, now() + Duration::seconds(10)).unwrap(), 0);
    assert_eq!(index.scan_files(d, 10, now() + Duration::seconds(61)).unwrap(), 1);
    assert_eq!(index.files("", None).unwrap().len(), 6);
}

#[test]
fn search_says_why_a_file_matched() {
    let (t, index) = setup();
    index.scan_files(t.path(), 10, now()).unwrap();
    let (key, path) = index.next_unread_photo(t.path()).unwrap().unwrap();
    assert!(path.is_file());
    index.set_photo_text(t.path(), &key, "Total  due\n12,400 pesos").unwrap();
    let why = |q: &str| index.files(q, None).unwrap().into_iter().map(|f| f.why.unwrap()).collect::<Vec<_>>();
    assert_eq!(why("MOBILE"), ["File name"]);
    assert_eq!(why("12,400 due"), ["Text in photo: “Total due 12,400 pesos”"]);
    assert_eq!(why("invoice"), ["In the document: “Invoice rules”", "Sent with: “the invoice page looks off”", "Sent with: “the invoice page looks off”"]);
    assert!(why("invoice nothing").is_empty());
    assert_eq!(index.links("queues", Some("s1")).unwrap().len(), 1);
}

#[test]
fn rename_and_delete_stay_after_the_next_read() {
    let (t, index) = setup();
    let d = t.path();
    index.scan_files(d, 10, now()).unwrap();
    let find = |n: &str| index.files("", None).unwrap().into_iter().find(|f| f.name == n);
    let photo = find("mobile view.png").unwrap();
    let doc = find("notes.md").unwrap();
    index.rename_file(doc.id, " Rules ").unwrap();
    // The photo is also in another session: its copy stays until both are gone.
    index.attach_to_session(&[photo.id], "s2", now()).unwrap();
    let saved = index.file_place(d, photo.id).unwrap().saved.unwrap();
    index.delete_files(d, &[photo.id]).unwrap();
    assert!(saved.is_file());
    let other = index.files("", Some("s2")).unwrap();
    index.delete_files(d, &[other[0].id]).unwrap();
    assert!(!saved.exists());

    indexed(&index, "s1", &d.join("s1.jsonl"), 9);
    assert_eq!(index.scan_files(d, 10, now() + Duration::seconds(61)).unwrap(), 1);
    assert!(find("mobile view.png").is_none() && !saved.exists());
    assert!(find("Rules").is_some());
}

#[test]
fn attach_group_and_clean_up() {
    let (t, index) = setup();
    let d = t.path();
    index.scan_files(d, 10, now()).unwrap();
    let file = d.join("Plan v2.PDF");
    fs::write(&file, "%PDF \u{0}").unwrap();
    index.attach_file(d, "s1", &file, now()).unwrap();
    let pdf = index.files("plan", None).unwrap().remove(0);
    assert_eq!((pdf.kind.as_str(), pdf.name.as_str()), ("doc", "Plan v2.PDF"));
    assert!(index.file_place(d, pdf.id).unwrap().saved.unwrap().starts_with(store_dir(d)));
    index.delete_files(d, &[pdf.id]).unwrap();
    index.attach_file(d, "s1", &file, now()).unwrap();
    let pdf = index.files("plan", None).unwrap().remove(0);

    let g = index.create_group("Launch", "#fff").unwrap();
    index.add_files_to_group(g, &[pdf.id]).unwrap();
    assert_eq!(index.files("plan", None).unwrap()[0].group_ids, vec![g]);
    index.delete_group(g).unwrap();
    assert!(index.files("plan", None).unwrap()[0].group_ids.is_empty());

    // Clean-up takes saved copies only, never the list of edited files.
    let (old, bytes) = index.files_before(now() - Duration::days(5)).unwrap();
    assert_eq!((old.len(), bytes > 0), (4, true));
    index.delete_files(d, &old).unwrap();
    let left: Vec<String> = index.files("", None).unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(left, ["Plan v2.PDF", "app.php"]);
}
