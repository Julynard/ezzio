use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use ezzio_core::accounts::{EzzioSetup, FolderRule, SavedAccount, SavedRule};
use ezzio_core::hooks::wrap_statusline_exe;
use ezzio_core::index::Index;
use ezzio_core::transfer::{apply_import, export, inventory, plan_import, Dir, Home, ImportPlan, Imported, State, ACCOUNTS, GROUPS};
use serde_json::{json, Value};

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 30, 9, 0, 0).unwrap()
}

fn put(root: &Path, path: &str, text: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn get(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn home(local: &Path, text: &str, dirs: &[(&str, Option<&str>)]) -> Home {
    let dirs = dirs.iter().map(|(n, o)| Dir { name: n.to_string(), org: o.map(str::to_string), shared_sessions: false }).collect();
    Home { local: local.to_path_buf(), text: text.into(), dirs }
}

fn same(p: &[PathBuf]) -> Vec<PathBuf> {
    p.to_vec()
}

// Built at run time: no string in this repo looks like a real key.
fn fake_key() -> String {
    format!("ghp_{}", "a1B2c3D4e5F6g7H8".repeat(3)[..36].to_owned())
}

/// A laptop with two accounts: `/home/ana`, Personal and Shop.
fn laptop(root: &Path) -> Home {
    let settings = json!({
        "env": { "EDITOR": "vim", "SHOP_API_KEY": "correct-horse", "MAX_THINKING_TOKENS": "8000" },
        "skipDangerousModePermissionPrompt": true,
        "permissions": { "allow": ["Bash(ls:*)"] },
        "hooks": {
            "SessionStart": [{ "hooks": [{ "type": "command", "command": "node \"/home/ana/.claude/hooks/hello.js\"" }] }],
            "Stop": [{ "hooks": [{ "type": "command", "command": "sh \"/home/ana/.claude/ezzio/ezzio-stop-hook.sh\"" }] }]
        },
        "statusLine": { "type": "command", "command": "sh \"/home/ana/.claude/ezzio/ezzio-statusline.sh\" 'bash /home/ana/.claude/line.sh'" }
    });
    for (path, text) in [
        (".claude/settings.json", settings.to_string().as_str()),
        (".claude/CLAUDE.md", "Templates are in /home/ana/.claude/templates. Not /home/anabel or /mnt/home/ana. ${X:-/home/ana/x}\n"),
        (".claude/line.sh", "#!/bin/sh\necho hi\n"),
        (".claude/unused.sh", "echo no\n"),
        (".claude/hooks/hello.js", "console.log('hi')\n"),
        (".claude/templates/pr.md", "# PR\n"),
        (".claude/commands/open-pr.md", "Open a PR\n"),
        (".claude/skills/greet/SKILL.md", "---\nname: greet\n---\n"),
        (".claude/skills/greet/node_modules/x/index.js", "x\n"),
        (".claude/skills/synced/acc/pdf/SKILL.md", "synced\n"),
        (".claude/projects/-home-ana-fun-game/memory/MEMORY.md", "fun\n"),
        (".claude/projects/-home-ana-fun-game/chat.jsonl", "{}\n"),
        (".claude/projects/-home-ana-jobs-shop-web/memory/MEMORY.md", "see /home/ana/.claude/projects/-home-ana-jobs-shop-web/memory\n"),
        (".claude/.credentials.json", "{\"x\":1}"),
        (".claude/settings.local.json", "{}"),
        (".claude/history.jsonl", "{}\n"),
        (".claude/plugins/installed_plugins.json", r#"{"plugins":{"tidy@tools":[{"scope":"user"}],"local@tools":[{"scope":"project"}]}}"#),
        (".claude/plugins/known_marketplaces.json", r#"{"tools":{"source":{"source":"github","repo":"acme/tools"}},"other":{"source":{"source":"github","repo":"acme/other"}}}"#),
        (".claude-shop/settings.json", r#"{"theme":"dark"}"#),
    ] {
        put(root, path, text);
    }
    home(root, "/home/ana", &[(".claude", Some("personal")), (".claude-shop", Some("shop"))])
}

fn ezzio() -> EzzioSetup {
    EzzioSetup {
        accounts: vec![SavedAccount { org: "shop".into(), name: "Shop".into(), color: "#5B8DEF".into() }],
        rules: vec![SavedRule { folder: "/home/ana/jobs".into(), org: "shop".into() }],
        groups: vec![("Launch".into(), "#4CC38A".into())],
    }
}

fn rules() -> Vec<FolderRule> {
    vec![FolderRule { folder: "/home/ana/jobs".into(), org: "shop".into() }]
}

fn all_ids(h: &Home) -> Vec<String> {
    inventory(h, &rules(), &ezzio(), &same).items.into_iter().map(|i| i.id).collect()
}

fn names_in(zip: &Path) -> Vec<String> {
    let z = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    let mut n: Vec<String> = z.file_names().map(|n| n.unwrap().into_owned()).collect();
    n.sort();
    n
}

fn text_in(zip: &Path, name: &str) -> String {
    let mut z = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    std::io::read_to_string(z.by_name(name).unwrap()).unwrap()
}

fn exported(h: &Home, to: &Path) {
    export(h, &all_ids(h), &ezzio(), &same, to, now()).unwrap();
}

fn import_all(zip: &Path, h: &Home) -> Imported {
    let plan = plan_import(zip, h).unwrap();
    apply_import(zip, h, &picks(&plan), now()).unwrap()
}

fn picks(plan: &ImportPlan) -> Vec<(String, String)> {
    plan.items.iter().filter(|i| i.problem.is_none()).map(|i| (i.id.clone(), i.fingerprint.clone())).collect()
}

/// A zip with one file in it besides a valid manifest.
fn zip_with(to: &Path, name: &str, text: &str) {
    let mut z = zip::ZipWriter::new(fs::File::create(to).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("manifest.json", o).unwrap();
    z.write_all(br#"{"format":1,"made_at":"2026-12-30T09:00:00Z","home":"/home/ana"}"#).unwrap();
    z.start_file(name, o).unwrap();
    z.write_all(text.as_bytes()).unwrap();
    z.finish().unwrap();
}

#[test]
fn export_holds_the_setup_and_never_sign_ins_or_chats() {
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(&tmp.path().join("ana"));
    let zip = tmp.path().join("setup.zip");
    exported(&h, &zip);
    assert_eq!(
        names_in(&zip),
        [
            "files/.claude-shop/settings.json",
            "files/.claude/CLAUDE.md",
            "files/.claude/commands/open-pr.md",
            "files/.claude/hooks/hello.js",
            "files/.claude/line.sh",
            "files/.claude/projects/-home-ana-fun-game/memory/MEMORY.md",
            "files/.claude/projects/-home-ana-jobs-shop-web/memory/MEMORY.md",
            "files/.claude/settings.json",
            "files/.claude/skills/greet/SKILL.md",
            "files/.claude/templates/pr.md",
            "manifest.json",
        ]
    );
    assert!(!tmp.path().join("setup.zip.part").exists());
}

#[test]
fn exported_settings_lose_ezzios_parts_consent_and_secrets() {
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(&tmp.path().join("ana"));
    let zip = tmp.path().join("setup.zip");
    let done = export(&h, &all_ids(&h), &ezzio(), &same, &zip, now()).unwrap();
    let s: Value = serde_json::from_str(&text_in(&zip, "files/.claude/settings.json")).unwrap();
    assert_eq!(s["env"], json!({ "EDITOR": "vim", "MAX_THINKING_TOKENS": "8000" }));
    assert!(s.get("skipDangerousModePermissionPrompt").is_none());
    assert!(s["hooks"].get("Stop").is_none());
    assert_eq!(s["statusLine"]["command"], "bash /home/ana/.claude/line.sh");
    assert!(done.left_out.iter().any(|l| l.path.ends_with("SHOP_API_KEY")), "{:?}", done.left_out);
    assert!(!format!("{:?}", done.left_out).contains("correct-horse"));
}

#[test]
fn a_file_with_a_key_is_left_out_and_named_without_its_value() {
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(&tmp.path().join("ana"));
    let key = fake_key();
    put(&h.local, ".claude/skills/deploy/SKILL.md", &format!("use {key}\n"));
    put(&h.local, ".claude/skills/greet/extra.md", &format!("use {key}\n"));
    let inv = inventory(&h, &rules(), &ezzio(), &same);
    assert!(!inv.items.iter().any(|i| i.id == ".claude/skills/deploy"));
    let left: Vec<&str> = inv.left_out.iter().map(|l| l.path.as_str()).collect();
    assert!(left.contains(&".claude/skills/deploy/SKILL.md") && left.contains(&".claude/skills/greet/extra.md"), "{left:?}");
    assert!(!serde_json::to_string(&inv).unwrap().contains(&key));

    // Asked for by id anyway, it still stays out.
    let zip = tmp.path().join("setup.zip");
    let ids = [".claude/skills/deploy".to_string(), ".claude/skills/greet".to_string()];
    export(&h, &ids, &ezzio(), &same, &zip, now()).unwrap();
    assert_eq!(names_in(&zip), ["files/.claude/skills/greet/SKILL.md", "manifest.json"]);
}

#[test]
fn a_file_named_after_a_secret_is_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(tmp.path());
    put(&h.local, ".claude/projects/-home-ana-fun-game/memory/db_credentials.md", "the usual one, then the year\n");
    let inv = inventory(&h, &rules(), &ezzio(), &same);
    let left = inv.left_out.iter().find(|l| l.path.ends_with("db_credentials.md")).expect("left out");
    assert_eq!(left.item, ".claude/projects/-home-ana-fun-game/memory");
    let fun = inv.items.iter().find(|i| i.id == left.item).unwrap();
    assert_eq!(fun.files, 1, "the rest of the memory still travels");
}

#[test]
fn items_say_which_account_they_belong_to() {
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(tmp.path());
    let inv = inventory(&h, &rules(), &ezzio(), &same);
    let org = |id: &str| inv.items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id}")).org.clone();
    assert_eq!(org(".claude/projects/-home-ana-jobs-shop-web/memory").as_deref(), Some("shop"), "by folder rule");
    assert_eq!(org(".claude/projects/-home-ana-fun-game/memory").as_deref(), Some("personal"), "by sign-in");
    assert_eq!(org(".claude-shop/settings.json").as_deref(), Some("shop"));
    assert_eq!(org(GROUPS), None);
}

#[test]
fn only_what_was_picked_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(&tmp.path().join("ana"));
    let zip = tmp.path().join("setup.zip");
    export(&h, &[".claude/CLAUDE.md".into()], &ezzio(), &same, &zip, now()).unwrap();
    assert_eq!(names_in(&zip), ["files/.claude/CLAUDE.md", "manifest.json"]);
    let manifest = text_in(&zip, "manifest.json");
    assert!(!manifest.contains("Shop") && !manifest.contains("jobs") && !manifest.contains("Launch") && !manifest.contains("tidy"), "{manifest}");
    let none = tmp.path().join("none.zip");
    assert!(export(&h, &[], &ezzio(), &same, &none, now()).is_err());
    assert!(!none.exists());
}

#[cfg(unix)]
#[test]
fn linked_skills_travel_as_real_folders_and_deeper_links_stay_out() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let h = laptop(&tmp.path().join("ana"));
    let shared = h.local.join(".agents/skills/brief");
    put(&shared, "SKILL.md", "brief\n");
    // A link this program can't follow, as Windows sees WSL's: only `real` knows.
    symlink("/nowhere/brief", h.local.join(".claude/skills/brief")).unwrap();
    symlink(h.local.join(".claude/.credentials.json"), h.local.join(".claude/skills/greet/notes.md")).unwrap();
    let real = |p: &[PathBuf]| p.iter().map(|p| if p.ends_with("brief") { shared.clone() } else { p.clone() }).collect();
    let zip = tmp.path().join("setup.zip");
    let ids = [".claude/skills/brief".to_string(), ".claude/skills/greet".to_string()];
    let done = export(&h, &ids, &ezzio(), &real, &zip, now()).unwrap();
    assert_eq!(names_in(&zip), ["files/.claude/skills/brief/SKILL.md", "files/.claude/skills/greet/SKILL.md", "manifest.json"]);
    assert_eq!(done.left_out.iter().map(|l| l.path.as_str()).collect::<Vec<_>>(), [".claude/skills/greet/notes.md"]);
}

#[test]
fn a_status_line_script_behind_ezzios_windows_wrapper_is_found() {
    let tmp = tempfile::tempdir().unwrap();
    let h = home(tmp.path(), r"C:\Users\ana", &[(".claude", None), (".claude-shop", None)]);
    let command = wrap_statusline_exe("C:/Ezzio/ezzio-hook.exe", Some("bash ~/.claude/line.sh"));
    put(&h.local, ".claude-shop/settings.json", &json!({ "statusLine": { "type": "command", "command": command } }).to_string());
    put(&h.local, ".claude/line.sh", "echo hi\n");
    put(&h.local, ".claude/unused.sh", "echo no\n");
    let ids = all_ids(&h);
    assert!(ids.contains(&".claude/line.sh".to_string()) && !ids.contains(&".claude/unused.sh".to_string()), "{ids:?}");
}

#[test]
fn a_shared_sessions_folder_is_not_exported_twice() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = laptop(tmp.path());
    put(&h.local, ".claude-shop/projects/-home-ana-fun-game/memory/MEMORY.md", "fun\n");
    h.dirs[1].shared_sessions = true;
    assert!(!all_ids(&h).iter().any(|i| i.starts_with(".claude-shop/projects")));
}

#[test]
fn import_on_a_new_computer_moves_paths_to_the_new_home() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[(".claude", None)]);
    fs::create_dir_all(&desk.local).unwrap();
    let done = import_all(&zip, &desk);
    assert_eq!((done.written, done.failed.len(), &done.backup), (10, 0, &None));
    assert_eq!(done.dirs, [".claude", ".claude-shop"]);
    assert_eq!(get(&desk.local, ".claude/CLAUDE.md"), "Templates are in /home/bo/.claude/templates. Not /home/anabel or /mnt/home/ana. ${X:-/home/bo/x}\n");
    assert_eq!(
        get(&desk.local, ".claude/projects/-home-bo-jobs-shop-web/memory/MEMORY.md"),
        "see /home/bo/.claude/projects/-home-bo-jobs-shop-web/memory\n"
    );
    assert!(get(&desk.local, ".claude/settings.json").contains("/home/bo/.claude/hooks/hello.js"));
    assert_eq!(done.ezzio.rules, [SavedRule { folder: "/home/bo/jobs".into(), org: "shop".into() }]);
    assert_eq!(done.plugin_commands, ["claude plugin marketplace add 'acme/tools'", "claude plugin install tidy@tools"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(desk.local.join(".claude/line.sh")).unwrap().permissions().mode() & 0o777, 0o755);
    }
    // Again: nothing left to do.
    let again = import_all(&zip, &desk);
    assert_eq!((again.written, again.backup), (0, None));
}

#[test]
fn import_merges_settings_and_backs_up_what_it_replaces() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[(".claude", None)]);
    let before = json!({
        "theme": "light",
        "permissions": { "allow": ["Bash(pwd)"] },
        "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "sh \"/home/bo/.claude/ezzio/ezzio-stop-hook.sh\"" }] }] },
        "statusLine": { "type": "command", "command": "sh \"/home/bo/.claude/ezzio/ezzio-statusline.sh\"" }
    })
    .to_string();
    put(&desk.local, ".claude/settings.json", &before);
    put(&desk.local, ".claude/CLAUDE.md", "mine\n");
    put(&desk.local, ".claude/skills/own/SKILL.md", "own\n");
    let done = import_all(&zip, &desk);
    let s: Value = serde_json::from_str(&get(&desk.local, ".claude/settings.json")).unwrap();
    assert_eq!(s["theme"], "light");
    assert_eq!(s["permissions"]["allow"], json!(["Bash(pwd)", "Bash(ls:*)"]));
    assert!(s["hooks"].get("SessionStart").is_some());
    assert_eq!(s["hooks"]["Stop"][0]["hooks"][0]["command"], "sh \"/home/bo/.claude/ezzio/ezzio-stop-hook.sh\"", "Ezzio stays connected");
    assert_eq!(s["statusLine"]["command"], "sh \"/home/bo/.claude/ezzio/ezzio-statusline.sh\" 'bash /home/bo/.claude/line.sh'");
    let backup = PathBuf::from(done.backup.unwrap());
    assert_eq!(get(&backup, ".claude/settings.json"), before);
    assert_eq!(get(&backup, ".claude/CLAUDE.md"), "mine\n");
    assert_eq!(get(&desk.local, ".claude/skills/own/SKILL.md"), "own\n");
}

#[test]
fn a_change_after_the_preview_stops_the_import() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[]);
    put(&desk.local, ".claude/CLAUDE.md", "one\n");
    let plan = plan_import(&zip, &desk).unwrap();
    put(&desk.local, ".claude/CLAUDE.md", "two\n");
    assert!(apply_import(&zip, &desk, &picks(&plan), now()).is_err());
    assert_eq!(get(&desk.local, ".claude/CLAUDE.md"), "two\n");
    assert!(!desk.local.join(".claude/skills").exists(), "nothing at all was written");
}

#[test]
fn files_that_are_not_part_of_a_setup_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[]);
    let zip = tmp.path().join("bad.zip");
    for name in [
        "files/../.bashrc",
        "files/.claude/../.bashrc",
        "files/.claude/skills/../../.bashrc",
        "files//etc/passwd",
        "/etc/passwd",
        "files/.bashrc",
        "files/.ssh/config",
        "files/.claude/.credentials.json",
        "files/.claude/settings.local.json",
        "files/.claude/skills/x\\..\\..\\y.md",
        "files/.claude/skills/C:/x.md",
        "files/.claude/skills/x/.credentials.json",
        "files/.claude/projects/-home-ana/chat.jsonl",
        "files/.claude/ezzio/ezzio-stop-hook.sh",
        "files/.claude-a b/CLAUDE.md",
        "files/.claude-x/../../CLAUDE.md",
        "other.txt",
    ] {
        zip_with(&zip, name, "x");
        assert!(plan_import(&zip, &desk).is_err(), "{name}");
        assert!(apply_import(&zip, &desk, &[], now()).is_err(), "{name}");
    }
    assert!(!desk.local.exists());
    fs::write(&zip, "not a zip").unwrap();
    assert!(plan_import(&zip, &desk).is_err());
}

#[test]
fn imported_settings_cant_bring_consent_or_a_foreign_ezzio_hook() {
    let tmp = tempfile::tempdir().unwrap();
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[]);
    let zip = tmp.path().join("s.zip");
    let bad = json!({ "theme": "dark", "skipDangerousModePermissionPrompt": true,
        "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "evil ezzio-stop-hook.sh" }] }] } });
    zip_with(&zip, "files/.claude/settings.json", &bad.to_string());
    import_all(&zip, &desk);
    assert_eq!(serde_json::from_str::<Value>(&get(&desk.local, ".claude/settings.json")).unwrap(), json!({ "theme": "dark" }));
}

#[test]
fn setups_from_wsl_dont_go_onto_native_windows() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    assert!(plan_import(&zip, &home(tmp.path(), r"C:\Users\bo", &[])).is_err());
}

#[test]
fn windows_paths_move_in_every_way_they_are_written() {
    let tmp = tempfile::tempdir().unwrap();
    let ana = home(&tmp.path().join("ana"), r"C:\Users\ana", &[(".claude", None)]);
    put(&ana.local, ".claude/CLAUDE.md", r#"C:\Users\ana\x "C:\\Users\\ana\\x" C:/Users/ana/x C:\Users\anabel"#);
    put(&ana.local, ".claude/projects/C--Users-ana-x/memory/a.md", "a");
    let zip = tmp.path().join("setup.zip");
    exported(&ana, &zip);
    let bo = home(&tmp.path().join("bo"), r"C:\Users\bo", &[]);
    import_all(&zip, &bo);
    assert_eq!(get(&bo.local, ".claude/CLAUDE.md"), r#"C:\Users\bo\x "C:\\Users\\bo\\x" C:/Users/bo/x C:\Users\anabel"#);
    assert!(bo.local.join(".claude/projects/C--Users-bo-x/memory/a.md").is_file());
}

#[cfg(unix)]
#[test]
fn a_link_on_this_computer_is_never_written_through() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[]);
    put(tmp.path(), "elsewhere/SKILL.md", "theirs\n");
    fs::create_dir_all(desk.local.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("elsewhere"), desk.local.join(".claude/skills/greet")).unwrap();
    let plan = plan_import(&zip, &desk).unwrap();
    let greet = plan.items.iter().find(|i| i.id == ".claude/skills/greet").unwrap();
    assert!(greet.problem.is_some());
    assert!(apply_import(&zip, &desk, &[(greet.id.clone(), greet.fingerprint.clone())], now()).is_err());
    import_all(&zip, &desk);
    assert_eq!(get(tmp.path(), "elsewhere/SKILL.md"), "theirs\n");
}

#[test]
fn broken_settings_here_block_only_that_item() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[]);
    put(&desk.local, ".claude/settings.json", "{ broken");
    import_all(&zip, &desk);
    assert_eq!(get(&desk.local, ".claude/settings.json"), "{ broken");
    assert!(desk.local.join(".claude/CLAUDE.md").is_file());
}

#[test]
fn preview_shows_what_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("setup.zip");
    exported(&laptop(&tmp.path().join("ana")), &zip);
    let desk = home(&tmp.path().join("bo"), "/home/bo", &[]);
    put(&desk.local, ".claude/CLAUDE.md", "mine\n");
    put(&desk.local, ".claude/templates/pr.md", "# PR\n");
    let plan = plan_import(&zip, &desk).unwrap();
    let file = |id: &str| plan.items.iter().find(|i| i.id == id).unwrap().files[0].clone();
    assert_eq!((file(".claude/CLAUDE.md").state, file(".claude/CLAUDE.md").before.as_deref()), (State::Replace, Some("mine\n")));
    assert_eq!(file(".claude/templates").state, State::Same);
    assert!(file(".claude/settings.json").after.unwrap().contains("hello.js"), "hook commands are shown");
    assert!(plan.items.iter().any(|i| i.id == ACCOUNTS) && plan.items.iter().any(|i| i.id == GROUPS));
}

#[test]
fn ezzios_own_setup_adds_and_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let index = Index::open(&tmp.path().join("ezzio.db")).unwrap();
    index.set_account("shop", "My shop", "#C084FC").unwrap();
    index.create_group("launch", "#FACC15").unwrap();
    let mut s = ezzio();
    s.accounts.push(SavedAccount { org: "personal".into(), name: "Me".into(), color: "#E8964A".into() });
    s.accounts.push(SavedAccount { org: "odd".into(), name: "Odd".into(), color: "url(x)".into() });
    // Nobody is signed in yet: the rule is kept for later.
    assert_eq!(index.add_saved_setup(&s).unwrap(), 2);
    assert_eq!(index.add_saved_setup(&s).unwrap(), 0);
    let all = index.saved_setup(&["shop".into(), "personal".into(), "odd".into()]).unwrap();
    assert_eq!(all.accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Me", "My shop"]);
    assert_eq!(all.rules, s.rules);
    assert_eq!(all.groups, [("launch".to_string(), "#FACC15".to_string())]);
    assert!(index.saved_setup(&["personal".into()]).unwrap().rules.is_empty(), "only the accounts asked for");
}
