//! Durable layer for the Mind Image (D10): an append-only journal with replay
//! and torn-tail handling, plus the durable save/open protocol.
//!
//! Record: magic `MJRN`, payload length (u32), payload checksum (u64 FNV-1a),
//! payload (an encoded `.mosaic` image).
//!
//! Protocol for a durable write:
//! 1. append the new image to `<image>.journal` and sync it,
//! 2. save the image atomically (temp file + rename),
//! 3. truncate the journal.
//!
//! On open, the newest complete journal record wins; an incomplete or
//! checksum-mismatched tail is ignored, which is exactly a crash during step 1.
//! Policy: all durable writes go through this protocol. A direct `save_atomic`
//! outside it can leave the journal stale.

use crate::image::{ImageError, MindImage, fnv1a};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"MJRN";
const HEADER: usize = 4 + 4 + 8;
const MAX_PAYLOAD: u32 = 1 << 30;

fn journal_path(image: &Path) -> PathBuf {
    let name = image
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("mind.mosaic");
    image.with_file_name(format!("{name}.journal"))
}

/// Append-only journal of pending Mind Image states.
#[derive(Debug, Clone)]
pub struct Journal {
    pub path: PathBuf,
}

impl Journal {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Journal { path: path.into() }
    }

    /// Journal for a given image path.
    pub fn beside(image: &Path) -> Self {
        Journal::new(journal_path(image))
    }

    /// Append one complete record and sync it.
    pub fn append(&self, image: &MindImage) -> std::io::Result<()> {
        let payload = image.encode().map_err(std::io::Error::other)?;
        if payload.len() > MAX_PAYLOAD as usize {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "image too large to journal",
            ));
        }
        let mut rec = Vec::with_capacity(HEADER + payload.len());
        rec.extend_from_slice(MAGIC);
        rec.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        rec.extend_from_slice(&fnv1a(&payload).to_le_bytes());
        rec.extend_from_slice(&payload);
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        f.write_all(&rec)?;
        f.sync_all()
    }

    /// Newest complete record, or none. Torn or corrupt tails are ignored by
    /// resynchronizing on the next record magic; a record with a valid checksum
    /// that does not decode is an integrity error, not a torn write.
    pub fn latest(&self) -> Result<Option<MindImage>, ImageError> {
        if !self.path.exists() {
            return Ok(None);
        }
        let bytes = std::fs::read(&self.path)?;
        let mut pos = 0;
        let mut last: Option<MindImage> = None;
        while pos + HEADER <= bytes.len() {
            let resync = || {
                bytes[pos + 1..]
                    .windows(MAGIC.len())
                    .position(|w| w == MAGIC)
                    .map(|off| pos + 1 + off)
            };
            if &bytes[pos..pos + 4] != MAGIC {
                match resync() {
                    Some(next) => {
                        pos = next;
                        continue;
                    }
                    None => break,
                }
            }
            let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap());
            let crc = u64::from_le_bytes(bytes[pos + 8..pos + 16].try_into().unwrap());
            let start = pos + HEADER;
            let end = start + len as usize;
            if len > MAX_PAYLOAD || end > bytes.len() {
                match resync() {
                    Some(next) => {
                        pos = next;
                        continue;
                    }
                    None => break, // torn tail: payload not fully written
                }
            }
            let payload = &bytes[start..end];
            if fnv1a(payload) != crc {
                match resync() {
                    Some(next) => {
                        pos = next;
                        continue;
                    }
                    None => break, // torn tail: partial write or corruption
                }
            }
            last = Some(MindImage::decode(payload)?);
            pos = end;
        }
        Ok(last)
    }

    /// Remove the journal after a successful image save.
    pub fn truncate(&self) -> std::io::Result<()> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Durable save: journal, atomic image save, truncate journal.
pub fn save_durable(image: &MindImage, path: &Path) -> std::io::Result<()> {
    let journal = Journal::beside(path);
    journal.append(image)?;
    image.save_atomic(path)?;
    journal.truncate()
}

/// Durable open: replay a pending journal record if it is newer than the image.
pub fn open_durable(path: &Path) -> Result<MindImage, ImageError> {
    let pending = Journal::beside(path).latest()?;
    let image = MindImage::load(path);
    match (pending, image) {
        (Some(j), Ok(i)) => Ok(if j.identity.version > i.identity.version {
            j
        } else {
            i
        }),
        (Some(j), Err(_)) => Ok(j),
        (None, image) => image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Facet, FacetKind};

    fn image(version: u64) -> MindImage {
        let mut img = MindImage::new("compact-mosaic", version);
        img.add_facet(
            "skills/demo",
            Facet {
                id: version,
                kind: FacetKind::Skill,
                name: format!("m{version}"),
                content: "fn".into(),
                verified: true,
            },
        );
        img.append_ledger("test", format!("version {version}"));
        img
    }

    fn tmpdir() -> PathBuf {
        let base = if Path::new("/tmp/opencode").exists() {
            PathBuf::from("/tmp/opencode")
        } else {
            std::env::temp_dir()
        };
        let d = base.join(format!(
            "mosaic-journal-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn durable_roundtrip_truncates_journal() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        let img = image(1);
        save_durable(&img, &path).unwrap();
        assert!(!Journal::beside(&path).path.exists());
        assert_eq!(open_durable(&path).unwrap(), img);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pending_journal_wins_over_older_image() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        image(1).save_atomic(&path).unwrap();
        // Simulate a crash after step 1: journal has the newer state, image is old.
        Journal::beside(&path).append(&image(2)).unwrap();
        assert_eq!(open_durable(&path).unwrap().identity.version, 2);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn newer_image_wins_over_a_stale_journal_record() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        image(2).save_atomic(&path).unwrap();
        // A crash before truncation left an older record behind.
        Journal::beside(&path).append(&image(1)).unwrap();
        assert_eq!(open_durable(&path).unwrap().identity.version, 2);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn torn_tail_is_ignored() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        let journal = Journal::beside(&path);
        journal.append(&image(1)).unwrap();
        let good = std::fs::read(&journal.path).unwrap();
        // Append a record with a truncated payload: a torn write.
        let mut torn = good.clone();
        torn.extend_from_slice(MAGIC);
        torn.extend_from_slice(&100u32.to_le_bytes());
        torn.extend_from_slice(&0u64.to_le_bytes());
        torn.extend_from_slice(b"only a few bytes");
        std::fs::write(&journal.path, &torn).unwrap();
        assert_eq!(journal.latest().unwrap().unwrap().identity.version, 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bad_checksum_tail_is_ignored() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        let journal = Journal::beside(&path);
        journal.append(&image(1)).unwrap();
        let mut bytes = std::fs::read(&journal.path).unwrap();
        let n = bytes.len();
        bytes[n - 1] ^= 0xff; // corrupt the last payload byte
        std::fs::write(&journal.path, &bytes).unwrap();
        assert_eq!(journal.latest().unwrap(), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn record(img: &MindImage) -> Vec<u8> {
        let payload = img.encode().unwrap();
        let mut rec = Vec::new();
        rec.extend_from_slice(MAGIC);
        rec.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        rec.extend_from_slice(&fnv1a(&payload).to_le_bytes());
        rec.extend_from_slice(&payload);
        rec
    }

    #[test]
    fn undecodable_record_with_valid_checksum_is_an_error() {
        let d = tmpdir();
        let journal = Journal::beside(&d.join("mind.mosaic"));
        let payload = b"not an image";
        let mut rec = Vec::new();
        rec.extend_from_slice(MAGIC);
        rec.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        rec.extend_from_slice(&fnv1a(payload).to_le_bytes());
        rec.extend_from_slice(payload);
        std::fs::write(&journal.path, rec).unwrap();
        assert!(journal.latest().is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn corrupt_middle_record_does_not_hide_newer_valid_ones() {
        let d = tmpdir();
        let journal = Journal::beside(&d.join("mind.mosaic"));
        let mut bytes = record(&image(1));
        bytes.extend_from_slice(b"JUNKJUNKJUNK");
        bytes.extend_from_slice(&record(&image(2)));
        std::fs::write(&journal.path, bytes).unwrap();
        assert_eq!(journal.latest().unwrap().unwrap().identity.version, 2);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Build the crash state of a durable save that died after `step` of
    /// [journal append, image save, journal truncate], then recover.
    fn crash_after(step: usize, path: &Path, new: &MindImage) -> MindImage {
        let journal = Journal::beside(path);
        if step >= 1 {
            journal.append(new).unwrap();
        }
        if step >= 2 {
            new.save_atomic(path).unwrap();
        }
        open_durable(path).unwrap()
    }

    #[test]
    fn every_crash_point_recovers_a_complete_image() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        let old = image(1);
        let new = image(2);
        for step in 0..=3 {
            old.save_atomic(&path).unwrap();
            Journal::beside(&path).truncate().unwrap();
            let recovered = crash_after(step, &path, &new);
            assert_eq!(recovered.verify_ledger(), Ok(()), "step {step}");
            let expected = if step >= 1 { 2 } else { 1 };
            assert_eq!(recovered.identity.version, expected, "step {step}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_torn_journal_tail_never_hides_the_image() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        image(1).save_atomic(&path).unwrap();
        let journal = Journal::beside(&path);
        journal.append(&image(2)).unwrap();
        let mut bytes = std::fs::read(&journal.path).unwrap();
        bytes.extend_from_slice(b"MJRN\x40\x00\x00\x00garbage");
        std::fs::write(&journal.path, bytes).unwrap();
        assert_eq!(open_durable(&path).unwrap().identity.version, 2);
        // no complete record at all: the image stands
        std::fs::write(&journal.path, b"MJRN\xff\xff\xff\xff").unwrap();
        assert_eq!(open_durable(&path).unwrap().identity.version, 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_leftover_temp_file_is_ignored() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        image(1).save_atomic(&path).unwrap();
        let tmp = path.with_extension(format!("mosaic.tmp.{}", std::process::id()));
        std::fs::write(&tmp, b"partial").unwrap();
        assert_eq!(open_durable(&path).unwrap().identity.version, 1);
        assert!(
            tmp.exists(),
            "recovery leaves another process's temp file alone"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn randomized_crash_states_always_reopen_a_valid_image() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        let old = image(1);
        let new = image(2);
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..50 {
            let base = if round % 2 == 0 { &old } else { &new };
            base.save_atomic(&path).unwrap();
            Journal::beside(&path).truncate().unwrap();
            let other = if base.identity.version == 1 {
                &new
            } else {
                &old
            };
            match next() % 4 {
                0 => Journal::beside(&path).append(other).unwrap(),
                1 => other.save_atomic(&path).unwrap(),
                2 => {
                    let journal = Journal::beside(&path);
                    let mut bytes = std::fs::read(&journal.path).unwrap_or_default();
                    bytes.extend_from_slice(b"MJRN\x00\x00\x00\x00");
                    std::fs::write(&journal.path, bytes).unwrap();
                }
                _ => {}
            }
            let recovered = open_durable(&path).unwrap();
            assert_eq!(recovered.verify_ledger(), Ok(()), "round {round}");
            assert!(
                (1..=2).contains(&recovered.identity.version),
                "round {round}: version {}",
                recovered.identity.version
            );
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn newest_complete_record_wins() {
        let d = tmpdir();
        let path = d.join("mind.mosaic");
        let journal = Journal::beside(&path);
        journal.append(&image(1)).unwrap();
        journal.append(&image(2)).unwrap();
        assert_eq!(journal.latest().unwrap().unwrap().identity.version, 2);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
