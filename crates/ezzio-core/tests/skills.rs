use std::fs;
use std::path::{Path, PathBuf};

use chrono::{TimeZone, Utc};
use ezzio_core::hooks::apply_approved;
use ezzio_core::session::parse_session;
use ezzio_core::skills::{front_matter, list, plan_switch, unreadable_folders, Places, SkillUse, SkillUses, Source, Switch};
use serde_json::Value;

fn write(p: PathBuf, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn skill(dir: &Path, name: &str, desc: &str) {
    write(dir.join(name).join("SKILL.md"), &format!("---\nname: {name}\ndescription: {desc}\n---\nBody"));
}

fn used(n: u32, day: u32) -> SkillUse {
    SkillUse { n, last: Some(Utc.with_ymd_and_hms(2026, 12, day, 9, 0, 0).unwrap()) }
}

/// Own skills, one plugin on, one off, one only in a project, one synced skill.
fn account() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    skill(&d.join("skills"), "clipboard", "Copy things.");
    skill(&d.join("skills"), "old-one", "Not needed.");
    skill(&d.join("skills").join("synced").join("acct"), "xlsx", "Spreadsheets.");
    write(d.join("skills").join(".trash").join("gone").join("SKILL.md"), "---\nname: gone\n---\n");
    let cache = d.join("plugins").join("cache");
    skill(&cache.join("tools").join("skills"), "plan", "Plans.");
    skill(&cache.join("tools").join("skills"), "build", &"Long words. ".repeat(80));
    write(cache.join("tools").join(".claude-plugin").join("plugin.json"), r#"{"name":"tools"}"#);
    write(cache.join("tools").join("commands").join("review.md"), "---\ndescription: \"Review a \\\"PR\\\"\"\n---\n");
    skill(&cache.join("extra").join(".claude").join("skills"), "deep", "Custom folder.");
    write(cache.join("extra").join(".claude-plugin").join("plugin.json"), r#"{"name":"extra","skills":["./.claude/skills/deep","../../outside"]}"#);
    skill(&cache.join("proj").join("skills"), "only-here", "Project only.");
    let install = |n: &str, scope: &str| serde_json::json!([{ "scope": scope, "installPath": format!("/linux/{n}") }]);
    write(
        d.join("plugins").join("installed_plugins.json"),
        &serde_json::json!({ "version": 2, "plugins": { "tools@shop": install("tools", "user"), "extra@shop": install("extra", "user"), "proj@shop": install("proj", "project") } }).to_string(),
    );
    write(d.join("settings.json"), r#"{"model":"opus","skillOverrides":{"old-one":"off"},"enabledPlugins":{"tools@shop":true},"theme":"dark"}"#);
    t
}

#[test]
fn lists_own_plugin_and_synced_skills_with_state_and_uses() {
    let t = account();
    let uses = SkillUses::from([("clipboard".into(), used(44, 3)), ("tools:plan".into(), used(2, 1)), ("anthropic-skills:xlsx".into(), used(1, 2)), ("clear".into(), used(9, 9))]);
    let cache = t.path().join("plugins").join("cache");
    // installPath is a Linux path; `local` says where this program sees it.
    let l = list(&Places::in_dir(t.path()), &uses, &|p| cache.join(p.trim_start_matches("/linux/"))).unwrap();

    let names: Vec<(&str, &str, u32)> = l.skills.iter().map(|s| (s.name.as_str(), s.state.as_str(), s.uses)).collect();
    assert_eq!(
        names,
        vec![("clipboard", "on", 44), ("extra:deep", "off", 0), ("old-one", "off", 0), ("tools:build", "on", 0), ("tools:plan", "on", 2), ("tools:review", "on", 0), ("xlsx", "on", 1)]
    );
    let by = |n: &str| l.skills.iter().find(|s| s.name == n).unwrap();
    assert_eq!(by("clipboard").source, Source::Own);
    assert_eq!(by("clipboard").last_used, used(1, 3).last);
    assert_eq!(by("xlsx").source, Source::Synced);
    assert_eq!(by("tools:review").description, "Review a \"PR\"");
    assert_eq!((by("tools:plan").size, by("tools:build").size), ("small", "large"));
    let plugins: Vec<(&str, bool, u32)> = l.plugins.iter().map(|p| (p.name.as_str(), p.on, p.skills)).collect();
    assert_eq!(plugins, vec![("extra", false, 1), ("tools", true, 3)]);
}

#[test]
fn linked_skill_folders_are_read_where_they_point() {
    let t = account();
    let real = tempfile::tempdir().unwrap();
    skill(real.path(), "linked", "Lives elsewhere.");
    // What Windows sees of a WSL link: a name whose SKILL.md can't be opened.
    fs::create_dir(t.path().join("skills").join("linked")).unwrap();
    assert_eq!(unreadable_folders(&t.path().join("skills")), vec!["linked", "synced"]);
    let mut places = Places::in_dir(t.path());
    places.links.insert("linked".into(), real.path().join("linked"));
    let l = list(&places, &SkillUses::new(), &|p| PathBuf::from(p)).unwrap();
    assert!(l.skills.iter().any(|s| s.name == "linked" && s.description == "Lives elsewhere."));
}

#[test]
fn an_account_with_no_skills_or_settings_is_empty() {
    let t = tempfile::tempdir().unwrap();
    let l = list(&Places::in_dir(t.path()), &SkillUses::new(), &|p| PathBuf::from(p)).unwrap();
    assert!(l.skills.is_empty() && l.plugins.is_empty());
}

#[test]
fn front_matter_reads_every_style_skills_use() {
    let f = front_matter("---\nname: a\ndescription: >\n  Folded: with a colon\n  second line\nquoted: 'it''s'\nlist:\n  - x\nwhen_to_use: plain\n  continued\n---\nname: body\n");
    assert_eq!(f["description"], "Folded: with a colon second line");
    assert_eq!(f["quoted"], "it's");
    assert_eq!(f["when_to_use"], "plain continued");
    assert_eq!(f["name"], "a");
    assert!(front_matter("no front matter").is_empty());
}

#[test]
fn switching_changes_only_its_own_entry_and_keeps_order() {
    let t = account();
    let p = t.path().join("settings.json");
    let keys = |s: &str| serde_json::from_str::<Value>(s).unwrap().as_object().unwrap().keys().cloned().collect::<Vec<_>>();

    let off = plan_switch(&p, &Switch::Skill("clipboard".into()), false).unwrap();
    let v: Value = serde_json::from_str(&off.after).unwrap();
    assert_eq!(v["skillOverrides"], serde_json::json!({"old-one":"off","clipboard":"off"}));
    assert_eq!(keys(&off.after), ["model", "skillOverrides", "enabledPlugins", "theme"]);
    let backup = apply_approved(&off, &off.before, Utc::now()).unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), off.before);

    // On means "not listed"; the last one takes the empty section with it.
    for name in ["clipboard", "old-one"] {
        let on = plan_switch(&p, &Switch::Skill(name.into()), true).unwrap();
        apply_approved(&on, &on.before, Utc::now()).unwrap();
    }
    assert_eq!(keys(&fs::read_to_string(&p).unwrap()), ["model", "enabledPlugins", "theme"]);
    assert!(plan_switch(&p, &Switch::Skill("clipboard".into()), true).unwrap().already_installed);

    let plugin = plan_switch(&p, &Switch::Plugin("tools@shop".into()), false).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&plugin.after).unwrap()["enabledPlugins"]["tools@shop"], false);

    fs::write(&p, r#"{"skillOverrides":[]}"#).unwrap();
    assert!(plan_switch(&p, &Switch::Skill("x".into()), false).is_err());
}

#[test]
fn counts_skills_claude_loaded_and_ones_typed_as_commands() {
    let rows = [
        r#"{"type":"user","timestamp":"2026-12-01T09:00:00Z","message":{"role":"user","content":"<command-name>/clipboard</command-name>\n<command-message>clipboard</command-message>"}}"#,
        r#"{"type":"assistant","timestamp":"2026-12-01T09:01:00Z","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Skill","input":{"skill":"tools:plan"}}]}}"#,
        // The same call written twice.
        r#"{"type":"assistant","timestamp":"2026-12-01T09:01:30Z","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Skill","input":{"skill":"tools:plan"}}]}}"#,
        r#"{"type":"user","timestamp":"2026-12-01T09:02:00Z","message":{"role":"user","content":"<command-message>clipboard</command-message>\n<command-name>/clipboard</command-name>"}}"#,
        r#"{"type":"user","timestamp":"2026-12-01T09:03:00Z","message":{"role":"user","content":"why does <command-name>/clipboard</command-name> show up?"}}"#,
    ];
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("p").join("s1.jsonl");
    write(f.clone(), &(rows.join("\n") + "\n"));
    let s = parse_session(&f).unwrap();
    assert_eq!(s.skill_uses["clipboard"].n, 2);
    assert_eq!(s.skill_uses["clipboard"].last, Some(Utc.with_ymd_and_hms(2026, 12, 1, 9, 2, 0).unwrap()));
    assert_eq!(s.skill_uses["tools:plan"].n, 1);
}
