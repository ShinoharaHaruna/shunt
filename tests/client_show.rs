//! `client show` secret masking (design.md §4.1): ssh.password
//! renders masked by default — tmux scrollback and agent-session
//! stdout record everything — and `--show-secrets` reveals it.
//! The row file stays documented plaintext for programmatic access.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn home(tag: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("shunt-client-show-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn shunt(home: &Path, args: &[&str]) -> Output {
    Command::new(common::bin()).args(args).env("SHUNT_HOME", home).env_remove("SHUNT_ROOT").output().expect("shunt run failed")
}

fn write_row(home: &Path, name: &str, extra: &str) {
    let clients = home.join("clients");
    std::fs::create_dir_all(&clients).unwrap();
    std::fs::write(clients.join(format!("{name}.toml")), format!("name = \"{name}\"\nlocal = true\nlocal_bin = {:?}\nqroot = {:?}\ndeploy_root = {:?}\n{extra}", common::bin(), home.join(format!("{name}-queue")).to_str().unwrap(), home.to_str().unwrap())).unwrap();
}

const SECRET: &str = "hunter2-do-not-leak";

#[test]
fn show_masks_password_unless_show_secrets() {
    let home = home("mask");
    write_row(&home, "box", &format!("[ssh]\npassword = \"{SECRET}\"\n"));

    let out = shunt(&home, &["client", "show", "box"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(shown.contains("password = \"********\""), "mask missing: {shown}");
    assert!(!shown.contains(SECRET), "secret leaked into default show output: {shown}");
    // Full-row parse: masking touched only the password, the rest of
    // the row survives intact.
    let row: toml::Value = toml::from_str(&shown).expect("masked output must stay valid TOML");
    assert_eq!(row["ssh"]["password"], toml::Value::from("********"));
    assert_eq!(row["local_bin"], toml::Value::from(common::bin()));

    let out = shunt(&home, &["client", "show", "box", "--show-secrets"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(shown.contains(&format!("password = \"{SECRET}\"")), "reveal missing: {shown}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn show_leaves_a_passwordless_row_alone() {
    let home = home("bare");
    write_row(&home, "box", "");
    let out = shunt(&home, &["client", "show", "box"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(!shown.contains("********"), "masked a row with no password: {shown}");
    std::fs::remove_dir_all(&home).unwrap();
}
