//! Sense pool: the Runtime hosts text, vision, hearing and speech senses as
//! pooled external runners (GOAL.md 6.4). At most one heavy sense is engaged
//! at a time, which is the 2 GiB pooling rule enforced in code.

use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SenseKind {
    Text,
    Vision,
    Hearing,
    Speech,
}

impl SenseKind {
    /// Text uses the generator; the other three are heavy senses.
    pub fn is_heavy(self) -> bool {
        !matches!(self, SenseKind::Text)
    }
}

/// Where a sense runs and what it loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenseSpec {
    pub runner: PathBuf,
    pub model: PathBuf,
    /// Extra files: mmproj, voices, tokenizer.
    pub aux: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolError {
    NotConfigured(SenseKind),
    OutputRequired(SenseKind),
}

/// The pooled set of configured senses and what is currently engaged.
#[derive(Debug, Clone, Default)]
pub struct SensePool {
    specs: BTreeMap<SenseKind, SenseSpec>,
    engaged: Option<SenseKind>,
}

impl SensePool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn configure(&mut self, kind: SenseKind, spec: SenseSpec) {
        self.specs.insert(kind, spec);
    }

    pub fn engaged(&self) -> Option<SenseKind> {
        self.engaged
    }

    pub fn configured(&self) -> Vec<SenseKind> {
        self.specs.keys().copied().collect()
    }

    /// Engage a sense. A heavy sense evicts the previously engaged heavy one:
    /// the pool never holds two.
    pub fn engage(&mut self, kind: SenseKind) -> Result<(), PoolError> {
        if !self.specs.contains_key(&kind) {
            return Err(PoolError::NotConfigured(kind));
        }
        self.engaged = Some(kind);
        Ok(())
    }

    pub fn release(&mut self) {
        self.engaged = None;
    }

    /// argv for one invocation. The caller must have engaged the sense.
    pub fn command(
        &self,
        kind: SenseKind,
        input: &str,
        output: Option<&str>,
    ) -> Result<Vec<String>, PoolError> {
        let spec = self
            .specs
            .get(&kind)
            .ok_or(PoolError::NotConfigured(kind))?;
        let mut cmd: Vec<String> = vec![
            spec.runner.display().to_string(),
            "-m".into(),
            spec.model.display().to_string(),
        ];
        match kind {
            SenseKind::Text => {
                cmd.extend([
                    "-c".into(),
                    "4096".into(),
                    "-p".into(),
                    input.into(),
                    "-n".into(),
                    "64".into(),
                    "--temp".into(),
                    "0".into(),
                ]);
            }
            SenseKind::Vision => {
                let mmproj = spec.aux.first().ok_or(PoolError::NotConfigured(kind))?;
                cmd.extend([
                    "--mmproj".into(),
                    mmproj.display().to_string(),
                    "-c".into(),
                    "4096".into(),
                    "--image".into(),
                    input.into(),
                    "-p".into(),
                    "Describe this image briefly.".into(),
                    "-n".into(),
                    "64".into(),
                    "--temp".into(),
                    "0".into(),
                ]);
            }
            SenseKind::Hearing => {
                cmd.extend(["-f".into(), input.into()]);
            }
            SenseKind::Speech => {
                let mmproj = spec.aux.first().ok_or(PoolError::NotConfigured(kind))?;
                let out = output.ok_or(PoolError::OutputRequired(kind))?;
                cmd.extend([
                    "--mmproj".into(),
                    mmproj.display().to_string(),
                    "-p".into(),
                    input.into(),
                    "--tts-voice".into(),
                    "af_heart".into(),
                    "--output".into(),
                    out.into(),
                ]);
            }
        }
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str) -> SenseSpec {
        SenseSpec {
            runner: PathBuf::from(format!("/bin/{name}")),
            model: PathBuf::from(format!("models/{name}.gguf")),
            aux: vec![PathBuf::from("aux.bin")],
        }
    }

    #[test]
    fn at_most_one_heavy_sense_engaged() {
        let mut pool = SensePool::new();
        pool.configure(SenseKind::Vision, spec("vision"));
        pool.configure(SenseKind::Hearing, spec("hearing"));
        pool.engage(SenseKind::Vision).unwrap();
        assert_eq!(pool.engaged(), Some(SenseKind::Vision));
        pool.engage(SenseKind::Hearing).unwrap();
        assert_eq!(
            pool.engaged(),
            Some(SenseKind::Hearing),
            "hearing must evict vision"
        );
        pool.release();
        assert_eq!(pool.engaged(), None);
    }

    #[test]
    fn unconfigured_sense_is_refused() {
        let mut pool = SensePool::new();
        assert_eq!(
            pool.engage(SenseKind::Speech),
            Err(PoolError::NotConfigured(SenseKind::Speech))
        );
        assert_eq!(
            pool.command(SenseKind::Speech, "hi", None),
            Err(PoolError::NotConfigured(SenseKind::Speech))
        );
    }

    #[test]
    fn speech_requires_output_path() {
        let mut pool = SensePool::new();
        pool.configure(SenseKind::Speech, spec("speech"));
        assert_eq!(
            pool.command(SenseKind::Speech, "hello", None),
            Err(PoolError::OutputRequired(SenseKind::Speech))
        );
        let cmd = pool
            .command(SenseKind::Speech, "hello", Some("out.wav"))
            .unwrap();
        assert!(cmd.windows(2).any(|w| w == ["--output", "out.wav"]));
    }

    #[test]
    fn commands_carry_model_and_input() {
        let mut pool = SensePool::new();
        pool.configure(SenseKind::Hearing, spec("hearing"));
        pool.configure(SenseKind::Vision, spec("vision"));
        let h = pool.command(SenseKind::Hearing, "clip.wav", None).unwrap();
        assert!(h.contains(&"clip.wav".to_string()));
        assert!(h.contains(&"models/hearing.gguf".to_string()));
        let v = pool.command(SenseKind::Vision, "img.png", None).unwrap();
        assert!(v.contains(&"img.png".to_string()));
        assert!(v.windows(2).any(|w| w == ["--mmproj", "aux.bin"]));
    }
}
