use ezzio_core::launch::{launch_command, shell_quote, to_wsl_path, LaunchSpec};

fn wsl(dir: &str, cwd: Option<&str>, resume: Option<&str>, flags: &[&str]) -> LaunchSpec {
    LaunchSpec {
        config_dir: dir.into(),
        cwd: cwd.map(str::to_string),
        resume: resume.map(str::to_string),
        extra_flags: flags.iter().map(|s| s.to_string()).collect(),
    }
}

const DEFAULT: &str = r"\\wsl.localhost\Ubuntu\home\dev\.claude";

#[test]
fn default_wsl_dir_has_no_env() {
    let l = launch_command(&wsl(DEFAULT, Some("/home/dev/shop"), None, &[])).unwrap();
    assert_eq!(l.program, "wsl.exe");
    assert_eq!(l.args, vec!["-d", "Ubuntu", "--cd", "/home/dev/shop", "--", "bash", "-lic", "exec claude"]);
    assert_eq!(l.cwd, None);
}

#[test]
fn other_wsl_dir_sets_config_env() {
    let l = launch_command(&wsl(r"\\wsl$\Ubuntu\home\dev\.claude-work", Some("/home/dev/shop"), None, &[])).unwrap();
    assert_eq!(l.args.last().unwrap(), "exec env CLAUDE_CONFIG_DIR='/home/dev/.claude-work' claude");
}

#[test]
fn resume_adds_flag() {
    let l = launch_command(&wsl(DEFAULT, Some("/home/dev/shop"), Some("0c39cdae-8ec5-4597"), &[])).unwrap();
    assert_eq!(l.args.last().unwrap(), "exec claude --resume 0c39cdae-8ec5-4597");
}

#[test]
fn quotes_hostile_folder_and_flags() {
    let cwd = "/home/dev/it's $HOME `x` café";
    let l = launch_command(&wsl(DEFAULT, Some(cwd), None, &["--append-system-prompt=a b", "$(id)"])).unwrap();
    // --cd is its own argument (no shell), so it is passed as-is.
    assert_eq!(l.args[3], cwd);
    assert_eq!(l.args.last().unwrap(), "exec claude '--append-system-prompt=a b' '$(id)'");
}

#[test]
fn rejects_bad_resume_id() {
    assert!(launch_command(&wsl(DEFAULT, None, Some("abc; rm -rf ~"), &[])).is_err());
}

#[test]
fn no_cwd_starts_in_home() {
    let l = launch_command(&wsl(DEFAULT, None, None, &[])).unwrap();
    assert_eq!(&l.args[2..4], &["--cd".to_string(), "~".to_string()]);
}

#[test]
fn native_windows_runs_claude_in_folder() {
    let l = launch_command(&wsl(r"C:\Users\dev\.claude", Some(r"C:\work\shop"), Some("abc-1"), &["--verbose"])).unwrap();
    assert_eq!(l.program, "claude");
    assert_eq!(l.args, vec!["--resume", "abc-1", "--verbose"]);
    assert_eq!(l.cwd.as_deref(), Some(r"C:\work\shop"));
}

#[test]
fn wsl_path_from_drive_and_unc() {
    assert_eq!(to_wsl_path(r"C:\Users\x\a b.png").as_deref(), Some("/mnt/c/Users/x/a b.png"));
    assert_eq!(to_wsl_path(r"d:\data\p.png").as_deref(), Some("/mnt/d/data/p.png"));
    assert_eq!(to_wsl_path(r"\\wsl.localhost\Ubuntu\home\dev\p.png").as_deref(), Some("/home/dev/p.png"));
    assert_eq!(to_wsl_path(r"relative\p.png"), None);
}

#[test]
fn shell_quote_escapes_single_quotes() {
    assert_eq!(shell_quote("it's"), r"'it'\''s'");
}

#[test]
fn skip_permissions_flag_goes_after_resume() {
    let l = launch_command(&wsl(DEFAULT, None, Some("abc-1"), &["--dangerously-skip-permissions"])).unwrap();
    assert_eq!(l.args.last().unwrap(), "exec claude --resume abc-1 '--dangerously-skip-permissions'");
}
