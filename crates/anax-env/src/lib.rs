//! Environment adapters and learning metrics (M11 seed).
//!
//! `MiniGrid` drives the Python MiniGrid harness over a line protocol: Rust
//! owns the loop, the environment is a replaceable process. `LearningProgress`
//! is the first metric: windowed mean return and its change from the first
//! window to the last.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub mod controller;
pub mod options;
pub mod policy_gradient;
pub mod qlearning;
pub mod rmax;
pub mod spatial;
pub mod world_model;

/// One observation from a grid environment.
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub direction: u8,
    /// Agent position on the environment grid.
    pub pos: (u8, u8),
    /// Flattened image bytes (height * width * channels).
    pub image: Vec<u8>,
    pub mission: String,
}

/// One transition.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub observation: Observation,
    pub reward: f32,
    pub done: bool,
}

/// Parse one bridge reply: `OBS <dir> <x> <y> <image bytes> <reward> <done> <mission>`.
pub fn parse_obs_line(line: &str) -> Option<Step> {
    let mut parts = line.trim_end().splitn(8, '\t');
    if parts.next()? != "OBS" {
        return None;
    }
    let direction: u8 = parts.next()?.parse().ok()?;
    let x: u8 = parts.next()?.parse().ok()?;
    let y: u8 = parts.next()?.parse().ok()?;
    let image: Vec<u8> = parts
        .next()?
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u8>().ok())
        .collect::<Option<Vec<u8>>>()?;
    let reward: f32 = parts.next()?.parse().ok()?;
    let done = parts.next()? == "1";
    let mission = parts.next().unwrap_or("").to_string();
    Some(Step {
        observation: Observation {
            direction,
            pos: (x, y),
            image,
            mission,
        },
        reward,
        done,
    })
}

/// A live MiniGrid process.
pub struct MiniGrid {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl MiniGrid {
    /// Spawn the bridge for one environment id.
    ///
    /// The bridge script is resolved against the repository root derived from
    /// this crate's manifest when it exists, so the caller's working directory
    /// does not matter (it is still inherited by the child otherwise).
    pub fn launch(env_id: &str) -> std::io::Result<Self> {
        let mut command = Command::new("uv");
        command.args(["run", "--python", "3.12", "--with", "minigrid", "python"]);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let script = root.join("scripts/minigrid_bridge.py");
        if script.exists() {
            command.current_dir(&root);
            command.arg(&script);
        } else {
            command.arg("scripts/minigrid_bridge.py");
        }
        let mut child = command
            .arg(env_id)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Ok(MiniGrid {
            child,
            stdin,
            stdout,
        })
    }

    fn request(&mut self, cmd: &str) -> std::io::Result<Step> {
        writeln!(self.stdin, "{cmd}")?;
        self.stdin.flush()?;
        let mut line = String::new();
        if self.stdout.read_line(&mut line)? == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "bridge closed",
            ));
        }
        parse_obs_line(&line).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("bad reply: {line:?}"),
            )
        })
    }

    pub fn reset(&mut self, seed: u64) -> std::io::Result<Observation> {
        Ok(self.request(&format!("reset {seed}"))?.observation)
    }

    pub fn step(&mut self, action: u8) -> std::io::Result<Step> {
        self.request(&format!("step {action}"))
    }

    /// Ask the bridge to exit and wait for it.
    pub fn close(mut self) -> std::io::Result<()> {
        let _ = writeln!(self.stdin, "close");
        let _ = self.stdin.flush();
        self.child.wait().map(|_| ())
    }
}

impl Drop for MiniGrid {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "close");
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Small deterministic RNG (xorshift64*), enough for a random-policy baseline.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

/// First learning-progress metric: windowed mean return and its trend.
#[derive(Debug, Clone, Default)]
pub struct LearningProgress {
    window: usize,
    returns: Vec<f32>,
}

impl LearningProgress {
    pub fn new(window: usize) -> Self {
        LearningProgress {
            window: window.max(1),
            returns: Vec::new(),
        }
    }

    pub fn push(&mut self, episode_return: f32) {
        self.returns.push(episode_return);
    }

    pub fn len(&self) -> usize {
        self.returns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.returns.is_empty()
    }

    /// Mean return per consecutive window.
    pub fn windows(&self) -> Vec<f32> {
        self.returns
            .chunks(self.window)
            .map(|c| c.iter().sum::<f32>() / c.len() as f32)
            .collect()
    }

    pub fn first(&self) -> Option<f32> {
        self.windows().first().copied()
    }

    pub fn last(&self) -> Option<f32> {
        self.windows().last().copied()
    }

    /// Last window minus first window: positive means progress.
    pub fn delta(&self) -> Option<f32> {
        Some(self.last()? - self.first()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_bridge_reply() {
        let step = parse_obs_line("OBS\t2\t1\t4\t0,255,1,2\t0.5\t1\tfind the goal\n").unwrap();
        assert_eq!(step.observation.direction, 2);
        assert_eq!(step.observation.pos, (1, 4));
        assert_eq!(step.observation.image, vec![0, 255, 1, 2]);
        assert_eq!(step.reward, 0.5);
        assert!(step.done);
        assert_eq!(step.observation.mission, "find the goal");
    }

    #[test]
    fn rejects_malformed_replies() {
        assert!(parse_obs_line("").is_none());
        assert!(parse_obs_line("NOPE\t1\t0\t0\t1\t0\t0\tm").is_none());
        assert!(parse_obs_line("OBS\tx\t0\t0\t1\t0\t0\tm").is_none());
        assert!(parse_obs_line("OBS\t1\t0\t0\t1,zzz\t0\t0\tm").is_none());
        assert!(parse_obs_line("OBS\t1\t1").is_none());
    }

    #[test]
    fn rng_is_deterministic_and_bounded() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..10 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let mut c = Rng::new(7);
        for _ in 0..100 {
            assert!(c.below(7) < 7);
        }
    }

    #[test]
    fn progress_windows_and_delta() {
        let mut p = LearningProgress::new(2);
        for r in [0.0, 0.0, 1.0, 1.0, 2.0, 2.0] {
            p.push(r);
        }
        assert_eq!(p.windows(), vec![0.0, 1.0, 2.0]);
        assert_eq!(p.first(), Some(0.0));
        assert_eq!(p.last(), Some(2.0));
        assert_eq!(p.delta(), Some(2.0));
    }

    #[test]
    fn progress_handles_short_streams() {
        let mut p = LearningProgress::new(4);
        assert_eq!(p.delta(), None);
        p.push(1.0);
        p.push(3.0);
        assert_eq!(p.windows(), vec![2.0]);
        assert_eq!(p.delta(), Some(0.0));
    }
}
