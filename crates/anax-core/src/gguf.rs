//! Minimal GGUF v3 reader for the Rust JEPA encoder (D10).
//!
//! Parses the header, metadata key/values, tensor table and tensor data with
//! bounds checks on every read. Supports F32 and F16 tensors, which is what the
//! sense organs use. No external dependency.
//!
//! Format reference: ggml docs (gguf.md). All integers little-endian.

use std::collections::BTreeMap;

const MAGIC: &[u8; 4] = b"GGUF";

#[derive(Debug, Clone, PartialEq)]
pub enum MetaValue {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    Str(String),
    Array(Vec<MetaValue>),
    U64(u64),
    I64(i64),
    F64(f64),
}

impl MetaValue {
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            MetaValue::U32(v) => Some(*v),
            MetaValue::U64(v) => u32::try_from(*v).ok(),
            MetaValue::I32(v) => u32::try_from(*v).ok(),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            MetaValue::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            MetaValue::F32(v) => Some(*v),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorDescriptor {
    pub name: String,
    pub dims: Vec<u64>,
    pub ty: u32,
    pub offset: u64,
}

impl TensorDescriptor {
    /// Element count, or none when the dimensions overflow.
    pub fn elements(&self) -> Option<u64> {
        self.dims
            .iter()
            .try_fold(1u64, |acc, d| acc.checked_mul(*d))
    }
    pub fn type_name(&self) -> &'static str {
        match self.ty {
            0 => "F32",
            1 => "F16",
            2 => "Q4_0",
            8 => "Q8_0",
            12 => "Q4_K",
            _ => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GgufError {
    BadMagic,
    UnsupportedVersion(u32),
    Truncated,
    BadUtf8,
    BadValueType(u32),
    BadTensorType(u32),
    TooManyEntries(u64),
    ArrayTooDeep,
    UnknownTensor(String),
}

/// A parsed GGUF file.
#[derive(Debug, Clone)]
pub struct Gguf {
    pub version: u32,
    pub metadata: BTreeMap<String, MetaValue>,
    pub tensors: Vec<TensorDescriptor>,
    data: Vec<u8>,
    data_start: usize,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Cursor { bytes, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], GgufError> {
        let end = self.pos.checked_add(n).ok_or(GgufError::Truncated)?;
        if end > self.bytes.len() {
            return Err(GgufError::Truncated);
        }
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }
    fn u8(&mut self) -> Result<u8, GgufError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, GgufError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, GgufError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, GgufError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, GgufError> {
        let len = self.u64()?;
        if len > self.bytes.len() as u64 {
            return Err(GgufError::Truncated);
        }
        String::from_utf8(self.take(len as usize)?.to_vec()).map_err(|_| GgufError::BadUtf8)
    }
    fn value(&mut self) -> Result<MetaValue, GgufError> {
        let ty = self.u32()?;
        self.typed_value(ty, 0)
    }
    fn typed_value(&mut self, ty: u32, depth: u32) -> Result<MetaValue, GgufError> {
        Ok(match ty {
            0 => MetaValue::U8(self.u8()?),
            1 => MetaValue::I8(self.u8()? as i8),
            2 => MetaValue::U16(self.u16()?),
            3 => MetaValue::I16(self.u16()? as i16),
            4 => MetaValue::U32(self.u32()?),
            5 => MetaValue::I32(self.u32()? as i32),
            6 => MetaValue::F32(f32::from_bits(self.u32()?)),
            7 => MetaValue::Bool(self.u8()? != 0),
            8 => MetaValue::Str(self.string()?),
            9 => {
                // Arrays may nest; cap the depth so a crafted file cannot
                // overflow the stack.
                if depth >= 8 {
                    return Err(GgufError::ArrayTooDeep);
                }
                let item_ty = self.u32()?;
                let len = self.u64()?;
                if len > self.bytes.len() as u64 {
                    return Err(GgufError::Truncated);
                }
                let mut items = Vec::with_capacity(len.min(1 << 20) as usize);
                for _ in 0..len {
                    items.push(self.typed_value(item_ty, depth + 1)?);
                }
                MetaValue::Array(items)
            }
            10 => MetaValue::U64(self.u64()?),
            11 => MetaValue::I64(self.u64()? as i64),
            12 => MetaValue::F64(f64::from_bits(self.u64()?)),
            other => return Err(GgufError::BadValueType(other)),
        })
    }
}

/// f16 to f32, exact by construction.
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = (bits >> 15) as u32;
    let exp = ((bits >> 10) & 0x1f) as u32;
    let frac = (bits & 0x3ff) as u32;
    let out = if exp == 0 {
        if frac == 0 {
            sign << 31
        } else {
            // subnormal
            let mut e = 127 - 15 + 1;
            let mut f = frac;
            while f & 0x400 == 0 {
                f <<= 1;
                e -= 1;
            }
            (sign << 31) | ((e as u32) << 23) | ((f & 0x3ff) << 13)
        }
    } else if exp == 0x1f {
        (sign << 31) | (0xff << 23) | (frac << 13)
    } else {
        (sign << 31) | ((exp + 127 - 15) << 23) | (frac << 13)
    };
    f32::from_bits(out)
}

impl Gguf {
    pub fn parse(bytes: Vec<u8>) -> Result<Gguf, GgufError> {
        let mut c = Cursor::new(&bytes);
        if c.take(4)? != MAGIC {
            return Err(GgufError::BadMagic);
        }
        let version = c.u32()?;
        if version != 3 {
            return Err(GgufError::UnsupportedVersion(version));
        }
        let tensor_count = c.u64()?;
        let kv_count = c.u64()?;
        if tensor_count > 1_000_000 || kv_count > 1_000_000 {
            return Err(GgufError::TooManyEntries(tensor_count.max(kv_count)));
        }
        let mut metadata = BTreeMap::new();
        for _ in 0..kv_count {
            let key = c.string()?;
            let value = c.value()?;
            metadata.insert(key, value);
        }
        // The count is already bounded at 1e6; cap the pre-allocation too so a
        // crafted header cannot reserve tens of megabytes up front.
        let mut tensors = Vec::with_capacity(tensor_count.min(1024) as usize);
        for _ in 0..tensor_count {
            let name = c.string()?;
            let n_dims = c.u32()?;
            if n_dims > 8 {
                return Err(GgufError::Truncated);
            }
            let mut dims = Vec::with_capacity(n_dims as usize);
            for _ in 0..n_dims {
                dims.push(c.u64()?);
            }
            let ty = c.u32()?;
            let offset = c.u64()?;
            tensors.push(TensorDescriptor {
                name,
                dims,
                ty,
                offset,
            });
        }
        let alignment = metadata
            .get("general.alignment")
            .and_then(MetaValue::as_u32)
            .unwrap_or(32) as usize;
        if alignment == 0 || !alignment.is_power_of_two() {
            return Err(GgufError::Truncated);
        }
        let data_start = (c.pos + alignment - 1) & !(alignment - 1);
        if data_start > bytes.len() {
            return Err(GgufError::Truncated);
        }
        Ok(Gguf {
            version,
            metadata,
            tensors,
            data: bytes,
            data_start,
        })
    }

    pub fn tensor(&self, name: &str) -> Option<&TensorDescriptor> {
        self.tensors.iter().find(|t| t.name == name)
    }

    /// Tensor data as f32. Supports F32 and F16 only.
    pub fn tensor_f32(&self, name: &str) -> Result<Vec<f32>, GgufError> {
        let info = self
            .tensor(name)
            .ok_or_else(|| GgufError::UnknownTensor(name.into()))?;
        let n = usize::try_from(info.elements().ok_or(GgufError::Truncated)?)
            .map_err(|_| GgufError::Truncated)?;
        let offset = usize::try_from(info.offset).map_err(|_| GgufError::Truncated)?;
        let start = self
            .data_start
            .checked_add(offset)
            .ok_or(GgufError::Truncated)?;
        match info.ty {
            0 => {
                let bytes = n.checked_mul(4).ok_or(GgufError::Truncated)?;
                let end = start.checked_add(bytes).ok_or(GgufError::Truncated)?;
                let raw = self.data.get(start..end).ok_or(GgufError::Truncated)?;
                Ok(raw
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect())
            }
            1 => {
                let bytes = n.checked_mul(2).ok_or(GgufError::Truncated)?;
                let end = start.checked_add(bytes).ok_or(GgufError::Truncated)?;
                let raw = self.data.get(start..end).ok_or(GgufError::Truncated)?;
                Ok(raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| f16_to_f32(u16::from_le_bytes(*b)))
                    .collect())
            }
            other => Err(GgufError::BadTensorType(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a tiny GGUF v3: one metadata string, one F32 tensor [2, 2].
    fn tiny_gguf() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&1u64.to_le_bytes()); // tensors
        b.extend_from_slice(&2u64.to_le_bytes()); // kvs
        // kv: general.architecture = "test"
        b.extend_from_slice(&(20u64).to_le_bytes());
        b.extend_from_slice(b"general.architecture");
        b.extend_from_slice(&8u32.to_le_bytes());
        b.extend_from_slice(&(4u64).to_le_bytes());
        b.extend_from_slice(b"test");
        // kv: general.alignment = 32
        b.extend_from_slice(&(17u64).to_le_bytes());
        b.extend_from_slice(b"general.alignment");
        b.extend_from_slice(&4u32.to_le_bytes());
        b.extend_from_slice(&32u32.to_le_bytes());
        // tensor: w, 2 dims [2,2], F32, offset 0
        b.extend_from_slice(&(1u64).to_le_bytes());
        b.extend_from_slice(b"w");
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&2u64.to_le_bytes());
        b.extend_from_slice(&2u64.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        while b.len() % 32 != 0 {
            b.push(0);
        }
        for v in [1.0f32, 2.0, 3.0, 4.0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    #[test]
    fn parses_metadata_and_tensor() {
        let g = Gguf::parse(tiny_gguf()).unwrap();
        assert_eq!(g.version, 3);
        assert_eq!(g.metadata["general.architecture"].as_str(), Some("test"));
        let t = g.tensor("w").unwrap();
        assert_eq!(t.dims, vec![2, 2]);
        assert_eq!(t.type_name(), "F32");
        assert_eq!(g.tensor_f32("w").unwrap(), vec![1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn rejects_bad_magic_and_truncation() {
        let mut b = tiny_gguf();
        b[0] = b'X';
        assert_eq!(Gguf::parse(b).unwrap_err(), GgufError::BadMagic);
        let b = tiny_gguf();
        assert_eq!(
            Gguf::parse(b[..10].to_vec()).unwrap_err(),
            GgufError::Truncated
        );
    }

    #[test]
    fn f16_conversion_matches_known_values() {
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x7c00), f32::INFINITY);
    }

    /// One tensor `w` with the given dims, type and offset, then raw f32 data.
    fn gguf_with_tensor(dims: &[u64], ty: u32, offset: u64, data: &[f32]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&1u64.to_le_bytes()); // tensors
        b.extend_from_slice(&0u64.to_le_bytes()); // kvs
        b.extend_from_slice(&(1u64).to_le_bytes());
        b.extend_from_slice(b"w");
        b.extend_from_slice(&(dims.len() as u32).to_le_bytes());
        for d in dims {
            b.extend_from_slice(&d.to_le_bytes());
        }
        b.extend_from_slice(&ty.to_le_bytes());
        b.extend_from_slice(&offset.to_le_bytes());
        while b.len() % 32 != 0 {
            b.push(0);
        }
        for v in data {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    #[test]
    fn oversized_dimensions_are_rejected_not_overflowed() {
        let g = Gguf::parse(gguf_with_tensor(&[u64::MAX, 2], 0, 0, &[1.0])).unwrap();
        assert_eq!(g.tensor_f32("w").unwrap_err(), GgufError::Truncated);
    }

    #[test]
    fn oversized_offset_is_rejected_not_overflowed() {
        let g = Gguf::parse(gguf_with_tensor(&[2], 0, u64::MAX, &[1.0, 2.0])).unwrap();
        assert_eq!(g.tensor_f32("w").unwrap_err(), GgufError::Truncated);
    }

    /// Write the body of an array value nested `levels` deep: the item type is
    /// declared once, then the items follow.
    fn nested_array(levels: u32, out: &mut Vec<u8>) {
        if levels <= 1 {
            out.extend_from_slice(&4u32.to_le_bytes()); // item: u32
            out.extend_from_slice(&1u64.to_le_bytes()); // one item
            out.extend_from_slice(&7u32.to_le_bytes());
        } else {
            out.extend_from_slice(&9u32.to_le_bytes()); // item: array
            out.extend_from_slice(&1u64.to_le_bytes());
            nested_array(levels - 1, out);
        }
    }

    fn gguf_with_nested_array(levels: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes()); // tensors
        b.extend_from_slice(&1u64.to_le_bytes()); // kvs
        b.extend_from_slice(&(1u64).to_le_bytes());
        b.extend_from_slice(b"k");
        b.extend_from_slice(&9u32.to_le_bytes()); // the value is an array
        nested_array(levels, &mut b);
        while b.len() % 32 != 0 {
            b.push(0);
        }
        b
    }

    #[test]
    fn deep_array_nesting_is_rejected() {
        let eight = Gguf::parse(gguf_with_nested_array(8));
        assert!(eight.is_ok(), "{:?}", eight.err());
        assert_eq!(
            Gguf::parse(gguf_with_nested_array(9)).unwrap_err(),
            GgufError::ArrayTooDeep
        );
    }
}

#[cfg(test)]
mod fuzz_lite {
    use super::*;

    fn lcg() -> impl FnMut() -> u64 {
        let mut seed = 0x9E3779B97F4A7C15u64;
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }
    }

    fn minimal() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&1u64.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        b.extend_from_slice(&(1u64).to_le_bytes());
        b.extend_from_slice(b"w");
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&2u64.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        while b.len() % 32 != 0 {
            b.push(0);
        }
        for v in [1.0f32, 2.0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    #[test]
    fn random_and_mutated_headers_never_panic() {
        let mut next = lcg();
        for len in 0..400 {
            let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            let _ = Gguf::parse(bytes);
        }
        let valid = minimal();
        for _ in 0..3000 {
            let mut bytes = valid.clone();
            let i = (next() as usize) % bytes.len();
            bytes[i] ^= (next() as u8) | 1;
            let _ = Gguf::parse(bytes);
        }
    }
}
