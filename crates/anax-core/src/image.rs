//! Mind Image (`.mosaic`): identity, compartments of facets, policy, ledger.
//!
//! Binary layout, format 3 (little endian):
//!
//! ```text
//! magic     8 bytes  b"MOSAIC1\0"
//! version   u32      format version (3)
//! identity  str mind_id, u64 identity_version
//! policy    u32 keep_previous_images
//! compart.  u32 count, then per compartment:
//!             str name, u32 facet_count, then per facet:
//!               u64 id, u8 kind, str name, str content, u8 verified
//! ledger    u32 count, then per record:
//!             u64 seq, str op, str detail, 32-byte prev_hash, 32-byte hash
//! signed    u8 present; if 1: 32-byte Ed25519 public key, 64-byte signature
//! checksum  32 bytes BLAKE3 over all preceding bytes
//! ```
//!
//! The signature covers a domain-separated message: the BLAKE3 digest of the
//! content before the signature field, plus the ledger head hash. Formats 1
//! and 2 are still read (unsigned); format 1 is verified with its original
//! FNV chain and upgraded in memory. The `.mosaic` name and `MOSAIC1` magic
//! stay for compatibility.
//!
//! Every length is bounded on read. The image is a model file: it is
//! checksummed, versioned, signed when configured, and reloadable.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"MOSAIC1\0";
/// Default extension of a Mind Image. The `.mosaic` name from earlier
/// releases is still read: the extension is not part of the format.
pub const IMAGE_EXTENSION: &str = "anax";
const FORMAT_VERSION: u32 = 3;
const UNSIGNED_FORMAT_VERSION: u32 = 2;
const LEGACY_FORMAT_VERSION: u32 = 1;
const HASH_BYTES: usize = 32;
const LEGACY_CHECKSUM_BYTES: usize = 8;
const MAX_STRING: u32 = 64 * 1024 * 1024;
const MAX_ENTRIES: u32 = 1_000_000;
/// Ed25519 public key and signature lengths.
pub const PUBLIC_KEY_BYTES: usize = 32;
pub const SIGNATURE_BYTES: usize = 64;
// Protocol constant, part of the signed message: it keeps its historical
// literal so signatures made before the Anax rename still verify.
const SIGN_DOMAIN: &[u8] = b"XENARCHY-IMAGE-SIGNATURE-v1";

/// FNV-1a 64. Kept for the journal and KV spill's torn-write detection, which
/// are transient layers. The Mind Image itself uses BLAKE3. Not cryptographic.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// A BLAKE3 hash: of one ledger record, or of a whole image.
pub type Hash = [u8; HASH_BYTES];

/// Lowercase hex, for JSON output and error messages.
pub fn hex(hash: &Hash) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Parse a 32-byte hash or public key from hex (either case).
pub fn hash_from_hex(text: &str) -> Option<Hash> {
    let text = text.trim();
    if text.len() != HASH_BYTES * 2 {
        return None;
    }
    let mut out = [0u8; HASH_BYTES];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// One link of the ledger chain.
fn hash_ledger(prev: &Hash, seq: u64, op: &str, detail: &str) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(prev);
    h.update(&seq.to_le_bytes());
    h.update(&(op.len() as u32).to_le_bytes());
    h.update(op.as_bytes());
    h.update(&(detail.len() as u32).to_le_bytes());
    h.update(detail.as_bytes());
    *h.finalize().as_bytes()
}

/// An Ed25519 signature over the image content and its ledger head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSignature {
    pub public_key: [u8; PUBLIC_KEY_BYTES],
    pub signature: [u8; SIGNATURE_BYTES],
}

/// What a signature check established.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureStatus {
    /// No signature is stored.
    Unsigned,
    /// Signed, and no trusted key was supplied.
    Signed { public_key: [u8; 32] },
    /// Signed by the trusted key, with a valid signature.
    Trusted { public_key: [u8; 32] },
    /// Validly signed, but by a different key than the trusted one.
    Untrusted {
        public_key: [u8; 32],
        trusted: [u8; 32],
    },
    /// The signature does not match the content or the embedded key.
    Invalid { public_key: [u8; 32] },
}

/// The image's own extension, used for its temporary and backup names. A
/// `mind.mosaic` keeps `.mosaic.old` backups; a `mind.anax` gets `.anax.old`.
fn image_extension(path: &Path) -> &str {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        return ext;
    }
    // A dotfile such as `.anax` or the legacy `.mosaic` has no extension;
    // its label is the name without the leading dot.
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix('.'))
        .filter(|n| !n.is_empty())
        .unwrap_or(IMAGE_EXTENSION)
}

/// Rename over the destination. `std::fs::rename` cannot replace an existing
/// file on Windows, so there it clears the read-only bit and removes first:
/// a small non-atomic window, documented rather than hidden. On Unix the
/// rename is atomic.
pub fn replace_file(tmp: &Path, path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        if path.exists() {
            remove_file_even_readonly(path)?;
        }
    }
    std::fs::rename(tmp, path)
}

/// Remove a file even when a previous save sealed it read-only (Windows
/// refuses to delete read-only files; Unix does not care).
pub fn remove_file_even_readonly(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(path, perms);
            }
        }
    }
    std::fs::remove_file(path)
}

/// Path of the i-th most recent backup image (0 is the read-only `.old` one).
fn backup_path(path: &Path, index: usize) -> std::path::PathBuf {
    let ext = image_extension(path);
    if index == 0 {
        path.with_extension(format!("{ext}.old"))
    } else {
        path.with_extension(format!("{ext}.old.{index}"))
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
    pub prev_hash: Hash,
    pub hash: Hash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub mind_id: String,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub keep_previous_images: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            keep_previous_images: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MindImage {
    pub identity: Identity,
    pub policy: Policy,
    pub compartments: BTreeMap<String, Vec<Facet>>,
    pub ledger: Vec<LedgerRecord>,
    /// Present when the image was signed; any mutation drops it.
    pub signature: Option<ImageSignature>,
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
    TooLarge {
        field: &'static str,
    },
    ChecksumMismatch {
        expected: String,
        actual: String,
    },
    LedgerBroken {
        seq: u64,
    },
    TrailingBytes,
    /// The stored signature does not match the content.
    BadSignature,
    /// A trusted key is configured and the image is not validly signed by it.
    UntrustedSignature {
        public_key: [u8; 32],
    },
    /// A trusted key is configured and the image is unsigned.
    UnsignedImage,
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
                write!(f, "checksum mismatch: stored {expected}, computed {actual}")
            }
            ImageError::LedgerBroken { seq } => write!(f, "ledger chain broken at seq {seq}"),
            ImageError::TrailingBytes => write!(f, "trailing bytes after image"),
            ImageError::BadSignature => write!(f, "image signature does not match its content"),
            ImageError::UntrustedSignature { public_key } => write!(
                f,
                "image is signed by {}, not by the trusted key",
                hex(public_key)
            ),
            ImageError::UnsignedImage => {
                write!(f, "image is unsigned but a trusted key is configured")
            }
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
    fn hash(&mut self, h: &Hash) {
        self.0.extend_from_slice(h);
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

    fn hash(&mut self) -> Result<Hash, ImageError> {
        Ok(self.take(HASH_BYTES)?.try_into().unwrap())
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
            signature: None,
        }
    }

    /// Add a facet under a compartment path such as `skills/math`.
    pub fn add_facet(&mut self, compartment: impl Into<String>, facet: Facet) {
        // A signature covers an exact state; any mutation drops it.
        self.signature = None;
        self.compartments
            .entry(compartment.into())
            .or_default()
            .push(facet);
    }

    /// Append a ledger record chained to the previous one.
    pub fn append_ledger(&mut self, op: impl Into<String>, detail: impl Into<String>) {
        // A signature covers an exact state; any mutation drops it.
        self.signature = None;
        let seq = self.ledger.len() as u64;
        let prev_hash = self
            .ledger
            .last()
            .map(|r| r.hash)
            .unwrap_or([0u8; HASH_BYTES]);
        let op = op.into();
        let detail = detail.into();
        let hash = hash_ledger(&prev_hash, seq, &op, &detail);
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
        let mut prev = [0u8; HASH_BYTES];
        for (i, rec) in self.ledger.iter().enumerate() {
            if rec.seq != i as u64 || rec.prev_hash != prev {
                return Err(rec.seq);
            }
            if hash_ledger(&prev, rec.seq, &rec.op, &rec.detail) != rec.hash {
                return Err(rec.seq);
            }
            prev = rec.hash;
        }
        Ok(())
    }

    /// Ledger sync precondition (idea #20, distributed Mind Image): true
    /// when both images share a mind identity and the shorter ledger is an
    /// exact prefix (seq, op, detail, hashes) of the longer — the
    /// fast-forward condition for syncing two images. Divergent histories
    /// (same seq, different record) are incompatible.
    pub fn ledger_prefix_compatible(&self, other: &MindImage) -> bool {
        if self.identity.mind_id != other.identity.mind_id {
            return false;
        }
        let (short, long) = if self.ledger.len() <= other.ledger.len() {
            (&self.ledger, &other.ledger)
        } else {
            (&other.ledger, &self.ledger)
        };
        short.iter().zip(long.iter()).all(|(x, y)| {
            x.seq == y.seq
                && x.op == y.op
                && x.detail == y.detail
                && x.prev_hash == y.prev_hash
                && x.hash == y.hash
        })
    }

    /// The last ledger hash, or zero for an empty ledger: the head a
    /// signature binds.
    pub fn ledger_head(&self) -> Hash {
        self.ledger
            .last()
            .map(|r| r.hash)
            .unwrap_or([0u8; HASH_BYTES])
    }

    /// The bytes a signature covers: everything before the signature field.
    fn write_content(&self, w: &mut Writer) -> Result<(), ImageError> {
        w.0.extend_from_slice(MAGIC);
        w.u32(FORMAT_VERSION);
        w.str(&self.identity.mind_id)?;
        w.u64(self.identity.version);
        w.u32(self.policy.keep_previous_images);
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
            w.hash(&rec.prev_hash);
            w.hash(&rec.hash);
        }
        Ok(())
    }

    fn signature_message(content_digest: &Hash, ledger_head: &Hash) -> Vec<u8> {
        let mut message = SIGN_DOMAIN.to_vec();
        message.extend_from_slice(content_digest);
        message.extend_from_slice(ledger_head);
        message
    }

    /// Sign the current content with a 32-byte Ed25519 seed. The public key is
    /// stored beside the signature.
    pub fn sign(&mut self, secret: &[u8; 32]) -> Result<(), ImageError> {
        use ed25519_dalek::Signer;
        let signing = ed25519_dalek::SigningKey::from_bytes(secret);
        let mut w = Writer(Vec::new());
        self.write_content(&mut w)?;
        let digest = *blake3::hash(&w.0).as_bytes();
        let message = Self::signature_message(&digest, &self.ledger_head());
        let signature = signing.sign(&message);
        self.signature = Some(ImageSignature {
            public_key: signing.verifying_key().to_bytes(),
            signature: signature.to_bytes(),
        });
        Ok(())
    }

    /// The public key for a 32-byte secret seed.
    pub fn verifying_key(secret: &[u8; 32]) -> [u8; PUBLIC_KEY_BYTES] {
        ed25519_dalek::SigningKey::from_bytes(secret)
            .verifying_key()
            .to_bytes()
    }

    /// Check the stored signature against its own key, and against a trusted
    /// key when one is supplied.
    pub fn verify_signature(&self, trusted: Option<&[u8; PUBLIC_KEY_BYTES]>) -> SignatureStatus {
        let Some(sig) = &self.signature else {
            return SignatureStatus::Unsigned;
        };
        let mut w = Writer(Vec::new());
        if self.write_content(&mut w).is_err() {
            return SignatureStatus::Invalid {
                public_key: sig.public_key,
            };
        }
        let digest = *blake3::hash(&w.0).as_bytes();
        let message = Self::signature_message(&digest, &self.ledger_head());
        let Ok(key) = ed25519_dalek::VerifyingKey::from_bytes(&sig.public_key) else {
            return SignatureStatus::Invalid {
                public_key: sig.public_key,
            };
        };
        let signature = ed25519_dalek::Signature::from_bytes(&sig.signature);
        if key.verify_strict(&message, &signature).is_err() {
            return SignatureStatus::Invalid {
                public_key: sig.public_key,
            };
        }
        match trusted {
            Some(t) if *t == sig.public_key => SignatureStatus::Trusted {
                public_key: sig.public_key,
            },
            Some(t) => SignatureStatus::Untrusted {
                public_key: sig.public_key,
                trusted: *t,
            },
            None => SignatureStatus::Signed {
                public_key: sig.public_key,
            },
        }
    }

    /// Load-time policy: a configured trusted key requires a valid signature
    /// from that key. Unsigned or differently signed images are refused.
    pub fn require_trusted(&self, trusted: &[u8; PUBLIC_KEY_BYTES]) -> Result<(), ImageError> {
        match self.verify_signature(Some(trusted)) {
            SignatureStatus::Trusted { .. } => Ok(()),
            SignatureStatus::Untrusted { public_key, .. }
            | SignatureStatus::Invalid { public_key } => {
                Err(ImageError::UntrustedSignature { public_key })
            }
            SignatureStatus::Unsigned | SignatureStatus::Signed { .. } => {
                Err(ImageError::UnsignedImage)
            }
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ImageError> {
        let mut w = Writer(Vec::new());
        self.write_content(&mut w)?;
        match &self.signature {
            Some(sig) => {
                w.u8(1);
                w.0.extend_from_slice(&sig.public_key);
                w.0.extend_from_slice(&sig.signature);
            }
            None => w.u8(0),
        }
        let checksum = blake3::hash(&w.0);
        w.0.extend_from_slice(checksum.as_bytes());
        Ok(w.0)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ImageError> {
        if bytes.len() < MAGIC.len() + 4 + LEGACY_CHECKSUM_BYTES {
            return Err(ImageError::Truncated);
        }
        if &bytes[..MAGIC.len()] != MAGIC {
            return Err(ImageError::BadMagic);
        }
        let version = u32::from_le_bytes(bytes[MAGIC.len()..MAGIC.len() + 4].try_into().unwrap());
        match version {
            LEGACY_FORMAT_VERSION => Self::decode_legacy(bytes),
            UNSIGNED_FORMAT_VERSION | FORMAT_VERSION => Self::decode_current(bytes, version),
            other => Err(ImageError::UnsupportedVersion(other)),
        }
    }

    /// Formats 2 (unsigned) and 3 (signed): BLAKE3 checksum and ledger chain.
    fn decode_current(bytes: &[u8], version: u32) -> Result<Self, ImageError> {
        if bytes.len() < MAGIC.len() + 4 + HASH_BYTES {
            return Err(ImageError::Truncated);
        }
        let (body, sum) = bytes.split_at(bytes.len() - HASH_BYTES);
        let stored: Hash = sum.try_into().unwrap();
        let actual = *blake3::hash(body).as_bytes();
        if stored != actual {
            return Err(ImageError::ChecksumMismatch {
                expected: hex(&stored),
                actual: hex(&actual),
            });
        }
        let mut r = Reader::new(body);
        if r.take(MAGIC.len())? != MAGIC {
            return Err(ImageError::BadMagic);
        }
        let version_read = r.u32()?;
        if version_read != version {
            return Err(ImageError::UnsupportedVersion(version_read));
        }
        let mind_id = r.str()?;
        let identity_version = r.u64()?;
        let keep_previous_images = r.u32()?;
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
            let prev_hash = r.hash()?;
            let hash = r.hash()?;
            ledger.push(LedgerRecord {
                seq,
                op,
                detail,
                prev_hash,
                hash,
            });
        }
        let signature = if version >= FORMAT_VERSION {
            match r.u8()? {
                0 => None,
                1 => {
                    let public_key = r.hash()?;
                    let signature: [u8; SIGNATURE_BYTES] =
                        r.take(SIGNATURE_BYTES)?.try_into().unwrap();
                    Some(ImageSignature {
                        public_key,
                        signature,
                    })
                }
                _ => return Err(ImageError::BadSignature),
            }
        } else {
            None
        };
        if r.remaining() != 0 {
            return Err(ImageError::TrailingBytes);
        }
        let image = MindImage {
            identity: Identity {
                mind_id,
                version: identity_version,
            },
            policy: Policy {
                keep_previous_images,
            },
            compartments,
            ledger,
            signature,
        };
        image
            .verify_ledger()
            .map_err(|seq| ImageError::LedgerBroken { seq })?;
        // A stored signature must at least match its own key and content.
        if image.signature.is_some()
            && matches!(
                image.verify_signature(None),
                SignatureStatus::Invalid { .. }
            )
        {
            return Err(ImageError::BadSignature);
        }
        Ok(image)
    }

    /// Format 1: FNV-1a checksum, u64 ledger hashes. Verified with the
    /// original algorithm, then upgraded in memory to a BLAKE3 chain.
    fn decode_legacy(bytes: &[u8]) -> Result<Self, ImageError> {
        let (body, sum) = bytes.split_at(bytes.len() - LEGACY_CHECKSUM_BYTES);
        let stored = u64::from_le_bytes(sum.try_into().unwrap());
        let actual = fnv1a(body);
        if stored != actual {
            return Err(ImageError::ChecksumMismatch {
                expected: format!("{stored:#x}"),
                actual: format!("{actual:#x}"),
            });
        }
        let mut r = Reader::new(body);
        if r.take(MAGIC.len())? != MAGIC {
            return Err(ImageError::BadMagic);
        }
        let version = r.u32()?;
        if version != LEGACY_FORMAT_VERSION {
            return Err(ImageError::UnsupportedVersion(version));
        }
        let mind_id = r.str()?;
        let identity_version = r.u64()?;
        let keep_previous_images = r.u32()?;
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
        let mut legacy = Vec::new();
        for _ in 0..r.count()? {
            let seq = r.u64()?;
            let op = r.str()?;
            let detail = r.str()?;
            let prev_hash = r.u64()?;
            let hash = r.u64()?;
            legacy.push((seq, op, detail, prev_hash, hash));
        }
        if r.remaining() != 0 {
            return Err(ImageError::TrailingBytes);
        }
        // The legacy chain was written with FNV-1a over u64 hashes.
        let mut prev = 0u64;
        for (i, (seq, op, detail, prev_hash, hash)) in legacy.iter().enumerate() {
            if *seq != i as u64 || *prev_hash != prev {
                return Err(ImageError::LedgerBroken { seq: *seq });
            }
            let mut w = Writer(Vec::new());
            w.u64(*prev_hash);
            w.u64(*seq);
            w.str(op)
                .map_err(|_| ImageError::LedgerBroken { seq: *seq })?;
            w.str(detail)
                .map_err(|_| ImageError::LedgerBroken { seq: *seq })?;
            if fnv1a(&w.0) != *hash {
                return Err(ImageError::LedgerBroken { seq: *seq });
            }
            prev = *hash;
        }
        // Upgrade: same records, BLAKE3 chain. The next save is format 2.
        let mut ledger = Vec::with_capacity(legacy.len());
        let mut prev = [0u8; HASH_BYTES];
        for (seq, op, detail, _, _) in legacy {
            let hash = hash_ledger(&prev, seq, &op, &detail);
            ledger.push(LedgerRecord {
                seq,
                op,
                detail,
                prev_hash: prev,
                hash,
            });
            prev = hash;
        }
        Ok(MindImage {
            identity: Identity {
                mind_id,
                version: identity_version,
            },
            policy: Policy {
                keep_previous_images,
            },
            compartments,
            ledger,
            signature: None,
        })
    }

    /// Write atomically and durably: temp file, fsync, rotate the old image by
    /// policy, then one rename over the path. The path always names a complete
    /// image: a crash leaves either the old or the new version there.
    pub fn save_atomic(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension(format!(
            "{}.tmp.{}",
            image_extension(path),
            std::process::id()
        ));
        let bytes = self.encode().map_err(io::Error::other)?;
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        let sealed = if path.exists() {
            self.rotate_old(path)?;
            (self.policy.keep_previous_images > 0).then(|| backup_path(path, 0))
        } else {
            None
        };
        replace_file(&tmp, path)?;
        // Seal the backup only: the live path now points at the new file.
        // This is a Unix policy: on Windows the read-only attribute blocks
        // deletion of the file (including routine temp cleanup), and any
        // writer can clear it anyway.
        #[cfg(unix)]
        if let Some(old) = sealed
            && let Ok(meta) = std::fs::metadata(&old)
        {
            let mut perms = meta.permissions();
            perms.set_readonly(true);
            let _ = std::fs::set_permissions(&old, perms);
        }
        #[cfg(not(unix))]
        let _ = sealed;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    }

    /// Keep at most `policy.keep_previous_images` previous images, newest at `.old`.
    /// Work is bounded by the backups that exist on disk.
    fn rotate_old(&self, path: &Path) -> io::Result<()> {
        let keep = self.policy.keep_previous_images as usize;
        let mut n = 0usize;
        while backup_path(path, n).exists() {
            n += 1;
        }
        for i in (0..n).rev() {
            if i + 1 < keep {
                replace_file(&backup_path(path, i), &backup_path(path, i + 1))?;
            } else {
                remove_file_even_readonly(&backup_path(path, i))?;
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
        // Sealed read-only on Unix only: the Windows attribute blocks deletion.
        #[cfg(unix)]
        assert!(std::fs::metadata(&old).unwrap().permissions().readonly());
        assert_eq!(MindImage::load(&path).unwrap().identity.version, 2);
        assert_eq!(MindImage::load(&old).unwrap().identity.version, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn backups_follow_the_images_own_extension() {
        let dir = std::env::temp_dir().join(format!("anax-ext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mind.anax");
        let first = demo();
        first.save_atomic(&path).unwrap();
        let mut second = first.clone();
        second.identity.version = 2;
        second.append_ledger("resave", "version 2");
        second.save_atomic(&path).unwrap();
        let old = path.with_extension("anax.old");
        assert!(old.exists(), "the backup uses the image's own extension");
        assert_eq!(MindImage::load(&old).unwrap().identity.version, 1);
        assert_eq!(MindImage::load(&path).unwrap().identity.version, 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_image_retention_follows_policy() {
        let dir = std::env::temp_dir().join(format!("mosaic-policy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("none.mosaic");
        let mut img = demo();
        img.policy.keep_previous_images = 0;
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
        img.policy.keep_previous_images = 2;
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
        w.u8(0); // unsigned
        let sum = blake3::hash(&w.0);
        w.0.extend_from_slice(sum.as_bytes());
        w.0
    }

    /// Bytes exactly as format 1 wrote them: FNV checksum, u64 ledger hash.
    fn legacy_image() -> Vec<u8> {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        w.u32(LEGACY_FORMAT_VERSION);
        w.str("compact-mosaic").unwrap();
        w.u64(7);
        w.u32(1);
        w.u32(1);
        w.str("skills/legacy").unwrap();
        w.u32(1);
        w.u64(1);
        w.u8(FacetKind::Skill.tag());
        w.str("m").unwrap();
        w.str("fn").unwrap();
        w.u8(1);
        let mut lw = Writer(Vec::new());
        lw.u64(0);
        lw.u64(0);
        lw.str("init").unwrap();
        lw.str("legacy").unwrap();
        let hash = fnv1a(&lw.0);
        w.u32(1);
        w.u64(0);
        w.str("init").unwrap();
        w.str("legacy").unwrap();
        w.u64(0);
        w.u64(hash);
        let sum = fnv1a(&w.0);
        w.u64(sum);
        w.0
    }

    #[test]
    fn format_1_images_still_load_and_upgrade_to_blake3() {
        let img = MindImage::decode(&legacy_image()).unwrap();
        assert_eq!(img.identity.mind_id, "compact-mosaic");
        assert_eq!(img.identity.version, 7);
        assert_eq!(img.compartments["skills/legacy"].len(), 1);
        assert_eq!(img.ledger.len(), 1);
        assert_eq!(img.verify_ledger(), Ok(()));
        // Saving writes format 2 with a BLAKE3 chain.
        let encoded = img.encode().unwrap();
        assert_eq!(
            u32::from_le_bytes(encoded[8..12].try_into().unwrap()),
            FORMAT_VERSION
        );
        assert_eq!(MindImage::decode(&encoded).unwrap(), img);
    }

    #[test]
    fn format_1_checksum_is_still_enforced() {
        let mut bytes = legacy_image();
        let i = bytes.len() / 2;
        bytes[i] ^= 0xff;
        assert!(matches!(
            MindImage::decode(&bytes),
            Err(ImageError::ChecksumMismatch { .. })
        ));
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

#[cfg(test)]
mod signature_tests {
    use super::*;

    fn signed() -> (MindImage, [u8; 32]) {
        let seed = [7u8; 32];
        let public = MindImage::verifying_key(&seed);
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
        image.append_ledger("init", "signed");
        image.sign(&seed).unwrap();
        (image, public)
    }

    #[test]
    fn signed_image_roundtrips_and_checks_trust() {
        let (image, public) = signed();
        assert!(matches!(
            image.verify_signature(None),
            SignatureStatus::Signed { .. }
        ));
        assert!(matches!(
            image.verify_signature(Some(&public)),
            SignatureStatus::Trusted { .. }
        ));
        let other = MindImage::verifying_key(&[9u8; 32]);
        assert!(matches!(
            image.verify_signature(Some(&other)),
            SignatureStatus::Untrusted { .. }
        ));
        assert!(image.require_trusted(&public).is_ok());
        assert!(image.require_trusted(&other).is_err());
        let reloaded = MindImage::decode(&image.encode().unwrap()).unwrap();
        assert_eq!(reloaded, image);
        assert!(matches!(
            reloaded.verify_signature(Some(&public)),
            SignatureStatus::Trusted { .. }
        ));
        // The signature binds the ledger head as well as the content.
        assert_eq!(reloaded.ledger_head(), image.ledger_head());
    }

    #[test]
    fn unsigned_image_is_refused_under_a_trusted_key() {
        let image = MindImage::new("compact-mosaic", 1);
        let key = MindImage::verifying_key(&[1u8; 32]);
        assert_eq!(
            image.verify_signature(Some(&key)),
            SignatureStatus::Unsigned
        );
        assert!(matches!(
            image.require_trusted(&key),
            Err(ImageError::UnsignedImage)
        ));
    }

    #[test]
    fn mutation_drops_the_signature() {
        let (mut image, _) = signed();
        image.add_facet(
            "skills/y",
            Facet {
                id: 2,
                kind: FacetKind::Skill,
                name: "m".into(),
                content: "d".into(),
                verified: false,
            },
        );
        assert_eq!(image.signature, None);
        let (mut image, _) = signed();
        image.append_ledger("more", "detail");
        assert_eq!(image.signature, None);
    }

    #[test]
    fn tampered_content_fails_the_signature_check() {
        let (image, public) = signed();
        let mut tampered = image.clone();
        tampered.compartments.get_mut("skills/x").unwrap()[0].content = "evil".into();
        assert!(matches!(
            tampered.verify_signature(Some(&public)),
            SignatureStatus::Invalid { .. }
        ));
        // Encoding keeps the stale signature; decoding fails closed.
        assert!(matches!(
            MindImage::decode(&tampered.encode().unwrap()),
            Err(ImageError::BadSignature)
        ));
    }

    #[test]
    fn format_2_images_load_unsigned() {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        w.u32(UNSIGNED_FORMAT_VERSION);
        w.str("compact-mosaic").unwrap();
        w.u64(3);
        w.u32(1);
        w.u32(0);
        let head = hash_ledger(&[0u8; HASH_BYTES], 0, "init", "v2");
        w.u32(1);
        w.u64(0);
        w.str("init").unwrap();
        w.str("v2").unwrap();
        w.hash(&[0u8; HASH_BYTES]);
        w.hash(&head);
        let sum = blake3::hash(&w.0);
        w.0.extend_from_slice(sum.as_bytes());
        let image = MindImage::decode(&w.0).unwrap();
        assert_eq!(image.signature, None);
        assert_eq!(image.verify_ledger(), Ok(()));
        assert_eq!(image.identity.version, 3);
    }

    #[test]
    fn ledger_prefix_compatibility_is_fast_forward() {
        let mut a = MindImage::new("compact-mosaic", 1);
        a.append_ledger("assimilate.commit", "one");
        a.append_ledger("experience.refine", "two");
        let mut b = a.clone();
        b.append_ledger("experience.online", "three");
        assert!(a.ledger_prefix_compatible(&b));
        assert!(b.ledger_prefix_compatible(&a), "symmetric");
        // Divergent history: same length, different second record.
        let mut c = MindImage::new("compact-mosaic", 1);
        c.append_ledger("assimilate.commit", "one");
        c.append_ledger("experience.refine", "DIFFERENT");
        assert!(!a.ledger_prefix_compatible(&c));
        // Different identity never syncs.
        let other = MindImage::new("someone-else", 1);
        assert!(!a.ledger_prefix_compatible(&other));
        // Empty ledger is a prefix of everything with the same identity.
        let empty = MindImage::new("compact-mosaic", 1);
        assert!(empty.ledger_prefix_compatible(&a));
    }
}
