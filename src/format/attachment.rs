//! Attachments: bytes with a name that an index keeps beside its
//! records, each in a block of its own, and the section of the root
//! that names them (`docs/format.md`, "Attachments").

use std::collections::BTreeMap;

use super::bytes::{Rd, put_pad8, put_u16, put_u32, put_u64};
use super::{BlockHeader, BlockKind, MAX_NAME_LEN};
use crate::error::{Error, Result};

/// The section of a root that names the attachments of the index.
pub const SECTION: &str = "attachments";

/// Where the bytes of an attachment are, and what they are checked
/// by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// Where the block header of its block starts in the file.
    pub offset: u64,
    /// The number of its bytes, which are the first of the body.
    pub len: u64,
    /// The CRC-32 of its bytes.
    pub crc: u32,
}

/// The header of the block of an attachment of `len` bytes: a block
/// of the kind of a segment with no head, which no root names as a
/// segment.
pub fn block_header(len: u64) -> BlockHeader {
    BlockHeader {
        kind: BlockKind::Segment,
        body_len: len.div_ceil(8) * 8,
        head_len: 0,
        // the CRC-32 of no byte
        head_crc: 0,
    }
}

/// Whether a block is one of an attachment.
pub fn is_block(header: &BlockHeader) -> bool {
    header.kind == BlockKind::Segment && header.head_len == 0 && header.head_crc == 0
}

/// Whether `name` can be the name of an attachment: 1 to 65535 bytes.
pub fn name_is_valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME_LEN
}

/// The section for these attachments.
pub fn encode(all: &BTreeMap<String, Attachment>) -> Vec<u8> {
    let mut out = Vec::new();
    put_u64(&mut out, all.len() as u64);
    for (name, a) in all {
        put_u16(&mut out, name.len() as u16);
        out.extend_from_slice(name.as_bytes());
        put_pad8(&mut out);
        put_u64(&mut out, a.offset);
        put_u64(&mut out, a.len);
        put_u32(&mut out, a.crc);
        put_u32(&mut out, 0);
    }
    out
}

/// The attachments that a section names. That each is a whole block
/// of an attachment before the root is for the reader of the file to
/// check.
pub fn decode(section: &[u8]) -> Result<BTreeMap<String, Attachment>> {
    let mut rd = Rd::new(section, "the attachments of a root");
    let n = rd.u64()?;
    // an attachment is 32 bytes of the section at least
    if n > (rd.left() / 32) as u64 {
        return Err(Error::invalid("the attachments of a root end too early"));
    }
    let mut all = BTreeMap::new();
    let mut last: Option<&str> = None;
    for _ in 0..n {
        let len = rd.u16()? as usize;
        let name = std::str::from_utf8(rd.take(len)?)
            .map_err(|_| Error::invalid("the name of an attachment is not UTF-8"))?;
        rd.pad8()?;
        let offset = rd.u64()?;
        let len = rd.u64()?;
        let crc = rd.u32()?;
        if rd.u32()? != 0 {
            return Err(Error::invalid(
                "the attachments of a root have bytes that are not zeros where zeros are",
            ));
        }
        if name.is_empty() || last.is_some_and(|l| l >= name) {
            return Err(Error::invalid(
                "the attachments of a root are not named, distinct and in order",
            ));
        }
        if len > u64::MAX - 8 {
            return Err(Error::invalid("an attachment is too large"));
        }
        last = Some(name);
        all.insert(name.to_string(), Attachment { offset, len, crc });
    }
    if rd.left() != 0 {
        return Err(Error::invalid(
            "the attachments of a root have bytes after the last",
        ));
    }
    Ok(all)
}
