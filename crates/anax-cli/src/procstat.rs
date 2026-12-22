//! Peak memory of a child process tree: RSS from /proc plus per-process VRAM
//! rows from nvidia-smi. Linux only, like the rest of the measurement code.
//!
//! One implementation for `anax measure` and for the organ processes the
//! engine daemon runs, so a sense's reported numbers are measured, not guessed.

use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Peak resources of one command run.
#[derive(Debug, Clone)]
pub struct ProcessMeasurement {
    pub wall: Duration,
    pub peak_rss_kib: u64,
    pub peak_vram_mib: u32,
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// PIDs of `root` and all its descendants, read from /proc.
fn process_tree(root: u32) -> BTreeSet<u32> {
    let mut parent_of: BTreeMap<u32, u32> = BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for e in entries.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
                continue;
            };
            // comm can contain spaces and parentheses: parse after the last ')'.
            let Some((_, rest)) = stat.rsplit_once(')') else {
                continue;
            };
            if let Some(ppid) = rest.split_whitespace().nth(1).and_then(|v| v.parse().ok()) {
                parent_of.insert(pid, ppid);
            }
        }
    }
    let mut tree = BTreeSet::from([root]);
    loop {
        let before = tree.len();
        for (pid, ppid) in &parent_of {
            if tree.contains(ppid) {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            return tree;
        }
    }
}

/// Sum the MiB of compute-app rows whose pid is in `tree`.
fn vram_in_tree(compute_apps_csv: &str, tree: &BTreeSet<u32>) -> u32 {
    let mut sum = 0;
    for line in compute_apps_csv.lines() {
        let Some((pid, mib)) = line.split_once(',') else {
            continue;
        };
        let Ok(pid) = pid.trim().parse::<u32>() else {
            continue;
        };
        if tree.contains(&pid) {
            sum += mib.trim().parse::<u32>().unwrap_or(0);
        }
    }
    sum
}

fn rss_kib(pid: u32) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .unwrap_or(0)
}

/// (RSS KiB, VRAM MiB) of `root` and its descendants right now.
pub fn tree_usage(root: u32) -> (u64, u32) {
    let tree = process_tree(root);
    let rss: u64 = tree.iter().map(|pid| rss_kib(*pid)).sum();
    let mut vram = 0u32;
    if let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-compute-apps=pid,used_memory",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        vram = vram_in_tree(&String::from_utf8_lossy(&out.stdout), &tree);
    }
    (rss, vram)
}

/// This process's resident set in KiB.
pub fn self_rss_kib() -> u64 {
    rss_kib(std::process::id())
}

fn sample(root: u32, peak_rss: &mut u64, peak_vram: &mut u32) {
    let (rss, vram) = tree_usage(root);
    *peak_rss = (*peak_rss).max(rss);
    *peak_vram = (*peak_vram).max(vram);
}

/// Spawn `command`, sample its process tree until it exits, and return the
/// peaks. With `capture`, stdout and stderr are drained by reader threads, so
/// a talkative child cannot block on a full pipe; otherwise they inherit.
pub fn run_measured(mut command: Command, capture: bool) -> std::io::Result<ProcessMeasurement> {
    if capture {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let mut child = command.spawn()?;
    let pid = child.id();
    let started = Instant::now();

    let read_all = |stream: Option<Box<dyn std::io::Read + Send>>| {
        stream.map(|mut s| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = std::io::Read::read_to_end(&mut s, &mut bytes);
                bytes
            })
        })
    };
    let stdout_reader = read_all(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    );
    let stderr_reader = read_all(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    );

    let mut peak_rss_kib = 0u64;
    let mut peak_vram_mib = 0u32;
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        sample(pid, &mut peak_rss_kib, &mut peak_vram_mib);
        std::thread::sleep(Duration::from_millis(50));
    }
    let status = child.wait()?;
    let wall = started.elapsed();
    let join = |t: Option<std::thread::JoinHandle<Vec<u8>>>| {
        t.map(|t| t.join().unwrap_or_default()).unwrap_or_default()
    };
    Ok(ProcessMeasurement {
        wall,
        peak_rss_kib,
        peak_vram_mib,
        status,
        stdout: join(stdout_reader),
        stderr: join(stderr_reader),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vram_counts_only_processes_in_the_tree() {
        let apps = "100, 512\n200, 300\n300, 128\n";
        let tree = BTreeSet::from([100u32, 300u32]);
        assert_eq!(vram_in_tree(apps, &tree), 640);
        assert_eq!(vram_in_tree("", &tree), 0);
        assert_eq!(
            vram_in_tree("bad line\n42, 10\n", &BTreeSet::from([42u32])),
            10
        );
    }

    #[cfg(unix)]
    #[test]
    fn captures_output_and_measures_a_real_child() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo hello; echo oops 1>&2; sleep 0.12"]);
        let m = run_measured(cmd, true).unwrap();
        assert!(m.status.success());
        assert_eq!(String::from_utf8_lossy(&m.stdout), "hello\n");
        assert_eq!(String::from_utf8_lossy(&m.stderr), "oops\n");
        assert!(m.wall >= Duration::from_millis(100));
        if cfg!(target_os = "linux") {
            assert!(m.peak_rss_kib > 0, "the child's RSS was sampled");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tree_usage_sees_a_live_child() {
        let mut child = Command::new("sh")
            .args(["-c", "sleep 0.3"])
            .spawn()
            .unwrap();
        let (rss, _vram) = tree_usage(child.id());
        assert!(rss > 0, "a live child has resident memory");
        child.wait().unwrap();
    }
}
