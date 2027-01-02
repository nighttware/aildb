//! The compressed form of an attachment (`docs/format.md`, "The
//! frames of an attachment"): its bytes cut into frames of one
//! length, each compressed alone by Zstandard, with where each ends
//! before them. So any of its bytes are read by decoding one frame.
//! No other module calls Zstandard.

use super::bytes::{put_u32, put_u64, u32_at, u64_at};
use crate::error::{Error, Result};

/// The least and the most bytes of the attachment that a frame has,
/// but for the last, which has those that are left.
pub const MIN_FRAME: u32 = 1 << 16;
pub const MAX_FRAME: u32 = 1 << 23;

/// The bytes of a frame as a writer cuts them, and the level of
/// Zstandard it compresses them by: the format asks for neither.
pub const FRAME: u32 = 1 << 18;
const LEVEL: i32 = 3;
/// What a writer asks that the frames leave out of the bytes they are
/// made of: one byte in so many.
pub const WORTH: u64 = 50;

/// The bytes before the ends of the frames.
const HEAD: usize = 8;

/// The bytes before the first of `count` frames.
pub fn table_len(count: u64) -> u64 {
    HEAD as u64 + 8 * count
}

/// What is before the frames: the bytes of a frame, the number of
/// them, and where each ends, counted from the start of the first.
pub fn encode_table(frame: u32, ends: &[u64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(table_len(ends.len() as u64) as usize);
    put_u32(&mut out, frame);
    put_u32(&mut out, ends.len() as u32);
    for &end in ends {
        put_u64(&mut out, end);
    }
    out
}

/// Whether a writer stores `count` frames of `bytes` bytes in the
/// place of the `len` bytes they are made of: a block that is smaller,
/// and by enough for a reader to decode it where it would have the
/// bytes as they are.
pub fn is_worth(count: u64, bytes: u64, len: u64) -> bool {
    table_len(count)
        .checked_add(bytes)
        .is_some_and(|all| all.div_ceil(8) < len.div_ceil(8) && all <= len - len / WORTH)
        // the number of frames is in 4 bytes
        && u32::try_from(count).is_ok()
}

/// The frames of an attachment, where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames<'a> {
    ends: &'a [u8],
    frames: &'a [u8],
    frame: u64,
    len: u64,
}

fn refused(why: &str) -> Error {
    Error::invalid(format!("the frames of an attachment {why}"))
}

impl<'a> Frames<'a> {
    /// The frames that `stored` has of an attachment of `len` bytes.
    /// It reads the head of the table and its last end, however many
    /// frames there are: `validate` looks at each.
    pub fn open(stored: &'a [u8], len: u64) -> Result<Frames<'a>> {
        if stored.len() < HEAD {
            return Err(refused("end before their table"));
        }
        let frame = u32_at(stored, 0);
        let count = u64::from(u32_at(stored, 4));
        if !(MIN_FRAME..=MAX_FRAME).contains(&frame) {
            return Err(refused("have a length that no frame has"));
        }
        let frame = u64::from(frame);
        if count == 0 || count != len.div_ceil(frame) {
            return Err(refused("are not as many as its bytes need"));
        }
        let Some((table, frames)) = usize::try_from(table_len(count))
            .ok()
            .and_then(|at| stored.split_at_checked(at))
        else {
            return Err(refused("end before their table does"));
        };
        let ends = &table[HEAD..];
        if u64_at(ends, ends.len() - 8) != frames.len() as u64 {
            return Err(refused("do not end where their table says"));
        }
        Ok(Frames {
            ends,
            frames,
            frame,
            len,
        })
    }

    /// The bytes of the attachment that a frame has, but for the last.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// The bytes of the attachment.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// No attachment of no byte is in frames.
    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn count(&self) -> u64 {
        (self.ends.len() / 8) as u64
    }

    /// The frame `n`, which is below `count`, as it is in the file.
    fn compressed(&self, n: u64) -> Result<&'a [u8]> {
        let n = n as usize;
        let from = match n {
            0 => 0,
            _ => u64_at(self.ends, (n - 1) * 8),
        };
        let to = u64_at(self.ends, n * 8);
        // the two may be anything, and none is taken to be a place
        // before it is known to be one
        let range = usize::try_from(from).ok().zip(usize::try_from(to).ok());
        range
            .filter(|(from, to)| from < to)
            .and_then(|(from, to)| self.frames.get(from..to))
            .ok_or_else(|| refused("do not follow each other"))
    }

    /// The bytes of the frame `n` in the place of what `out` has: an
    /// error if `n` is not below `count`. They are as many as the place of the
    /// frame asks for: one that says it has more or fewer is refused,
    /// and no more is ever written.
    pub fn decode(&self, n: u64, out: &mut Vec<u8>) -> Result<()> {
        if n >= self.count() {
            out.clear();
            return Err(refused("are not as many as were asked for"));
        }
        let compressed = self.compressed(n)?;
        // no frame is longer than `MAX_FRAME`
        let want = (self.len - n * self.frame).min(self.frame) as usize;
        crate::hook::count("frame-decoded");
        decode_frame(compressed, want, out)
    }

    /// Whether the frames follow each other from the first byte to
    /// the last. That each can be decoded is for whoever reads them.
    pub fn validate(&self) -> Result<()> {
        (0..self.count()).try_for_each(|n| self.compressed(n).map(|_| ()))
    }
}

/// The `want` bytes of the frame `compressed`, at most `MAX_FRAME` of
/// them, in the place of what `out` has: an error, and nothing in
/// `out`, if it is not one whole frame of as many.
pub fn decode_frame(compressed: &[u8], want: usize, out: &mut Vec<u8>) -> Result<()> {
    if want > MAX_FRAME as usize {
        out.clear();
        return Err(refused("have a length that no frame has"));
    }
    // one frame and nothing after it
    if zstd::zstd_safe::find_frame_compressed_size(compressed) != Ok(compressed.len()) {
        out.clear();
        return Err(refused("have one that is not whole"));
    }
    out.resize(want, 0);
    // the slice and not the vector, whose whole capacity would be
    // written to
    match zstd::bulk::decompress_to_buffer(compressed, out.as_mut_slice()) {
        Ok(got) if got == want => Ok(()),
        _ => {
            out.clear();
            Err(refused("have one that cannot be decoded to its bytes"))
        }
    }
}

/// What compresses the frames of an attachment.
pub struct Encoder(zstd::bulk::Compressor<'static>);

impl Encoder {
    pub fn new() -> std::io::Result<Encoder> {
        Encoder::at(LEVEL)
    }

    /// One of another level of Zstandard, for a measurement: a writer
    /// of an index uses `new`.
    pub fn at(level: i32) -> std::io::Result<Encoder> {
        zstd::bulk::Compressor::new(level).map(Encoder)
    }

    /// `bytes`, which are those of one frame, compressed.
    pub fn encode(&mut self, bytes: &[u8]) -> std::io::Result<Vec<u8>> {
        self.0.compress(bytes)
    }
}
