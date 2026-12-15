use ezzio_core::launch::{launch_command, shell_quote, to_wsl_path, LaunchSpec};

fn wsl(dir: &str, cwd: Option<&str>, resume: Option<&str>, flags: &[&str]) -> LaunchSpec {
    LaunchSpec {
        config_dir: dir.into(),
        cwd: cwd.map(str::to_string),
        resume: resume.map(str::to_string),
        new_session_id: None,
        extra_flags: flags.iter().map(|s| s.to_string()).collect(),
        prompt: None,
    }
}

const DEFAULT: &str = r"\\wsl.localhost\Ubuntu\home\dev\.claude";

#[test]
fn default_wsl_dir_has_no_env() {
    let l = launch_command(&wsl(DEFAULT, Some("/home/dev/shop"), None, &[])).unwrap();
    assert_eq!(l.program, "wsl.exe");
    assert_eq!(l.args, vec!["-d", "Ubuntu", "--cd", "/home/dev/shop", "-e", "bash", "-lic", "exec claude"]);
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

#[test]
fn script_goes_to_bash_with_exec_not_through_the_default_shell() {
    // After `--`, wsl.exe hands the text to the default shell, which expands
    // `$(...)` inside the quoted script; `-e` runs bash directly.
    let l = launch_command(&wsl(DEFAULT, None, None, &[])).unwrap();
    assert_eq!(l.args[4], "-e");
    assert!(!l.args.contains(&"--".to_string()));
}

#[test]
fn new_session_gets_its_own_id() {
    let mut spec = wsl(DEFAULT, Some("/home/dev/shop"), None, &[]);
    spec.new_session_id = Some("123e4567-e89b-12d3-a456-426614174000".into());
    let l = launch_command(&spec).unwrap();
    assert_eq!(l.args.last().unwrap(), "exec claude --session-id 123e4567-e89b-12d3-a456-426614174000");
    spec.new_session_id = Some("x; rm".into());
    assert!(launch_command(&spec).is_err());
}

#[test]
fn skip_permissions_not_for_root() {
    use ezzio_core::launch::skip_permissions_allowed;
    assert!(skip_permissions_allowed(DEFAULT));
    assert!(!skip_permissions_allowed(r"\\wsl.localhost\Ubuntu\root\.claude"));
    assert!(!skip_permissions_allowed(r"\\wsl$\Debian\root\.claude-work"));
    assert!(skip_permissions_allowed(r"C:\Users\dev\.claude"));
}

#[test]
fn dropped_paths_typed_for_the_tab() {
    use ezzio_core::launch::typed_paths;
    let paths = vec![r"C:\Users\x\shot 1.png".to_string(), r"C:\work\notes.md".to_string()];
    assert_eq!(typed_paths(&paths, true).as_deref(), Some("'/mnt/c/Users/x/shot 1.png' /mnt/c/work/notes.md "));
    assert_eq!(typed_paths(&paths, false).as_deref(), Some(r#""C:\Users\x\shot 1.png" C:\work\notes.md "#));
    assert_eq!(typed_paths(&[r"\\wsl.localhost\Ubuntu\home\dev\it's.txt".to_string()], true).as_deref(), Some(r"'/home/dev/it'\''s.txt' "));
    assert_eq!(typed_paths(&[], true), None);
}

#[test]
fn unc_path_for_a_linux_folder_of_a_wsl_config_dir() {
    use ezzio_core::launch::unc_for;
    assert_eq!(unc_for(DEFAULT, "/home/dev/shop").as_deref(), Some(r"\\wsl.localhost\Ubuntu\home\dev\shop"));
    assert_eq!(unc_for(r"C:\Users\dev\.claude", "/home/dev/shop"), None);
}

#[test]
fn first_prompt_goes_last_and_quoted() {
    let mut s = wsl(DEFAULT, Some("/home/dev/shop"), None, &["--x"]);
    s.prompt = Some("Write AGENTS.md; don't run $(rm) `x`".into());
    let l = launch_command(&s).unwrap();
    assert_eq!(l.args.last().unwrap(), &format!("exec claude '--x' {}", shell_quote("Write AGENTS.md; don't run $(rm) `x`")));
    let mut n = wsl(r"C:\Users\me\.claude", Some(r"C:\dev\shop"), None, &["--x"]);
    n.prompt = Some("hi there".into());
    assert_eq!(launch_command(&n).unwrap().args, vec!["--x", "hi there"]);
}

#[test]
fn first_prompt_never_read_as_an_option() {
    let mut s = wsl(DEFAULT, Some("/home/dev/shop"), None, &[]);
    s.prompt = Some("--dangerously-skip-permissions".into());
    assert!(launch_command(&s).is_err());
}
