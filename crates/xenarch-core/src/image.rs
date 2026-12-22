//! Mind Image v1 (`.mosaic`): identity, compartments of facets, policy, ledger.
//!
//! Binary layout (little endian):
//!
//! ```text
//! magic     8 bytes  b"MOSAIC1\0"
//! version   u32      format version (1)
//! identity  str mind_id, u64 identity_version
//! policy    u32 keep_old_images
//! compart.  u32 count, then per compartment:
//!             str name, u32 facet_count, then per facet:
//!               u64 id, u8 kind, str name, str content, u8 verified
//! ledger    u32 count, then per record:
//!             u64 seq, str op, str detail, u64 prev_hash, u64 hash
//! checksum  u64      FNV-1a over all preceding bytes
//! ```
//!
//! Every length is bounded on read. The image is a model file: it is
//! checksummed, versioned and reloadable.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"MOSAIC1\0";
const FORMAT_VERSION: u32 = 1;
const MAX_STRING: u32 = 64 * 1024 * 1024;
const MAX_ENTRIES: u32 = 1_000_000;

/// FNV-1a 64. shortcut: not cryptographic, upgrade to BLAKE3 when images cross trust boundaries.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Path of the i-th most recent backup image (0 is `.mosaic.old`).
fn backup_path(path: &Path, index: usize) -> std::path::PathBuf {
    if index == 0 {
        path.with_extension("mosaic.old")
    } else {
        path.with_extension(format!("mosaic.old.{index}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacetKind {
    Skill,
    Belief,
    Policy,
    Procedure,
}

impl FacetKind {
    fn tag(self) -> u8 {
        match self {
            FacetKind::Skill => 1,
            FacetKind::Belief => 2,
            FacetKind::Policy => 3,
            FacetKind::Procedure => 4,
        }
    }

    fn from_tag(tag: u8) -> Result<Self, ImageError> {
        match tag {
            1 => Ok(FacetKind::Skill),
            2 => Ok(FacetKind::Belief),
            3 => Ok(FacetKind::Policy),
            4 => Ok(FacetKind::Procedure),
            other => Err(ImageError::BadFacetKind(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facet {
    pub id: u64,
    pub kind: FacetKind,
    pub name: String,
    pub content: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRecord {
    pub seq: u64,
    pub op: String,
    pub detail: String,
    pub prev_hash: u64,
    pub hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub mind_id: String,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub keep_old_images: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { keep_old_images: 1 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MindImage {
    pub identity: Identity,
    pub policy: Policy,
    pub compartments: BTreeMap<String, Vec<Facet>>,
    pub ledger: Vec<LedgerRecord>,
}

#[derive(Debug)]
pub enum ImageError {
    Io(io::Error),
    BadMagic,
    UnsupportedVersion(u32),
    Truncated,
    BadUtf8,
    BadFacetKind(u8),
    BadVerified(u8),
    DuplicateCompartment,
    TooLarge { field: &'static str },
    ChecksumMismatch { expected: u64, actual: u64 },
    LedgerBroken { seq: u64 },
    TrailingBytes,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageError::Io(e) => write!(f, "io: {e}"),
            ImageError::BadMagic => write!(f, "not a .mosaic image (bad magic)"),
            ImageError::UnsupportedVersion(v) => write!(f, "unsupported image version {v}"),
            ImageError::Truncated => write!(f, "image truncated"),
            ImageError::BadUtf8 => write!(f, "invalid utf-8 in image"),
            ImageError::BadFacetKind(t) => write!(f, "unknown facet kind {t}"),
            ImageError::BadVerified(b) => write!(f, "invalid verified byte {b} (expected 0 or 1)"),
            ImageError::DuplicateCompartment => write!(f, "duplicate compartment name"),
            ImageError::TooLarge { field } => write!(f, "{field} exceeds the image format limit"),
            ImageError::ChecksumMismatch { expected, actual } => {
                write!(
                    f,
                    "checksum mismatch: stored {expected:#x}, computed {actual:#x}"
                )
            }
            ImageError::LedgerBroken { seq } => write!(f, "ledger chain broken at seq {seq}"),
            ImageError::TrailingBytes => write!(f, "trailing bytes after image"),
        }
    }
}

impl std::error::Error for ImageError {}

impl From<io::Error> for ImageError {
    fn from(e: io::Error) -> Self {
        ImageError::Io(e)
    }
}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn count(&mut self, n: usize, field: &'static str) -> Result<(), ImageError> {
        if n > MAX_ENTRIES as usize {
            return Err(ImageError::TooLarge { field });
        }
        self.u32(n as u32);
        Ok(())
    }
    fn str(&mut self, s: &str) -> Result<(), ImageError> {
        if s.len() > MAX_STRING as usize {
            return Err(ImageError::TooLarge { field: "string" });
        }
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], ImageError> {
        let end = self.pos.checked_add(n).ok_or(ImageError::Truncated)?;
        if end > self.bytes.len() {
            return Err(ImageError::Truncated);
        }
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, ImageError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, ImageError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, ImageError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn str(&mut self) -> Result<String, ImageError> {
        let len = self.u32()?;
        if len > MAX_STRING {
            return Err(ImageError::Truncated);
        }
        let bytes = self.take(len as usize)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| ImageError::BadUtf8)
    }

    fn count(&mut self) -> Result<u32, ImageError> {
        let n = self.u32()?;
        if n > MAX_ENTRIES {
            return Err(ImageError::Truncated);
        }
        Ok(n)
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }
}

impl MindImage {
    pub fn new(mind_id: impl Into<String>, version: u64) -> Self {
        MindImage {
            identity: Identity {
                mind_id: mind_id.into(),
                version,
            },
            policy: Policy::default(),
            compartments: BTreeMap::new(),
            ledger: Vec::new(),
        }
    }

    /// Add a facet under a compartment path such as `skills/math`.
    pub fn add_facet(&mut self, compartment: impl Into<String>, facet: Facet) {
        self.compartments
            .entry(compartment.into())
            .or_default()
            .push(facet);
    }

    /// Append a ledger record chained to the previous one.
    pub fn append_ledger(&mut self, op: impl Into<String>, detail: impl Into<String>) {
        let seq = self.ledger.len() as u64;
        let prev_hash = self.ledger.last().map(|r| r.hash).unwrap_or(0);
        let op = op.into();
        let detail = detail.into();
        let mut w = Writer(Vec::new());
        w.u64(prev_hash);
        w.u64(seq);
        w.str(&op).expect("ledger op fits the image format");
        w.str(&detail).expect("ledger detail fits the image format");
        let hash = fnv1a(&w.0);
        self.ledger.push(LedgerRecord {
            seq,
            op,
            detail,
            prev_hash,
            hash,
        });
    }

    /// Verify the ledger chain. Returns the first broken sequence number.
    pub fn verify_ledger(&self) -> Result<(), u64> {
        let mut prev = 0u64;
        for (i, rec) in self.ledger.iter().enumerate() {
            if rec.seq != i as u64 || rec.prev_hash != prev {
                return Err(rec.seq);
            }
            let mut w = Writer(Vec::new());
            w.u64(rec.prev_hash);
            w.u64(rec.seq);
            w.str(&rec.op).map_err(|_| rec.seq)?;
            w.str(&rec.detail).map_err(|_| rec.seq)?;
            if fnv1a(&w.0) != rec.hash {
                return Err(rec.seq);
            }
            prev = rec.hash;
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, ImageError> {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        w.u32(FORMAT_VERSION);
        w.str(&self.identity.mind_id)?;
        w.u64(self.identity.version);
        w.u32(self.policy.keep_old_images);
        w.count(self.compartments.len(), "compartments")?;
        for (name, facets) in &self.compartments {
            w.str(name)?;
            w.count(facets.len(), "facets")?;
            for f in facets {
                w.u64(f.id);
                w.u8(f.kind.tag());
                w.str(&f.name)?;
                w.str(&f.content)?;
                w.u8(f.verified as u8);
            }
        }
        w.count(self.ledger.len(), "ledger")?;
        for rec in &self.ledger {
            w.u64(rec.seq);
            w.str(&rec.op)?;
            w.str(&rec.detail)?;
            w.u64(rec.prev_hash);
            w.u64(rec.hash);
        }
        let checksum = fnv1a(&w.0);
        w.u64(checksum);
        Ok(w.0)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ImageError> {
        if bytes.len() < MAGIC.len() + 4 + 8 {
            return Err(ImageError::Truncated);
        }
        let (body, sum) = bytes.split_at(bytes.len() - 8);
        let stored = u64::from_le_bytes(sum.try_into().unwrap());
        let actual = fnv1a(body);
        if stored != actual {
            return Err(ImageError::ChecksumMismatch {
                expected: stored,
                actual,
            });
        }
        let mut r = Reader::new(body);
        if r.take(MAGIC.len())? != MAGIC {
            return Err(ImageError::BadMagic);
        }
        let version = r.u32()?;
        if version != FORMAT_VERSION {
            return Err(ImageError::UnsupportedVersion(version));
        }
        let mind_id = r.str()?;
        let identity_version = r.u64()?;
        let keep_old_images = r.u32()?;
        let mut compartments = BTreeMap::new();
        for _ in 0..r.count()? {
            let name = r.str()?;
            let mut facets = Vec::new();
            for _ in 0..r.count()? {
                let id = r.u64()?;
                let kind = FacetKind::from_tag(r.u8()?)?;
                let fname = r.str()?;
                let content = r.str()?;
                let verified = match r.u8()? {
                    0 => false,
                    1 => true,
                    other => return Err(ImageError::BadVerified(other)),
                };
                facets.push(Facet {
                    id,
                    kind,
                    name: fname,
                    content,
                    verified,
                });
            }
            if compartments.insert(name, facets).is_some() {
                return Err(ImageError::DuplicateCompartment);
            }
        }
        let mut ledger = Vec::new();
        for _ in 0..r.count()? {
            let seq = r.u64()?;
            let op = r.str()?;
            let detail = r.str()?;
            let prev_hash = r.u64()?;
            let hash = r.u64()?;
            ledger.push(LedgerRecord {
                seq,
                op,
                detail,
                prev_hash,
                hash,
            });
        }
        if r.remaining() != 0 {
            return Err(ImageError::TrailingBytes);
        }
        let image = MindImage {
            identity: Identity {
                mind_id,
                version: identity_version,
            },
            policy: Policy { keep_old_images },
            compartments,
            ledger,
        };
        image
            .verify_ledger()
            .map_err(|seq| ImageError::LedgerBroken { seq })?;
        Ok(image)
    }

    /// Write atomically and durably: temp file, fsync, rotate the old image by
    /// policy, then one rename over the path. The path always names a complete
    /// image: a crash leaves either the old or the new version there.
    pub fn save_atomic(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension(format!("mosaic.tmp.{}", std::process::id()));
        let bytes = self.encode().map_err(io::Error::other)?;
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        let sealed = if path.exists() {
            self.rotate_old(path)?;
            (self.policy.keep_old_images > 0).then(|| backup_path(path, 0))
        } else {
            None
        };
        std::fs::rename(&tmp, path)?;
        if let Some(old) = sealed {
            // Seal the backup only: the live path now points at the new file.
            if let Ok(meta) = std::fs::metadata(&old) {
                let mut perms = meta.permissions();
                perms.set_readonly(true);
                let _ = std::fs::set_permissions(&old, perms);
            }
        }
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    }

    /// Keep at most `policy.keep_old_images` previous images, newest at `.old`.
    /// Work is bounded by the backups that exist on disk.
    fn rotate_old(&self, path: &Path) -> io::Result<()> {
        let keep = self.policy.keep_old_images as usize;
        let mut n = 0usize;
        while backup_path(path, n).exists() {
            n += 1;
        }
        for i in (0..n).rev() {
            if i + 1 < keep {
                std::fs::rename(backup_path(path, i), backup_path(path, i + 1))?;
            } else {
                std::fs::remove_file(backup_path(path, i))?;
            }
        }
        if keep == 0 {
            return Ok(());
        }
        // Link, not move: the live path keeps existing until the final rename.
        if std::fs::hard_link(path, backup_path(path, 0)).is_err() {
            std::fs::copy(path, backup_path(path, 0))?;
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, ImageError> {
        Self::decode(&std::fs::read(path)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        img.add_facet(
            "skills/math",
            Facet {
                id: 1,
                kind: FacetKind::Skill,
                name: "add".into(),
                content: "fn add(a,b){a+b}".into(),
                verified: true,
            },
        );
        img.append_ledger("assimilate", "dataset: arithmetic; rows: 12; pass: 1.0");
        img.append_ledger("commit", "facet 1 verified");
        img
    }

    #[test]
    fn roundtrip_preserves_everything() {
        let img = demo();
        let back = MindImage::decode(&img.encode().unwrap()).unwrap();
        assert_eq!(img, back);
    }

    #[test]
    fn reload_gives_identical_identity() {
        let img = demo();
        let back = MindImage::decode(&img.encode().unwrap()).unwrap();
        assert_eq!(img.identity, back.identity);
        assert_eq!(img.compartments, back.compartments);
    }

    #[test]
    fn bad_magic_rejected() {
        let mut bytes = demo().encode().unwrap();
        bytes[0] = b'X';
        // Fix the checksum so magic, not checksum, is the failure.
        let n = bytes.len() - 8;
        let sum = fnv1a(&bytes[..n]);
        bytes[n..].copy_from_slice(&sum.to_le_bytes());
        assert!(matches!(
            MindImage::decode(&bytes),
            Err(ImageError::BadMagic)
        ));
    }

    #[test]
    fn truncated_rejected() {
        let bytes = demo().encode().unwrap();
        assert!(matches!(
            MindImage::decode(&bytes[..bytes.len() / 2]),
            Err(ImageError::ChecksumMismatch { .. }) | Err(ImageError::Truncated)
        ));
        assert!(matches!(
            MindImage::decode(&bytes[..3]),
            Err(ImageError::Truncated)
        ));
    }

    #[test]
    fn corrupted_byte_fails_checksum() {
        let mut bytes = demo().encode().unwrap();
        let i = bytes.len() / 2;
        bytes[i] ^= 0xff;
        assert!(matches!(
            MindImage::decode(&bytes),
            Err(ImageError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn forged_ledger_detected() {
        let mut img = demo();
        img.ledger[0].detail = "forged".into();
        let bytes = img.encode().unwrap();
        assert!(matches!(
            MindImage::decode(&bytes),
            Err(ImageError::LedgerBroken { seq: 0 })
        ));
    }

    #[test]
    fn atomic_save_keeps_old_image_read_only() {
        let dir = std::env::temp_dir().join(format!("mosaic-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".mosaic");
        let first = demo();
        first.save_atomic(&path).unwrap();
        let mut second = first.clone();
        second.identity.version = 2;
        second.append_ledger("resave", "version 2");
        second.save_atomic(&path).unwrap();
        let old = path.with_extension("mosaic.old");
        assert!(old.exists());
        assert!(std::fs::metadata(&old).unwrap().permissions().readonly());
        assert_eq!(MindImage::load(&path).unwrap().identity.version, 2);
        assert_eq!(MindImage::load(&old).unwrap().identity.version, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_image_retention_follows_policy() {
        let dir = std::env::temp_dir().join(format!("mosaic-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("none.mosaic");
        let mut img = demo();
        img.policy.keep_old_images = 0;
        img.save_atomic(&path).unwrap();
        img.identity.version = 2;
        img.append_ledger("resave", "v2");
        img.save_atomic(&path).unwrap();
        assert!(
            !path.with_extension("mosaic.old").exists(),
            "policy 0 must keep no old image"
        );

        let path = dir.join("two.mosaic");
        let mut img = demo();
        img.policy.keep_old_images = 2;
        for v in 1..=3u64 {
            img.identity.version = v;
            img.append_ledger("v", v.to_string());
            img.save_atomic(&path).unwrap();
        }
        assert_eq!(
            MindImage::load(&path.with_extension("mosaic.old"))
                .unwrap()
                .identity
                .version,
            2
        );
        assert_eq!(
            MindImage::load(&path.with_extension("mosaic.old.1"))
                .unwrap()
                .identity
                .version,
            1
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn crafted(body: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        w.u32(FORMAT_VERSION);
        w.str("compact-mosaic").unwrap();
        w.u64(1);
        w.u32(1);
        body(&mut w);
        let sum = fnv1a(&w.0);
        w.u64(sum);
        w.0
    }

    #[test]
    fn duplicate_compartment_is_rejected() {
        let bytes = crafted(|w| {
            w.u32(2);
            for _ in 0..2 {
                w.str("dup").unwrap();
                w.u32(0);
            }
            w.u32(0);
        });
        assert!(matches!(
            MindImage::decode(&bytes),
            Err(ImageError::DuplicateCompartment)
        ));
    }

    #[test]
    fn non_canonical_verified_byte_is_rejected() {
        let bytes = crafted(|w| {
            w.u32(1);
            w.str("c").unwrap();
            w.u32(1);
            w.u64(1);
            w.u8(1);
            w.str("n").unwrap();
            w.str("x").unwrap();
            w.u8(2);
            w.u32(0);
        });
        assert!(matches!(
            MindImage::decode(&bytes),
            Err(ImageError::BadVerified(2))
        ));
    }

    #[test]
    fn oversized_string_cannot_be_encoded() {
        let mut img = demo();
        img.compartments.get_mut("skills/math").unwrap()[0].content =
            "a".repeat(MAX_STRING as usize + 1);
        assert!(matches!(
            img.encode(),
            Err(ImageError::TooLarge { field: "string" })
        ));
    }

    #[test]
    fn oversized_count_cannot_be_encoded() {
        let mut w = Writer(Vec::new());
        assert!(matches!(
            w.count(MAX_ENTRIES as usize + 1, "facets"),
            Err(ImageError::TooLarge { field: "facets" })
        ));
    }
}

#[cfg(test)]
mod fuzz_lite {
    use super::*;

    fn lcg() -> impl FnMut() -> u64 {
        let mut seed = 0x2545F4914F6CDD1Du64;
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }
    }

    #[test]
    fn random_and_mutated_bytes_never_panic() {
        let mut next = lcg();
        for len in 0..400 {
            let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            let _ = MindImage::decode(&bytes);
        }
        let mut image = MindImage::new("compact-mosaic", 1);
        image.add_facet(
            "skills/x",
            Facet {
                id: 1,
                kind: FacetKind::Skill,
                name: "n".into(),
                content: "c".into(),
                verified: true,
            },
        );
        image.append_ledger("op", "detail");
        let valid = image.encode().unwrap();
        for _ in 0..2000 {
            let mut bytes = valid.clone();
            let i = (next() as usize) % bytes.len();
            bytes[i] ^= (next() as u8) | 1;
            let _ = MindImage::decode(&bytes);
        }
    }
}
