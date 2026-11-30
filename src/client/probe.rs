//! Machine facts probe (design.md §8). cgroup-aware: `cpu.max` /
//! `cpu.cfs_quota_us` for cores, `memory.max` / `memory.limit_in_bytes`
//! for memory; `nproc`/`free` only as fallback and marked suspect.

use crate::proto::wire::ProbeReport;
use std::process::Command;

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// Cgroup-aware CPU count: `cpu.max` (v2) or cfs quota/period (v1);
/// `nproc` only as a suspect fallback (it reports the host on AutoDL).
pub fn cgroup_cores() -> Option<u32> {
    cores_and_source().0
}

/// `cores` plus its provenance: `true` = host-reported `nproc`
/// fallback — suspect sizing data (design.md §8).
fn cores_and_source() -> (Option<u32>, bool) {
    if let Some(max) = read("/sys/fs/cgroup/cpu.max") {
        let mut it = max.split_whitespace();
        let Some(quota) = it.next() else {
            return (None, true);
        };
        let period: u64 = it.next().and_then(|p| p.parse().ok()).unwrap_or(100_000);
        if quota != "max" {
            if let Ok(q) = quota.parse::<u64>() {
                if period > 0 {
                    return (Some((q.div_ceil(period)).max(1) as u32), false);
                }
            }
        }
    }
    let quota = read("/sys/fs/cgroup/cpu/cpu.cfs_quota_us").and_then(|s| s.parse::<i64>().ok());
    let period = read("/sys/fs/cgroup/cpu/cpu.cfs_period_us").and_then(|s| s.parse::<u64>().ok());
    if let (Some(q), Some(p)) = (quota, period) {
        if q > 0 && p > 0 {
            return (Some(((q as u64).div_ceil(p)).max(1) as u32), false);
        }
    }
    (run("nproc", &[]).and_then(|s| s.trim().parse().ok()), true)
}

/// Cgroup-aware memory in GiB plus provenance; the /proc/meminfo
/// fallback is a host value on AutoDL — suspect, like `nproc`.
fn mem_gb_and_source() -> (Option<f64>, bool) {
    const GIB: f64 = 1_073_741_824.0;
    if let Some(max) = read("/sys/fs/cgroup/memory.max") {
        if let Ok(b) = max.parse::<u64>() {
            return (Some(b as f64 / GIB), false);
        }
    }
    if let Some(b) = read("/sys/fs/cgroup/memory/memory.limit_in_bytes").and_then(|s| s.parse::<u64>().ok()) {
        // v1 reports ~i64::MAX when unbounded
        if b < (1u64 << 60) {
            return (Some(b as f64 / GIB), false);
        }
    }
    (read("/proc/meminfo").and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).map(|kb| kb as f64 * 1024.0 / GIB)), true)
}

fn nvidia_smi() -> Option<(Option<String>, Option<String>, Option<String>)> {
    let q = run("nvidia-smi", &["--query-gpu=name,driver_version", "--format=csv,noheader"]);
    let (gpu, driver) = q.as_deref().and_then(|s| s.lines().next()).and_then(|l| l.split_once(',')).map(|(g, d)| (g.trim().to_string(), d.trim().to_string())).map(|(g, d)| (Some(g), Some(d))).unwrap_or((None, None));
    // CUDA version only appears in the header output
    let cuda = run("nvidia-smi", &[]).and_then(|s| {
        let marker = "CUDA Version:";
        let pos = s.find(marker)?;
        s[pos + marker.len()..].split_whitespace().next().map(|v| v.trim_end_matches('|').to_string())
    });
    if gpu.is_none() && cuda.is_none() {
        return None;
    }
    Some((gpu, driver, cuda))
}

/// Parse `df -Pk` output into (total KiB, available KiB, mount point).
/// `-P` forbids line wrapping, so the last line is always the data
/// row; the mount point is everything from field 6 on — it can
/// itself contain spaces. Still fail gracefully on short/garbage
/// lines.
fn parse_df_pk(out: &str) -> Option<(u64, u64, String)> {
    let line = out.lines().last()?;
    let f: Vec<&str> = line.split_whitespace().collect();
    let total = f.get(1)?.parse().ok()?;
    let avail = f.get(3)?.parse().ok()?;
    let mount = f.get(5..).filter(|m| !m.is_empty())?.join(" ");
    Some((total, avail, mount))
}

/// One `df -Pk` reading on the filesystem containing `path`:
/// total / available MiB and the mount point.
pub struct DiskStat {
    pub total_mb: u64,
    pub avail_mb: u64,
    pub mount: String,
}

pub fn disk_stat(path: &str) -> Option<DiskStat> {
    // POSIX `df -Pk`: busybox-compatible, unlike GNU-only -B1/--output.
    let out = run("df", &["-Pk", path])?;
    let (total_kib, avail_kib, mount) = parse_df_pk(&out)?;
    Some(DiskStat { total_mb: total_kib / 1024, avail_mb: avail_kib / 1024, mount })
}

fn disk_free_gb(path: &str) -> Option<f64> {
    // The 2-decimal rounding at the call site absorbs the MiB
    // truncation done by `disk_stat`.
    disk_stat(path).map(|s| s.avail_mb as f64 / 1024.0)
}

/// Can this box do root things: real root (`id -u` = 0) or
/// passwordless sudo. Feeds the `can_root` fact (design.md §8).
fn can_root() -> Option<bool> {
    let uid = run("id", &["-u"])?;
    if uid.trim() == "0" {
        return Some(true);
    }
    let ok = Command::new("sudo").args(["-n", "true"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    Some(ok)
}

/// Best-guess poweroff command for `facts.shutdown_cmd` (design.md
/// §8): `systemctl poweroff` when systemd is live, else `shutdown`,
/// else `poweroff`, else none. Advisory — a container may have the
/// binary but lack CAP_SYS_BOOT; the row's `shutdown_cmd` overrides.
fn shutdown_cmd() -> Option<String> {
    let have = |name: &str| Command::new("sh").args(["-c", &format!("command -v {name} >/dev/null 2>&1")]).status().map(|s| s.success()).unwrap_or(false);
    if std::path::Path::new("/run/systemd/system").is_dir() && have("systemctl") {
        Some("systemctl poweroff".into())
    } else if have("shutdown") {
        Some("shutdown".into())
    } else if have("poweroff") {
        Some("poweroff".into())
    } else {
        None
    }
}

/// The box's libc (`glibc 2.35` / `musl 1.2.4`) — decides whether a
/// shipped binary can start here (design.md §15). `2>&1` merges
/// stderr: musl's ldd writes Version there.
fn libc_version() -> Option<String> {
    let out = Command::new("sh").args(["-c", "ldd --version 2>&1"]).output().ok()?;
    crate::proto::libc::parse_ldd_version(&String::from_utf8_lossy(&out.stdout)).map(|l| l.to_string())
}

/// This binary's own max glibc need (§15) — a local file read, no
/// subprocess; cheap enough for the status poll path too.
fn needs_glibc() -> Option<String> {
    crate::proto::libc::self_glibc_need().map(|(a, b)| format!("{a}.{b}"))
}

fn python_version() -> Option<String> {
    // `python3 --version` prints to stdout on 3.x, but some builds
    // answer on stderr — and either way a success-with-empty-output
    // must report `null`, never a bogus `""`.
    let out = Command::new("python3").arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let s = if stdout.trim().is_empty() { stderr.trim() } else { stdout.trim() };
    if s.is_empty() {
        return None;
    }
    Some(s.strip_prefix("Python ").unwrap_or(s).to_string())
}

/// Collect facts about this box (design.md §8).
pub fn collect(deploy_root: &str) -> ProbeReport {
    let (gpu, driver, cuda) = nvidia_smi().unwrap_or((None, None, None));
    let (cores, cores_suspect) = cores_and_source();
    let (mem_gb, mem_gb_suspect) = mem_gb_and_source();
    ProbeReport { protocol: crate::proto::wire::PROTOCOL_VERSION, gpu, driver, cuda, cores, cores_suspect, mem_gb: mem_gb.map(|g| (g * 100.0).round() / 100.0), mem_gb_suspect, disk_free_gb: disk_free_gb(deploy_root).map(|g| (g * 100.0).round() / 100.0), python: python_version(), can_root: can_root(), shutdown_cmd: shutdown_cmd(), libc: libc_version(), needs_glibc: needs_glibc() }
}

#[cfg(test)]
mod tests {
    use super::parse_df_pk;

    #[test]
    fn parses_df_pk_output() {
        let out = "Filesystem     1024-blocks     Used Available Capacity Mounted on\n\
                   /dev/vda1        51473868 20971520  30502348      41% /\n";
        let (total, avail, mount) = parse_df_pk(out).unwrap();
        assert_eq!(total, 51473868);
        assert_eq!(avail, 30502348);
        assert_eq!(mount, "/");
    }

    /// A mount point can itself contain spaces — `Mounted on` is the
    /// LAST column, so everything from field 6 joins back together.
    #[test]
    fn parses_mount_with_spaces() {
        let out = "Filesystem     1024-blocks     Used Available Capacity Mounted on\n\
                   /dev/sdb1        1048576   524288   524288      50% /mnt/my disk\n";
        let (total, avail, mount) = parse_df_pk(out).unwrap();
        assert_eq!(total, 1048576);
        assert_eq!(avail, 524288);
        assert_eq!(mount, "/mnt/my disk");
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse_df_pk(""), None);
        assert_eq!(parse_df_pk("df: /x: no such\n"), None);
        assert_eq!(parse_df_pk("a b c\n"), None);
    }
}
