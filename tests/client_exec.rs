//! `client exec` snippet semantics (design.md §4.1): quoted mode
//! keeps one local arg = one remote word; `--shell` joins the args
//! raw for remote-shell parsing; a command-not-found failure whose
//! argv carries shell syntax names both escapes. The ssh-side paths
//! run against a fake `ssh` binary prepended to PATH.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn home(tag: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("shunt-client-exec-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn shunt(home: &Path, args: &[&str], path_extra: Option<&Path>) -> Output {
    let mut c = Command::new(common::bin());
    c.args(args).env("SHUNT_HOME", home).env("SHUNT_STATE", home.join("boxstate")).env_remove("SHUNT_ROOT");
    if let Some(dir) = path_extra {
        let old = std::env::var("PATH").unwrap_or_default();
        c.env("PATH", format!("{}:{old}", dir.display()));
    }
    c.output().expect("shunt run failed")
}

/// A `local = true` row is enough — `client exec` needs a loadable
/// row and a transport, never the queue itself.
fn write_local_row(home: &Path, name: &str) {
    let clients = home.join("clients");
    std::fs::create_dir_all(&clients).unwrap();
    std::fs::write(clients.join(format!("{name}.toml")), format!("name = \"{name}\"\nlocal = true\nlocal_bin = {:?}\nqroot = {:?}\ndeploy_root = {:?}\n", common::bin(), home.join(format!("{name}-queue")).to_str().unwrap(), home.to_str().unwrap())).unwrap();
}

/// An ssh row whose transport is a fake `ssh` script: argv is
/// ignored, the script decides stdout/stderr/exit.
fn write_ssh_row(home: &Path, name: &str) {
    let clients = home.join("clients");
    std::fs::create_dir_all(&clients).unwrap();
    std::fs::write(clients.join(format!("{name}.toml")), format!("name = \"{name}\"\nqroot = {:?}\ndeploy_root = {:?}\n\n[ssh]\nhost = \"127.0.0.1\"\nport = 22\nuser = \"u\"\n", home.join(format!("{name}-queue")).to_str().unwrap(), home.to_str().unwrap())).unwrap();
}

/// Install a fake `ssh` ahead on PATH; returns the dir to prepend.
fn fake_ssh(tag: &str, script: &str) -> PathBuf {
    // Per-test dir: tests in one binary run in parallel threads, and
    // a shared fake-ssh path would let one script overwrite another.
    let dir = common::tmp_base().join(format!("shunt-exec-fakessh-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ssh");
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir
}

#[test]
fn quoted_mode_snippet_fails_with_remediation_hint() {
    let home = home("trap");
    write_local_row(&home, "box");
    // One arg with metachars: quoted mode makes it one command name,
    // the spawn fails, and the error carries both escapes.
    let out = shunt(&home, &["client", "exec", "box", "--", "id; pwd"], None);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--shell"), "hint missing --shell: {stderr}");
    assert!(stderr.contains("sh -c"), "hint missing the wrapper: {stderr}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn ssh_rc127_snippet_gets_the_hint() {
    // The issue's original scenario, end to end: the remote shell
    // cannot find the joined word and exits 127.
    let home = home("ssh127");
    write_ssh_row(&home, "box");
    let fake = fake_ssh("ssh127", "echo 'bash: line 1: id; pwd: No such file or directory' >&2\nexit 127");
    let out = shunt(&home, &["client", "exec", "box", "--", "id; pwd"], Some(&fake));
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("rc=127"), "expected the remote verdict: {stderr}");
    assert!(stderr.contains("--shell"), "hint missing --shell: {stderr}");
    assert!(stderr.contains("sh -c"), "hint missing the wrapper: {stderr}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn real_command_exit_and_unreachable_box_stay_unhinted() {
    let home = home("honest");
    write_ssh_row(&home, "box");
    // A spaced path that EXISTS and fails with its own rc 1 — the
    // hint would name a fix that breaks this invocation.
    let fake = fake_ssh("exit1", "echo 'engine says no' >&2\nexit 1");
    let out = shunt(&home, &["client", "exec", "box", "--", "my spaced binary", "--flag"], Some(&fake));
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("rc=1"), "expected the command's own exit: {stderr}");
    assert!(!stderr.contains("--shell"), "unwarranted hint: {stderr}");

    // A connection failure never ran anything; it stays unhinted.
    let fake = fake_ssh("rc255", "exit 255");
    let out = shunt(&home, &["client", "exec", "box", "--", "id; pwd"], Some(&fake));
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unreachable"), "expected the unreachable error: {stderr}");
    assert!(!stderr.contains("--shell"), "unwarranted hint: {stderr}");

    // The documented wrapper works: its metachar payload is the
    // snippet itself, so even a failing snippet gets no hint.
    let fake = fake_ssh("wrapped", "echo 'nosuch: not found' >&2\nexit 127");
    let out = shunt(&home, &["client", "exec", "box", "--", "sh", "-c", "nosuch; pwd"], Some(&fake));
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("rc=127"), "expected the snippet's verdict: {stderr}");
    assert!(!stderr.contains("pass --shell"), "unwarranted hint on the wrapper: {stderr}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn clean_first_arg_failure_gets_no_hint() {
    let home = home("clean");
    write_local_row(&home, "box");
    // `nosuchcmd` carries no shell syntax, so the failure is honest
    // remote feedback — the remediation hint would be noise.
    let out = shunt(&home, &["client", "exec", "box", "--", "nosuchcmd"], None);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("--shell"), "unexpected hint: {stderr}");
    assert!(stderr.contains("nosuchcmd"), "error should name the command: {stderr}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn shell_flag_parses_snippet_and_plain_argv_unchanged() {
    let home = home("shell");
    write_local_row(&home, "box");
    // --shell joins EVERY arg raw: passed as four separate args here,
    // the join must still produce one parseable line.
    let out = shunt(&home, &["client", "exec", "box", "--shell", "--", "printf", "sn;", "echo", "iff"], None);
    assert!(out.status.success(), "--shell failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "sniff\n");
    // The manual wrapper works without the flag.
    let out = shunt(&home, &["client", "exec", "box", "--", "sh", "-c", "printf sn; echo iff"], None);
    assert!(out.status.success(), "sh -c wrapper failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "sniff\n");
    // Plain argv keeps the per-arg contract: spaces inside one arg
    // stay literal.
    let out = shunt(&home, &["client", "exec", "box", "--", "printf", "%s\n", "a b"], None);
    assert!(out.status.success(), "plain argv failed: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a b\n");
    std::fs::remove_dir_all(&home).unwrap();
}
