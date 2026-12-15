//! Server-side admin args: dispatch, tunnel, spool, task ledger,
//! and the client/project/queue registry commands (§10).

use clap::{Args, Subcommand};

#[derive(Args)]
pub struct DispatchArgs {
    /// Single sweep of spool/, then exit (for tests)
    #[arg(long)]
    pub once: bool,
}

#[derive(Args)]
pub struct ServeArgs {
    /// `run` in the foreground, `up` detached, `down` stops.
    /// Bare `shunt serve` prints this command's help.
    #[command(subcommand)]
    pub action: Option<ServeAction>,
}

#[derive(Subcommand)]
pub enum ServeAction {
    /// Foreground, blocking — Ctrl-C stops
    Run(crate::server::web::ServeFlags),
    /// Detached background start: pidfile + serve.log under
    /// $SHUNT_HOME. Converges when one is already up (explicit
    /// flags that differ from the running argv are refused)
    Up(crate::server::web::ServeFlags),
    /// Stop the background instance (SIGTERM, verifies the pidfile's
    /// cmdline before signaling; a no-op when nothing runs)
    Down,
    /// Hard restart the background instance: stop, then start on the
    /// installed binary (serve holds no in-flight work, so the cost is
    /// a brief port gap plus one dropped websocket per open page).
    /// Falls through to `up` when nothing runs; the live argv's flags
    /// carry over unless an explicit flag overrides them
    Restart(crate::server::web::ServeFlags),
    /// Liveness, endpoint, and log path of the running instance
    Status {
        /// JSON output
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
pub struct TunnelArgs {
    #[command(subcommand)]
    pub action: TunnelAction,
    /// Client name (default: server.toml `default_client`)
    // global: spec §10 documents `tunnel up|down|status -c client`.
    #[arg(short, long, global = true)]
    pub client: Option<String>,
}

#[derive(Subcommand)]
pub enum TunnelAction {
    /// Open the reverse tunnel: box-side SOCKS5 on 127.0.0.1:<port>,
    /// exiting via the dev machine's network
    Up {
        /// SOCKS5 listen port on the box (default 1080)
        #[arg(long)]
        port: Option<u16>,
    },
    /// Tear the tunnel down and clean the proxy from the box's env
    Down,
    /// Report liveness and port
    Status,
}

#[derive(Args)]
pub struct SpoolCmd {
    #[command(subcommand)]
    pub action: SpoolAction,
}

#[derive(Subcommand)]
pub enum SpoolAction {
    /// List staged entries oldest-first
    Ls,
    /// Remove a staged entry by task id
    #[command(visible_alias = "rm")]
    Remove { task_id: String },
    /// Hold a staged entry: the dispatcher skips it until released.
    /// Task id or unique prefix; REASON is a free-form note
    Hold { task_id: String, reason: Option<String> },
    /// Release a held entry so the next dispatch sweep delivers it.
    /// Task id or unique prefix
    Release { task_id: String },
}

#[derive(Args)]
pub struct TaskCmd {
    #[command(subcommand)]
    pub action: TaskAction,
}

#[derive(Subcommand)]
pub enum TaskAction {
    /// List recorded tasks (pushed_at order)
    Ls {
        /// Emit one JSON object per line
        #[arg(long)]
        json: bool,
    },
    /// Show one task by spool id; when no outcome is recorded yet,
    /// queries the client's live status and writes a terminal
    /// result back to the ledger + events.jsonl
    Show {
        /// Task id as printed by `submit` (unique prefix works)
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Print the server-side event stream (events.jsonl)
    Events,
}

#[derive(Args)]
pub struct ClientCmd {
    #[command(subcommand)]
    pub action: ClientAction,
}

/// Fields of `client add` — a struct variant would dwarf the enum's
/// other arms (clippy::large_enum_variant), so it is an Args tuple.
#[derive(Args)]
pub struct ClientAddArgs {
    /// Registry name
    pub name: String,
    /// Vendor template under etc/vendors/ (e.g. autodl)
    #[arg(long)]
    pub template: Option<String>,
    /// SSH host
    #[arg(long)]
    pub host: Option<String>,
    /// SSH port
    #[arg(long)]
    pub port: Option<u16>,
    /// SSH user (template default: root)
    #[arg(long)]
    pub user: Option<String>,
    /// SSH private key path (default: generated; --key "" suppresses generation)
    #[arg(long)]
    pub key: Option<String>,
    /// SSH password for one-time key deploy; with --key "", enables password-only SSH_ASKPASS auth. --password alone still generates a key
    #[arg(long)]
    pub password: Option<String>,
    /// Queue dir on the box (template default: deploy_root/queue)
    #[arg(long)]
    pub qroot: Option<String>,
    /// Vendor work root (template default for autodl: /root/autodl-tmp)
    #[arg(long)]
    pub deploy_root: Option<String>,
    /// Local loopback client (no SSH); the built-in `localhost`
    /// row is always local regardless (design.md §4.1, §5)
    #[arg(long)]
    pub local: bool,
    /// Billing lifetime: "unlimited", "metered", or an ISO-8601
    /// timestamp for a subscription deadline
    #[arg(long)]
    pub expire: Option<String>,
    /// Shell snippet sourced before every task on this box
    /// (e.g. "source ~/miniconda3/etc/profile.d/conda.sh && conda activate ribo")
    #[arg(long)]
    pub env_setup: Option<String>,
    /// Shell for task wrappers + env_setup (default bash)
    #[arg(long)]
    pub shell: Option<String>,
    /// Vendor reassigns IP/port across restarts (AutoDL does not)
    #[arg(long)]
    pub endpoint_rotates: bool,
    /// Explicit local path for the binary bootstrap ships
    /// (§15); stored on the row so re-bootstraps reuse it
    #[arg(long)]
    pub bin_path: Option<String>,
    /// Dev-machine shell snippet enforcing a reachability
    /// precondition before ssh (design.md §4.1): runs once per
    /// call after the first connect failure — or before the first
    /// attempt while the client is already marked unreachable.
    /// Must be idempotent and non-interactive (stdin is null);
    /// resident preconditions hand off to a supervisor — a
    /// foreground keepalive is killed at the hook deadline
    #[arg(long)]
    pub pre_connect: Option<String>,
    /// Box is shared with other people/workloads — server-side
    /// `shutdown on` then refuses to arm idle poweroff
    #[arg(long)]
    pub shared: bool,
    /// Write <qroot>/exit_on_idle at bootstrap: daemon exits once
    /// the queue drains instead of staying resident (revived on
    /// next dispatch)
    #[arg(long)]
    pub exit_on_idle: bool,
    /// Initial queue name (default: default)
    #[arg(long)]
    pub queue: Option<String>,
    /// Dev-local reference knowledge printed by `client show` and status JSON.
    /// Repeat to set multiple keys. Never pushed to the box. Must not carry secrets
    #[arg(long, value_name = "KEY=VALUE", value_parser = note_pair)]
    pub note: Vec<(String, String)>,
}

/// Splitting once preserves `=` inside note values.
fn note_pair(raw: &str) -> Result<(String, String), String> {
    let Some((key, value)) = raw.split_once('=') else {
        return Err(format!("expected KEY=VALUE, got '{raw}' (missing '='); example: --note datasets=/data/shared"));
    };
    if key.is_empty() {
        return Err(format!("empty note key in '{raw}': supply KEY=VALUE with a nonempty key"));
    }
    Ok((key.into(), value.into()))
}

// Add is parsed once per invocation — a fat variant is fine and
// clap cannot Box the payload, so silence the lint honestly.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum ClientAction {
    /// Register a box (server-local, zero network traffic)
    Add(ClientAddArgs),
    /// List registered boxes
    Ls,
    /// Show one client row
    Show {
        name: String,
        /// Print ssh.password verbatim. The default masks it as
        /// `********` for transcript hygiene — programmatic access
        /// reads the row file, which stays documented plaintext
        #[arg(long)]
        show_secrets: bool,
    },
    /// Update SSH connection settings or dev-local notes.
    /// Endpoint changes clear connection state that would otherwise remain
    /// pinned to the old endpoint. Notes changes leave connection state alone.
    /// Manage queue fields with `shunt queue set`. Hand-edit deploy_root and
    /// expire in clients/<name>.toml.
    Update {
        name: String,
        /// New SSH host
        #[arg(long)]
        host: Option<String>,
        /// New SSH port
        #[arg(long)]
        port: Option<u16>,
        /// New SSH user
        #[arg(long)]
        user: Option<String>,
        /// Set SSH private key path; empty clears it (empty + password enables password-only auth)
        #[arg(long)]
        key: Option<String>,
        /// New SSH password (empty clears); used for key deploy or password-only auth when ssh.key is empty
        #[arg(long)]
        password: Option<String>,
        /// Mark the vendor as one that reassigns IP/port on restart.
        /// Pairs with --no-endpoint-rotates so a mislabeled row can
        /// be cleared (§4.1 keeps the flag update-managed); last one
        /// wins via overrides_with.
        #[arg(long, overrides_with = "no_endpoint_rotates")]
        endpoint_rotates: bool,
        /// Clear the endpoint_rotates mark on the row
        #[arg(long, overrides_with = "endpoint_rotates")]
        no_endpoint_rotates: bool,
        /// Dev-machine reachability hook run before ssh when the
        /// endpoint is unreachable (design.md §4.1; empty string
        /// clears)
        #[arg(long)]
        pre_connect: Option<String>,
        /// Per-client OpenSSH -o option (repeatable; replaces the
        /// whole ssh.options list when given). Kills the mux and
        /// resets the conn-fail streak; hand-editing rides the stale
        /// master until it exits (design.md §4.1)
        #[arg(long, overrides_with = "no_options")]
        option: Vec<String>,
        /// Clear the row's ssh.options list
        #[arg(long, overrides_with = "option")]
        no_options: bool,
        /// Set or overwrite a dev-local note (repeatable, last duplicate wins).
        /// Printed by `client show` and status JSON. Never pushed to the box.
        /// Must not carry secrets
        #[arg(long, value_name = "KEY=VALUE", value_parser = note_pair)]
        note: Vec<(String, String)>,
        /// Remove a note key (repeatable, absent keys are a no-op)
        #[arg(long, value_name = "KEY")]
        note_rm: Vec<String>,
        /// Clear the client's whole notes map
        #[arg(long, conflicts_with_all = ["note", "note_rm"])]
        no_notes: bool,
    },
    /// Deregister a box: remote stop + key revocation (best-effort),
    /// then row/keys/mux/state/spool/binding removal locally. On the
    /// reserved `localhost` this resets the row to factory defaults
    /// (it regenerates on next use — disabled=true is the opt-out).
    #[command(visible_alias = "rm")]
    Remove {
        name: String,
        /// Also `rm -rf <qroot>` on the box (queue, env, binary).
        /// Bind workdirs are reported, never deleted.
        #[arg(long)]
        purge: bool,
    },
    /// Re-collect machine facts over SSH and merge into the row
    Probe { name: String },
    /// Probe raw SSH, scp the binary, remote init + start. Binary
    /// source: --bin-path > row bin_path > current_exe; the staged
    /// candidate is smoke-classified ok/warn/error before install
    /// (design.md §15).
    Bootstrap {
        name: String,
        /// Ship this local binary instead of the running one
        /// (e.g. a musl cross-build for an old-glibc box)
        #[arg(long)]
        bin_path: Option<String>,
    },
    /// Push the row's env_setup/shell to <qroot>/env_setup + shell
    Env { name: String },
    /// List vendor templates visible to `client add --template`
    Templates,
    /// Drop the box's host key from shunt's known_hosts + kill the
    /// mux master (use after a container rebuild changed the key)
    Hostkey { name: String },
    /// Rename a client: row + name field + keypair + mux socket +
    /// state + spool refs + project bindings move together
    Rename { old: String, new: String },
    /// Run an ad-hoc command on the box through the managed ssh
    /// (mux + retries + our key/known_hosts — no flag soup). Args
    /// are quoted per-arg: one local arg = one remote word, shell
    /// metachars neutralized. A snippet needs `--shell` or an
    /// `sh -c` wrapper.
    Exec {
        name: String,
        /// Join the args raw into one command line and parse it
        /// with the remote shell (snippet mode: `id; nvidia-smi`).
        /// Parsing happens under the remote `sh`; bash-only syntax
        /// goes in as `bash -c '<snippet>'`
        #[arg(long)]
        shell: bool,
        /// Command + args, e.g. `-- ls -la /root`; a snippet needs
        /// `--shell` or `-- sh -c '<snippet>'`
        #[arg(trailing_var_arg = true, required = true)]
        cmd: Vec<String>,
    },
}

#[derive(Args)]
pub struct ProjectCmd {
    #[command(subcommand)]
    pub action: ProjectAction,
}

#[derive(Subcommand)]
pub enum ProjectAction {
    /// Register a project
    Add {
        name: String,
        /// Canonical checkout on the dev machine (path or git URL)
        #[arg(long)]
        repo: Option<String>,
        /// One-line description — helps agents pick the right project
        #[arg(long)]
        desc: Option<String>,
    },
    /// List registered projects
    Ls,
    /// Show one project row
    Show { name: String },
    /// Remove a project row
    #[command(visible_alias = "rm")]
    Remove { name: String },
    /// Bind the project to a client with a workdir + env overlay
    Bind {
        name: String,
        /// Client name (or use --client)
        #[arg(required_unless_present = "client", conflicts_with = "client")]
        client_pos: Option<String>,
        #[arg(long, required_unless_present = "client_pos")]
        client: Option<String>,
        /// Named queue; omitted resolves the client default
        #[arg(long)]
        queue: Option<String>,
        #[arg(long)]
        workdir: String,
        /// KEY=value env overlay entries (repeatable)
        #[arg(long = "env", value_name = "KEY=value")]
        env: Vec<String>,
    },
    /// Remove a binding
    Unbind {
        name: String,
        /// Client name (or use --client)
        #[arg(required_unless_present = "client", conflicts_with = "client")]
        client_pos: Option<String>,
        #[arg(long, required_unless_present = "client_pos")]
        client: Option<String>,
        /// Named queue; omitted resolves the client default
        #[arg(long)]
        queue: Option<String>,
    },
}

#[derive(Args)]
pub struct QueueCmd {
    #[command(subcommand)]
    pub action: QueueAction,
    /// Client name (default: server.toml default_client)
    #[arg(short, long, global = true)]
    pub client: Option<String>,
    #[arg(long, global = true)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum QueueAction {
    /// Add queue configuration without contacting the client
    Add {
        name: String,
        #[arg(long)]
        qroot: String,
        #[arg(long, default_value = "")]
        env_setup: String,
        #[arg(long, default_value = "bash")]
        shell: String,
        #[arg(long)]
        exit_on_idle: bool,
        #[arg(long)]
        workers: Option<u32>,
    },
    /// List all registered queues
    Ls,
    /// Show a queue's configuration
    Show { name: String },
    /// Set the execution default without contacting the client
    Default { name: String },
    /// Patch one queue's fields in place — `add` refuses an existing
    /// name, so this is the single-field update path (design.md §4).
    /// Only passed flags change; empty strings clear env_setup/shell,
    /// --no-* forms clear exit_on_idle/workers. Server-local like
    /// `add`: a live box picks the values up on `queue env` (or a
    /// re-bootstrap); a moved qroot retargets wire ops, so relocate
    /// the queue on the box rather than just renaming its root.
    Set {
        name: String,
        /// New queue root on the box (must be absolute)
        #[arg(long)]
        qroot: Option<String>,
        /// Shell snippet sourced before every task (empty clears)
        #[arg(long)]
        env_setup: Option<String>,
        /// Shell for task wrappers + env_setup (empty clears to bash)
        #[arg(long)]
        shell: Option<String>,
        /// Daemon exits once the queue drains (§3.11a)
        #[arg(long, overrides_with = "no_exit_on_idle")]
        exit_on_idle: bool,
        /// Clear the exit_on_idle mark
        #[arg(long, overrides_with = "exit_on_idle")]
        no_exit_on_idle: bool,
        /// Configured worker-pool preference
        #[arg(long, overrides_with = "no_workers")]
        workers: Option<u32>,
        /// Clear the workers preference (runtime-managed)
        #[arg(long, overrides_with = "workers")]
        no_workers: bool,
    },
    /// Remove an unreferenced queue, optionally deleting its qroot
    Rm {
        name: String,
        #[arg(long)]
        purge: bool,
    },
    /// Install the binary and initialize/start one queue
    Bootstrap {
        name: String,
        #[arg(long)]
        bin_path: Option<String>,
    },
    /// Push one queue's environment
    Env { name: String },
    /// Start one queue's daemon
    Start { name: String },
    /// Drain and stop one queue's daemon
    Stop { name: String },
    /// Handoff-restart one queue's daemon (SIGUSR2 re-exec, §3.5a)
    Restart { name: String },
}
