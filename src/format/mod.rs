//! The file of an index as bytes, `docs/format.md`: what each part is
//! written as and what is checked of it when it is read. Nothing here
//! opens a file.

pub mod attachment;
pub mod bytes;
pub mod frames;
pub mod record;
pub mod root;
pub mod rows;
pub mod segment;

use crate::error::{Error, Result};
use bytes::{crc, put_u32, put_u64, u32_at, u64_at};

pub const MAGIC: [u8; 8] = [0x89, b'A', b'I', b'L', b'D', b'B', 0x0D, 0x0A];
/// The version whose attachments are each the bytes as they were given,
/// in a block of its own: what a writer makes unless it is asked for
/// another.
pub const VERSION: u32 = 1;
/// The version whose attachments may be compressed, and may be one
/// block for several.
pub const COMPRESSED: u32 = 2;
pub const HEADER_LEN: usize = 32;
pub const BLOCK_MAGIC: [u8; 4] = *b"ABLK";
pub const BLOCK_HEADER_LEN: usize = 32;

pub const MAX_DIMENSION: u32 = 65536;
pub const MAX_RECORDS: u64 = 1 << 40;
pub const MAX_SEGMENTS: u32 = 65536;
pub const MAX_SECTIONS: u32 = 256;
pub const MAX_KEYS: usize = 65535;
pub const MAX_FIELDS: usize = 65535;
pub const MAX_KEY_LEN: usize = 255;
pub const MAX_NAME_LEN: usize = 65535;
pub const MAX_TEXT_LEN: usize = u32::MAX as usize;
pub const MAX_SECTION_NAME_LEN: usize = 64;

/// How two vectors are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// The cosine of the angle between them; a higher score is nearer.
    Cosine,
    /// The Euclidean distance; a lower score is nearer.
    L2,
    /// Their product; a higher score is nearer.
    Dot,
}

impl Measure {
    pub fn code(self) -> u32 {
        match self {
            Measure::Cosine => 0,
            Measure::L2 => 1,
            Measure::Dot => 2,
        }
    }

    pub fn from_code(code: u32) -> Option<Measure> {
        match code {
            0 => Some(Measure::Cosine),
            1 => Some(Measure::L2),
            2 => Some(Measure::Dot),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Measure::Cosine => "cosine",
            Measure::L2 => "l2",
            Measure::Dot => "dot",
        }
    }

    pub fn from_name(name: &str) -> Option<Measure> {
        match name {
            "cosine" => Some(Measure::Cosine),
            "l2" => Some(Measure::L2),
            "dot" => Some(Measure::Dot),
            _ => None,
        }
    }
}

/// The first 32 bytes of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// The version of the format, `VERSION` or `COMPRESSED`.
    pub version: u32,
    pub dimension: u32,
    pub measure: Measure,
}

impl Header {
    pub fn new(dimension: u32, measure: Measure) -> Result<Header> {
        if dimension == 0 || dimension > MAX_DIMENSION {
            return Err(Error::invalid(format!(
                "the dimension {dimension} is not 1 to {MAX_DIMENSION}"
            )));
        }
        Ok(Header {
            version: VERSION,
            dimension,
            measure,
        })
    }

    /// The header of a file whose attachments may be compressed.
    pub fn compressed(self) -> Header {
        Header {
            version: COMPRESSED,
            ..self
        }
    }

    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = Vec::with_capacity(HEADER_LEN);
        out.extend_from_slice(&MAGIC);
        put_u32(&mut out, self.version);
        put_u32(&mut out, self.dimension);
        put_u32(&mut out, self.measure.code());
        put_u32(&mut out, 0);
        let sum = crc(&out);
        put_u32(&mut out, sum);
        put_u32(&mut out, 0);
        // the six writes above are 32 bytes
        let mut a = [0u8; HEADER_LEN];
        a.copy_from_slice(&out);
        a
    }

    /// The header at the start of `file`.
    pub fn decode(file: &[u8]) -> Result<Header> {
        if file.len() < HEADER_LEN {
            return Err(Error::invalid("the file is shorter than a header"));
        }
        let b = &file[..HEADER_LEN];
        if b[..8] != MAGIC {
            return Err(Error::invalid(
                "the file does not start as an index of aildb",
            ));
        }
        let version = u32_at(b, 8);
        if version != VERSION && version != COMPRESSED {
            return Err(Error::invalid(format!(
                "the file has the version {version}, and this aildb reads the versions {VERSION} and {COMPRESSED}"
            )));
        }
        if u32_at(b, 24) != crc(&b[..24]) {
            return Err(Error::invalid("the header has another CRC-32 than it says"));
        }
        let dimension = u32_at(b, 12);
        let measure = Measure::from_code(u32_at(b, 16))
            .ok_or_else(|| Error::invalid("the header has a measure that is not known"))?;
        if u32_at(b, 20) != 0 || u32_at(b, 28) != 0 {
            return Err(Error::invalid(
                "the header has bytes that are not zeros where zeros are",
            ));
        }
        Ok(Header {
            version,
            ..Header::new(dimension, measure)?
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Segment,
    Root,
}

/// The 32 bytes before the body of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockHeader {
    pub kind: BlockKind,
    pub body_len: u64,
    pub head_len: u64,
    pub head_crc: u32,
}

impl BlockHeader {
    pub fn encode(&self) -> [u8; BLOCK_HEADER_LEN] {
        let mut out = Vec::with_capacity(BLOCK_HEADER_LEN);
        out.extend_from_slice(&BLOCK_MAGIC);
        put_u32(
            &mut out,
            match self.kind {
                BlockKind::Segment => 1,
                BlockKind::Root => 2,
            },
        );
        put_u64(&mut out, self.body_len);
        put_u64(&mut out, self.head_len);
        put_u32(&mut out, self.head_crc);
        let sum = crc(&out);
        put_u32(&mut out, sum);
        let mut a = [0u8; BLOCK_HEADER_LEN];
        a.copy_from_slice(&out);
        a
    }

    /// The block header in the first 32 bytes of `b`, or nothing when
    /// they are not one: a reader stops there and takes no error for it.
    pub fn decode(b: &[u8]) -> Option<BlockHeader> {
        if b.len() < BLOCK_HEADER_LEN || b[..4] != BLOCK_MAGIC {
            return None;
        }
        if u32_at(b, 28) != crc(&b[..28]) {
            return None;
        }
        let kind = match u32_at(b, 4) {
            1 => BlockKind::Segment,
            2 => BlockKind::Root,
            _ => return None,
        };
        let body_len = u64_at(b, 8);
        let head_len = u64_at(b, 16);
        if !body_len.is_multiple_of(8) || head_len > body_len {
            return None;
        }
        Some(BlockHeader {
            kind,
            body_len,
            head_len,
            head_crc: u32_at(b, 24),
        })
    }
}
