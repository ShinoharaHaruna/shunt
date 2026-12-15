//! The status envelope's failure remediation (design.md §4.1): a
//! queue that cannot answer carries `hint` alongside `error`, the
//! same sentence the text path appends; answered queues omit it.
//! The three failure arms (transport, dead endpoint, drift) run
//! against a fake `ssh` prepended to PATH.

mod common;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// One sentence, pinned: both surfaces must spell it identically.
const HINT: &str = "re-run `shunt client bootstrap dead` if the queue binary is missing or stale";

/// An ssh row whose transport is a fake `ssh` script: argv is
/// ignored, the script decides stdout/stderr/exit.
fn write_ssh_row(home: &Path, name: &str) {
    let clients = home.join("clients");
    std::fs::create_dir_all(&clients).unwrap();
    std::fs::write(clients.join(format!("{name}.toml")), format!("name = \"{name}\"\nqroot = {:?}\ndeploy_root = {:?}\n\n[ssh]\nhost = \"127.0.0.1\"\nport = 22\nuser = \"u\"\n", home.join(format!("{name}-queue")).to_str().unwrap(), home.to_str().unwrap())).unwrap();
}

/// Install a fake `ssh` ahead on PATH; returns the dir to prepend.
fn fake_ssh(tag: &str, script: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("shunt-hint-fakessh-{tag}-{}", std::process::id()));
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

fn home(tag: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("shunt-status-hint-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn shunt(home: &Path, args: &[&str]) -> Output {
    shunt_on_path(home, args, None)
}

fn shunt_on_path(home: &Path, args: &[&str], path_extra: Option<&Path>) -> Output {
    let mut c = Command::new(common::bin());
    c.args(args).env("SHUNT_HOME", home).env("SHUNT_STATE", home.join("boxstate")).env_remove("SHUNT_ROOT");
    if let Some(dir) = path_extra {
        let old = std::env::var("PATH").unwrap_or_default();
        c.env("PATH", format!("{}:{old}", dir.display()));
    }
    c.output().expect("shunt run failed")
}

fn run_ok_on(home: &Path, args: &[&str], path_extra: Option<&Path>) -> String {
    let out = shunt_on_path(home, args, path_extra);
    assert!(out.status.success(), "{args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn run_ok(home: &Path, args: &[&str]) -> String {
    let out = shunt(home, args);
    assert!(out.status.success(), "{args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn write_row(home: &Path, name: &str, extra: &str) {
    let root = home.join(format!("{name}-queue"));
    run_ok(home, &["init", "--root", root.to_str().unwrap()]);
    let clients = home.join("clients");
    std::fs::create_dir_all(&clients).unwrap();
    std::fs::write(clients.join(format!("{name}.toml")), format!("name = \"{name}\"\nlocal = true\nlocal_bin = {:?}\nqroot = {:?}\ndeploy_root = {:?}\n{extra}", common::bin(), root.to_str().unwrap(), home.to_str().unwrap())).unwrap();
}

/// Point `local_bin` at a missing binary: the loopback transport
/// errors, which is the queue-unreachable shape this file probes.
fn break_row_bin(home: &Path, name: &str) {
    let path = home.join(format!("clients/{name}.toml"));
    let mut row: toml::Value = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    row["local_bin"] = toml::Value::String(home.join("missing-shunt").display().to_string());
    std::fs::write(path, toml::to_string(&row).unwrap()).unwrap();
}

#[test]
fn unreachable_queue_json_carries_the_same_hint_as_text() {
    let home = home("dead");
    write_row(&home, "dead", "");
    break_row_bin(&home, "dead");

    let value: Value = serde_json::from_str(&run_ok(&home, &["status", "-c", "dead", "--json"])).unwrap();
    let queue = &value["queues"]["default"];
    assert_eq!(queue["reachable"], false);
    assert!(queue["error"].is_string(), "raw transport error expected: {queue}");
    let hint = queue["hint"].as_str().expect("envelope hint missing");
    assert_eq!(hint, HINT, "envelope hint must be the pinned sentence");

    // The text caller keeps the sentence it always had.
    let out = shunt(&home, &["status", "-c", "dead"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(HINT), "text hint lost: {stderr}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn answered_queue_omits_the_hint() {
    let home = home("live");
    write_row(&home, "live", "");
    // `status --all --json` renders the ClientStatus envelope even
    // for a reachable queue — the skip_serializing_if contract keeps
    // a healthy answer free of failure fields.
    let value: Value = serde_json::from_str(&run_ok(&home, &["status", "--all", "--json"])).unwrap();
    let queue = &value["clients"]["live"]["queues"]["default"];
    assert_eq!(queue["reachable"], true);
    assert!(queue.get("hint").is_none(), "answered queue must not carry a hint: {queue}");
    assert!(queue.get("error").is_none());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn transport_error_carries_hint_and_error_stays_raw() {
    let home = home("tport");
    write_ssh_row(&home, "dead");
    // Nonzero remote exit without conn evidence: the Transport arm.
    let fake = fake_ssh("tport", "echo 'ssh u@127.0.0.1:22 rc=3: engine says no' >&2\nexit 3");
    let value: Value = serde_json::from_str(&run_ok_on(&home, &["status", "-c", "dead", "--json"], Some(&fake))).unwrap();
    let queue = &value["queues"]["default"];
    assert_eq!(queue["reachable"], false);
    let error = queue["error"].as_str().expect("error missing");
    assert!(error.contains("rc=3"), "raw transport error expected: {error}");
    assert_eq!(queue["hint"].as_str().expect("hint missing"), HINT);
    // The client-level error joins the per-queue error without the hint prose.
    let joined = value["error"].as_str().expect("client error missing");
    assert!(joined.contains("rc=3") && !joined.contains("bootstrap"), "joined error must stay raw: {joined}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn conn_down_and_drift_queues_carry_the_hint() {
    let home = home("arms");
    write_ssh_row(&home, "dead");
    // rc 255 burns the conn-fail streak: the ConnDown arm (dead endpoint).
    let fake = fake_ssh("arms255", "exit 255");
    let value: Value = serde_json::from_str(&run_ok_on(&home, &["status", "-c", "dead", "--json"], Some(&fake))).unwrap();
    let queue = &value["queues"]["default"];
    assert_eq!(queue["reachable"], false);
    assert!(queue["error"].as_str().expect("error missing").contains("unreachable"), "dead-endpoint error expected");
    assert_eq!(queue["hint"].as_str().expect("hint missing"), HINT);

    // An answered payload that is not wire v1: the Drift arm — the
    // box DID answer, and its error already embeds a remediation with
    // a placeholder; the hint field supplies the concrete name.
    let fake = fake_ssh("armsdrift", "echo '{\"protocol\":2,\"ok\":false}'\nexit 0");
    let value: Value = serde_json::from_str(&run_ok_on(&home, &["status", "-c", "dead", "--json"], Some(&fake))).unwrap();
    let queue = &value["queues"]["default"];
    assert_eq!(queue["reachable"], true);
    assert!(queue["error"].as_str().expect("error missing").contains("wire protocol mismatch"), "drift error expected");
    assert_eq!(queue["hint"].as_str().expect("hint missing"), HINT);
    std::fs::remove_dir_all(&home).unwrap();
}
