use ezzio_core::machine::{in_wsl, install_script, parse_probe, plugin_script, Tool, TOOLS};

#[test]
fn the_probe_is_read_between_other_output() {
    let out = "Welcome!\n\n@ezzio uid 1000\n@ezzio apt yes\nnoise\n@ezzio basics yes\n@ezzio claude 2.1.0 (Claude Code)\n@ezzio end\n";
    let f = parse_probe(out).unwrap();
    assert_eq!((f.root, f.apt, f.basics), (false, true, true));
    assert_eq!((f.claude.as_deref(), f.node), (Some("2.1.0 (Claude Code)"), None));
    assert!(parse_probe("@ezzio uid 0\n@ezzio end").unwrap().root);
}

#[test]
fn a_cut_off_probe_says_nothing_is_known() {
    assert_eq!(parse_probe(""), None);
    assert_eq!(parse_probe("@ezzio uid 1000\n@ezzio basics yes\n"), None);
}

#[test]
fn tabs_run_in_the_login_shell_of_the_distro() {
    let l = in_wsl("Ubuntu", "echo hi");
    assert_eq!(l.program, "wsl.exe");
    assert_eq!(l.args[..7], ["-d", "Ubuntu", "--cd", "~", "-e", "bash", "-lic"]);
    assert_eq!(l.args[7], "source <(echo ZWNobyBoaQ== | base64 -d)", "no quotes or line breaks for wsl.exe to trip over");
}

#[test]
fn what_runs_is_what_was_shown() {
    let s = install_script(&[Tool::Node, Tool::Claude, Tool::Claude]);
    for t in [Tool::Claude, Tool::Node] {
        assert!(s.contains(&format!("{{ {}; }} || fail", t.command())));
    }
    assert!(!s.contains("install -y curl"), "only what was picked");
    assert!(s.find("claude.ai").unwrap() < s.find("nvm install").unwrap(), "in a fixed order");
    assert_eq!(s.matches("| bash; } || fail").count(), 1, "nothing twice");
}

#[cfg(unix)]
mod run {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    /// Runs a script with only the programs in `bin`, and basic ones.
    fn bash(home: &Path, script: &str) -> (bool, String) {
        let path = format!("{}:/usr/bin:/bin", home.join("bin").display());
        let o = Command::new("bash").args(["-c", script]).stdin(std::process::Stdio::null()).env("PATH", path).env("HOME", home).output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    }

    fn program(home: &Path, name: &str, body: &str) {
        let p = home.join("bin").join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, format!("#!/bin/bash\n{body}\n")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn scripts_are_valid_bash() {
        let home = tempfile::tempdir().unwrap();
        for s in [install_script(&TOOLS), plugin_script(&["claude plugin install 'a b'".into()]), ezzio_core::machine::PROBE.to_string()] {
            let o = Command::new("bash").args(["-n", "-c", &s]).current_dir(home.path()).output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        }
    }

    #[test]
    fn an_encoded_script_runs_and_keeps_its_exit_code_and_input() {
        let home = tempfile::tempdir().unwrap();
        let (ok, out) = bash(home.path(), &in_wsl("x", "printf '%s\\n' \"a 'b' $((1+1))\"\n[ -p /dev/stdin ] && echo taken\nexit 3").args[7]);
        assert_eq!((ok, out.as_str()), (false, "a 'b' 2\n"));
    }

    #[test]
    fn a_failed_download_is_a_failure_and_stops_the_rest() {
        let home = tempfile::tempdir().unwrap();
        program(home.path(), "curl", "echo no network >&2; exit 6");
        let (ok, out) = bash(home.path(), &install_script(&[Tool::Claude, Tool::Node]));
        assert!(!ok && out.contains("did not work") && !out.contains("nvm install --lts\n"), "{out}");
    }

    #[test]
    fn the_probe_finds_programs_with_their_version() {
        let home = tempfile::tempdir().unwrap();
        program(home.path(), "claude", "echo '9.9.9 (Claude Code)'");
        program(home.path(), "node", "echo 'error while loading shared libraries' >&2; exit 127");
        let (_, out) = bash(home.path(), ezzio_core::machine::PROBE);
        let f = parse_probe(&out).unwrap();
        assert_eq!((f.claude.as_deref(), f.node.as_deref()), (Some("9.9.9 (Claude Code)"), None), "one that doesn't start isn't installed");
    }

    #[test]
    fn windows_own_programs_dont_count() {
        // `command` answers with a /mnt/ path, as WSL does for Windows' PATH.
        let home = tempfile::tempdir().unwrap();
        let fake = format!("command() {{ echo /mnt/c/tools/$2; }}\n{}", ezzio_core::machine::PROBE);
        let f = parse_probe(&bash(home.path(), &fake).1).unwrap();
        assert_eq!((f.claude, f.node, f.basics, f.apt), (None, None, false, false));
    }

    #[test]
    fn plugins_go_on_after_a_failure_and_list_it() {
        let home = tempfile::tempdir().unwrap();
        program(home.path(), "claude", "[ \"$4\" != acme/private ] && echo \"ran $*\"");
        let all = ["claude plugin marketplace add 'acme/private'", "claude plugin install tidy@tools"].map(String::from);
        let (ok, out) = bash(home.path(), &plugin_script(&all));
        assert!(!ok && out.contains("ran plugin install tidy@tools"), "{out}");
        assert!(out.ends_with(&format!("These did not work:\n{}\n", all[0])), "{out}");
        assert!(bash(home.path(), &plugin_script(&all[1..])).0);
    }
}
