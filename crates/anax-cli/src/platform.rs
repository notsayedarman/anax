//! Platform adapters: the one module that branches on the operating system.
//!
//! Everything else is portable Rust. A capability a platform lacks is
//! reported as unavailable (`None` / an explicit error) instead of failing
//! silently or being assumed.

use std::process::Command;

/// Fill `buf` with cryptographically secure random bytes from the OS.
pub fn random_bytes(buf: &mut [u8]) -> std::io::Result<()> {
    getrandom::getrandom(buf).map_err(|e| std::io::Error::other(e.to_string()))
}

/// Ask a process to terminate.
pub fn terminate(pid: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status()
            .map(|_| ())
    }
    #[cfg(windows)]
    {
        // There is no SIGTERM for console processes: taskkill without /F only
        // posts WM_CLOSE to windows, so a daemon needs the forceful form.
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status()
            .map(|_| ())
    }
}

/// A command that runs `command` in the platform's shell. On Unix it is
/// bounded by `timeout` when that tool exists (Linux, usually; macOS often
/// not); on Windows it uses `cmd /C`.
pub fn shell_command(command: &str) -> Command {
    #[cfg(unix)]
    {
        if has_tool("timeout") {
            let mut cmd = Command::new("timeout");
            cmd.args(["30", "bash", "-lc", command]);
            cmd
        } else {
            let mut cmd = Command::new("bash");
            cmd.args(["-lc", command]);
            cmd
        }
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", command]);
        cmd
    }
}

fn has_tool(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// (GPU name, total MiB) from the NVIDIA driver, if present. This is the only
/// hardware assumption: no GPU is required, it just enables the VRAM budget.
pub fn gpu() -> Option<(String, u32)> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .to_string();
    let (name, mib) = line.rsplit_once(',')?;
    Some((name.trim().to_string(), mib.trim().parse().ok()?))
}

/// Free VRAM in MiB, if a driver reports it.
pub fn vram_free_mib() -> Option<u32> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=memory.total,memory.used",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (total, used) = text.lines().next()?.split_once(',')?;
    let total: u32 = total.trim().parse().ok()?;
    let used: u32 = used.trim().parse().ok()?;
    Some(total.saturating_sub(used))
}

/// Total system RAM in GiB, if the platform reports it.
pub fn ram_gib() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kib: f64 = meminfo
            .lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        Some(kib / 1024.0 / 1024.0)
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        let bytes: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
        Some(bytes / 1024.0 / 1024.0 / 1024.0)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// The OS, CPU and architecture, for the readiness report.
pub fn host() -> (String, String, String) {
    let os = if cfg!(target_os = "linux") {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|l| {
                    l.strip_prefix("PRETTY_NAME=")
                        .map(|v| v.trim_matches('"').to_string())
                })
            })
            .unwrap_or_else(|| std::env::consts::OS.to_string())
    } else {
        std::env::consts::OS.to_string()
    };
    let arch = std::env::consts::ARCH.to_string();
    let cpu = if cfg!(target_os = "linux") {
        std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find_map(|l| l.strip_prefix("model name"))
                    .map(|v| v.trim_start_matches([' ', ':', '\t']).to_string())
            })
            .unwrap_or_else(|| "unknown".into())
    } else {
        std::env::consts::ARCH.to_string()
    };
    (os, cpu, arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_bytes_fill_and_differ() {
        let (mut a, mut b) = ([0u8; 16], [0u8; 16]);
        random_bytes(&mut a).unwrap();
        random_bytes(&mut b).unwrap();
        assert_ne!(a, b, "two draws from the OS source must differ");
        assert_ne!(a, [0u8; 16]);
    }

    #[test]
    fn shell_command_runs_and_reports() {
        let mut cmd = shell_command("echo adapter-ok");
        let out = cmd.output().unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("adapter-ok"));
    }

    #[test]
    fn host_names_the_platform() {
        let (os, _cpu, arch) = host();
        // Linux reports the distribution name when /etc/os-release exists.
        assert!(!os.is_empty());
        assert_eq!(arch, std::env::consts::ARCH);
    }
}
