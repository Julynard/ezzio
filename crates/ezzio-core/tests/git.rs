use std::fs;

use ezzio_core::git::git_branch;

#[test]
fn branch_from_head() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join(".git")).unwrap();
    fs::write(tmp.path().join(".git/HEAD"), "ref: refs/heads/feat/export\n").unwrap();
    assert_eq!(git_branch(tmp.path()).as_deref(), Some("feat/export"));
    // A subfolder of the repo finds the same branch.
    fs::create_dir_all(tmp.path().join("src/app")).unwrap();
    assert_eq!(git_branch(&tmp.path().join("src/app")).as_deref(), Some("feat/export"));
}

#[test]
fn branch_from_worktree_gitdir_file() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("main/.git/worktrees/wt");
    fs::create_dir_all(&real).unwrap();
    fs::write(real.join("HEAD"), "ref: refs/heads/fix-cart\n").unwrap();
    let wt = tmp.path().join("wt");
    fs::create_dir_all(&wt).unwrap();
    fs::write(wt.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
    assert_eq!(git_branch(&wt).as_deref(), Some("fix-cart"));
}

#[test]
fn detached_head_shows_short_hash() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join(".git")).unwrap();
    fs::write(tmp.path().join(".git/HEAD"), "0123456789abcdef0123456789abcdef01234567\n").unwrap();
    assert_eq!(git_branch(tmp.path()).as_deref(), Some("0123456"));
}

#[test]
fn no_repo_no_branch() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(git_branch(tmp.path()), None);
}
