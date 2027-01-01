//! An attachment compressed before its block is written: the header of
//! a block has the length of its body and nothing that was written is
//! written over, so the frames are kept beside the index until all of
//! them are made.

use std::io::{BufWriter, Read, Write};
use std::path::Path;

use super::scratch::{Bytes, Scratch};
use super::writer::{ended, some_of};
use crate::error::{Error, Result};
use crate::format::frames::{Encoder, FRAME, decode_frame, encode_table, is_smaller};

/// After so many frames that came to nearly what they were made of,
/// the rest is not tried: a video or an archive is compressed already.
const TRIED: u64 = 4;
/// What the frames must leave out of the bytes they were made of for
/// the rest to be tried: one byte in so many.
const WORTH: u64 = 50;

/// The frames of an attachment of up to `FRAME` bytes are in memory,
/// and those of a longer one in a file that is gone with them.
enum Held {
    Memory(Vec<u8>),
    File(Bytes),
}

/// The first frames of an attachment, or all of them.
pub(super) struct Compressed {
    held: Held,
    /// Where each frame ends.
    ends: Vec<u64>,
    /// The bytes that they were made of, and those of the attachment.
    read: u64,
    len: u64,
    /// The CRC-32 of the bytes they were made of.
    pub crc: u32,
}

/// The `len` bytes that `from` gives first, which are more than none,
/// compressed beside `index`, or as many of them as it takes to see
/// that it is not worth it: `from` is then where the frames end.
pub(super) fn compress(
    index: &Path,
    name: &str,
    len: u64,
    from: &mut dyn Read,
) -> Result<Compressed> {
    // no error of these is one of the bytes that are to be kept
    let failed = |e| Error::io(format!("cannot compress {name:?}"), e);
    let mut encoder = Encoder::new().map_err(failed)?;
    let scratch = match len > u64::from(FRAME) {
        true => Some(Scratch::create(index)?),
        false => None,
    };
    let mut out = scratch
        .as_ref()
        .map(|s| BufWriter::with_capacity(1 << 20, s.file()));
    let mut memory = Vec::new();
    let mut ends = Vec::new();
    let (mut read, mut end) = (0u64, 0u64);
    let mut sum = crc32fast::Hasher::new();
    let mut frame = vec![0u8; len.min(u64::from(FRAME)) as usize];
    while read < len {
        let want = (len - read).min(u64::from(FRAME)) as usize;
        let mut got = 0;
        while got < want {
            match some_of(name, from, &mut frame[got..want])? {
                0 => return Err(ended(name, len - read - got as u64, len)),
                n => got += n,
            }
        }
        sum.update(&frame[..want]);
        let one = encoder.encode(&frame[..want]).map_err(failed)?;
        match (&mut out, &scratch) {
            (Some(out), Some(s)) => out.write_all(&one).map_err(|e| s.error(e))?,
            _ => memory.extend_from_slice(&one),
        }
        read += want as u64;
        end += one.len() as u64;
        ends.push(end);
        if ends.len() as u64 == TRIED && end > read - read / WORTH {
            break;
        }
    }
    out.map(|mut out| out.flush()).transpose().map_err(failed)?;
    let held = match scratch {
        Some(s) => Held::File(s.read()?),
        None => Held::Memory(memory),
    };
    Ok(Compressed {
        held,
        ends,
        read,
        len,
        crc: sum.finalize(),
    })
}

impl Compressed {
    fn frames(&self) -> &[u8] {
        match &self.held {
            Held::Memory(bytes) => bytes,
            Held::File(bytes) => bytes,
        }
    }

    /// The table and the frames, if they are all of the attachment and
    /// a smaller block than its bytes.
    pub fn stored(&self) -> Option<(Vec<u8>, &[u8])> {
        let frames = self.frames();
        let count = self.ends.len() as u64;
        (self.read == self.len && is_smaller(count, frames.len() as u64, self.len))
            .then(|| (encode_table(FRAME, &self.ends), frames))
    }

    /// The bytes that the frames were made of, again: what gave them
    /// gives them once, and may be another thing by now.
    pub fn again(&self) -> Again<'_> {
        Again {
            of: self,
            next: 0,
            decoded: Vec::new(),
            at: 0,
        }
    }
}

/// What `Compressed::again` gives.
pub(super) struct Again<'a> {
    of: &'a Compressed,
    next: usize,
    decoded: Vec<u8>,
    at: usize,
}

impl Read for Again<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.at == self.decoded.len() {
            let Some(&end) = self.of.ends.get(self.next) else {
                return Ok(0);
            };
            let from = match self.next {
                0 => 0,
                n => self.of.ends[n - 1],
            };
            let want = (self.of.read - self.next as u64 * u64::from(FRAME)).min(u64::from(FRAME));
            let frame = &self.of.frames()[from as usize..end as usize];
            decode_frame(frame, want as usize, &mut self.decoded).map_err(super::payload::as_io)?;
            self.next += 1;
            self.at = 0;
        }
        let n = out.len().min(self.decoded.len() - self.at);
        out[..n].copy_from_slice(&self.decoded[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}
