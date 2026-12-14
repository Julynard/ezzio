use std::path::PathBuf;

use ezzio_core::commands::list_commands;

fn cfg() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/commands/cfg")
}

#[test]
fn builtins_come_first() {
    let all = list_commands(&cfg());
    assert_eq!(all[0].name, "/usage");
    assert!(all.iter().take_while(|c| c.source == "built-in").count() >= 12);
    assert!(all.iter().any(|c| c.name == "/compact" && !c.description.is_empty()));
}

#[test]
fn user_commands_read_from_md() {
    let all = list_commands(&cfg());
    let deploy = all.iter().find(|c| c.name == "/deploy").unwrap();
    assert_eq!(deploy.source, "yours");
}

#[test]
fn subfolder_command_gets_prefix() {
    assert!(list_commands(&cfg()).iter().any(|c| c.name == "/git:sync"));
}

#[test]
fn description_from_frontmatter_or_first_line() {
    let all = list_commands(&cfg());
    assert_eq!(all.iter().find(|c| c.name == "/deploy").unwrap().description, "Ship the current branch to staging");
    assert_eq!(all.iter().find(|c| c.name == "/git:sync").unwrap().description, "Sync with main");
}

#[test]
fn missing_commands_folder_is_fine() {
    let tmp = tempfile::tempdir().unwrap();
    let all = list_commands(tmp.path());
    assert!(all.iter().all(|c| c.source == "built-in"));
}
