//! `client` subcommand dispatch: registry mutations (add, rename,
//! update, remove), endpoint ops (exec, hostkey, probe, env,
//! bootstrap), and listings.

use crate::cli::args::{ClientAction, ClientCmd};
use crate::cli::print_cols;
use crate::cli::server::{client_add, vendor_template_dirs, ClientAddOpts};
use crate::server::registry;
use anyhow::Result;

/// Shell syntax that marks a pasted snippet: whitespace would make
/// one quoted arg a "command name", the rest is control flow the
/// author meant the remote shell to parse. A deliberate literal
/// (a spaced path, a glob) can trip the gate, but only together
/// with the command-not-found verdict at the call site below.
fn has_shell_syntax(a: &str) -> bool {
    a.chars().any(|c| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')' | '<' | '>' | '$' | '`'))
}

/// The command-not-found verdict, per transport: ssh reports the
/// remote shell's rc 127; loopback spawn fails ENOENT. Both
/// formats are produced by this codebase (`transport::ssh::exec`,
/// `transport::local`) — the rc token and the spawn context are
/// ours, not remote prose.
fn command_not_found(err: &str) -> bool {
    err.contains("rc=127") || (err.contains("spawn ") && err.contains("No such file or directory"))
}

pub fn client(c: &ClientCmd) -> Result<()> {
    match &c.action {
        ClientAction::Add(a) => client_add(&a.name, a.template.as_deref(), ClientAddOpts { queue: a.queue.clone(), host: a.host.clone(), port: a.port, user: a.user.clone(), key: a.key.clone(), password: a.password.clone(), qroot: a.qroot.clone(), deploy_root: a.deploy_root.clone(), local: a.local, expire: a.expire.clone(), env_setup: a.env_setup.clone(), shell: a.shell.clone(), endpoint_rotates: a.endpoint_rotates, bin_path: a.bin_path.clone(), pre_connect: a.pre_connect.clone(), shared: a.shared, exit_on_idle: a.exit_on_idle, note: a.note.clone() }),
        ClientAction::Rename { old, new } => crate::server::client_ops::rename(old, new),
        // Fold the --endpoint-rotates / --no-endpoint-rotates pair
        // into tri-state: Some(true) sets, Some(false) clears,
        // None leaves the row field untouched.
        ClientAction::Update { name, host, port, user, key, password, endpoint_rotates, no_endpoint_rotates, pre_connect, option, no_options, note, note_rm, no_notes } => crate::server::client_ops::update(
            name,
            crate::server::client_ops::EndpointUpdate {
                host: host.clone(),
                port: *port,
                user: user.clone(),
                key: key.clone(),
                password: password.clone(),
                pre_connect: pre_connect.clone(),
                endpoint_rotates: if *endpoint_rotates {
                    Some(true)
                } else if *no_endpoint_rotates {
                    Some(false)
                } else {
                    None
                },
                options: if *no_options {
                    Some(Vec::new())
                } else if option.is_empty() {
                    None
                } else {
                    Some(option.clone())
                },
                notes: if note.is_empty() { None } else { Some(note.iter().cloned().collect()) },
                notes_rm: if note_rm.is_empty() { None } else { Some(note_rm.clone()) },
                notes_clear: *no_notes,
            },
        ),
        ClientAction::Exec { name, shell, cmd } => {
            let (c, t) = crate::server::transport::client_transport(name)?;
            // `--shell` joins the args raw into one line. The `sh -c`
            // wrap is the transport's own quoting doing the parsing:
            // join_argv keeps every arg one remote word, the login
            // shell then runs `sh -c '<joined>'`, so quoting stays
            // centralized in the transport (design.md §5) and no new
            // transport surface is minted for one CLI flag.
            let argv: Vec<String> = if *shell { vec!["sh".into(), "-c".into(), cmd.join(" ")] } else { cmd.clone() };
            // Dead-end hint, gated hard so it never names the wrong
            // fix: only on the command-not-found verdict (rc 127 over
            // ssh, a spawn ENOENT on loopback), only when some arg
            // carries shell syntax, never on the documented `sh -c`
            // wrapper (its metachar payload IS the snippet) or in
            // --shell mode. A connection failure or a real command's
            // own exit stays unhinted.
            let wrapped = cmd.len() >= 2 && matches!(cmd[0].as_str(), "sh" | "bash" | "dash") && cmd[1] == "-c";
            let trap = !*shell && !wrapped && cmd.iter().any(|a| has_shell_syntax(a));
            match t.exec(&c, &argv, None) {
                Ok(out) => {
                    print!("{out}");
                    Ok(())
                }
                Err(e) => {
                    let msg = format!("{e:#}");
                    if trap && command_not_found(&msg) {
                        Err(e.context(format!("args are quoted per-arg, so shell syntax in them never reached the remote shell; pass --shell, or wrap the snippet: `shunt client exec {name} -- sh -c '<snippet>'`")))
                    } else {
                        Err(e)
                    }
                }
            }
        }
        ClientAction::Hostkey { name } => {
            let c = registry::load_client(name)?;
            crate::server::client_ops::rekey(&c)?;
            println!("host key dropped: {}", name);
            Ok(())
        }
        ClientAction::Templates => {
            let mut rows = Vec::new();
            for d in vendor_template_dirs() {
                if let Ok(rd) = std::fs::read_dir(&d) {
                    for e in rd.flatten() {
                        if let Some(n) = e.file_name().to_str().and_then(|s| s.strip_suffix(".toml")) {
                            rows.push(vec![n.to_string(), d.display().to_string()]);
                        }
                    }
                }
            }
            print_cols(&rows);
            Ok(())
        }
        ClientAction::Ls => {
            for n in registry::list_clients()? {
                println!("{n}");
            }
            Ok(())
        }
        ClientAction::Show { name, show_secrets } => {
            let mut e = registry::load_client_entry(name)?;
            // Transcript hygiene, not a security boundary: tmux
            // scrollback and agent-session stdout record everything,
            // so the password renders masked unless explicitly
            // revealed. The row file stays documented plaintext —
            // scripts read it directly.
            const SECRET_MASK: &str = "********";
            if !*show_secrets && !e.ssh.password.is_empty() {
                e.ssh.password = SECRET_MASK.into();
            }
            if let Some(inactive) = registry::inactive_reason(&e, registry::conn_fail_streak(&e)) {
                println!("# inactive: {inactive}");
            }
            println!("{}", toml::to_string_pretty(&e)?);
            Ok(())
        }
        ClientAction::Remove { name, purge } => {
            if name == "localhost" {
                // rm on the reserved loopback = factory reset:
                // materialize the row, then delete it — the
                // defaults regenerate on next use (this is also
                // how a disabled localhost row comes back).
                if let Ok(client) = registry::load_client(name) {
                    let queues = registry::queue_names(&client);
                    anyhow::ensure!(queues.len() == 1 && queues[0] == registry::DEFAULT_QUEUE, "localhost has named queues ({}); refusing factory reset because it would erase their configuration without stopping daemons. Run `shunt queue stop NAME -c localhost` for each queue, then back up clients/localhost.toml and reset the row manually after checking its qroots", queues.join(", "));
                }
                return registry::remove("clients", name);
            }
            crate::server::client_ops::remove(name, *purge)
        }
        ClientAction::Probe { name } => {
            let (_, t) = crate::server::transport::client_transport(name)?;
            crate::server::client_ops::probe(t.as_ref(), name)
        }
        ClientAction::Env { name } => {
            let (_, t) = crate::server::transport::client_transport(name)?;
            crate::server::client_ops::push_env(t.as_ref(), name)?;
            println!("env pushed: {}", name);
            Ok(())
        }
        ClientAction::Bootstrap { name, bin_path } => {
            let (_, t) = crate::server::transport::client_transport(name)?;
            crate::server::client_ops::bootstrap(t.as_ref(), name, bin_path.as_deref())
        }
    }
}
