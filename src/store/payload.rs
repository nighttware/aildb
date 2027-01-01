//! The bytes of an attachment as they were given to the writer, read
//! from where an index is mapped: whole, a piece at a time, or as a
//! file that is read and sought in.

use std::borrow::{Borrow, Cow};

use super::reader::Index;
use crate::error::{Error, Result};
use crate::format::attachment::Attachment;
use crate::format::frames::Frames;

/// The bytes of a piece of what is stored as it is; of what is in
/// frames a piece is a frame.
const PIECE: usize = 1 << 20;

/// An attachment of an index that is open. It is where the bytes are,
/// and none of them is copied before they are asked for. They are not
/// summed (`Index::attachment`). Two are equal if the index keeps the
/// same bytes of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Payload<'a>(Form<'a>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form<'a> {
    Raw(&'a [u8]),
    Frames(Frames<'a>),
}

impl<'a> Payload<'a> {
    pub(super) fn raw_of(bytes: &'a [u8]) -> Payload<'a> {
        Payload(Form::Raw(bytes))
    }

    pub(super) fn frames_of(frames: Frames<'a>) -> Payload<'a> {
        Payload(Form::Frames(frames))
    }

    /// The number of bytes that were attached.
    pub fn len(&self) -> u64 {
        match &self.0 {
            Form::Raw(bytes) => bytes.len() as u64,
            Form::Frames(frames) => frames.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether its frames follow each other as their table says, with
    /// none of them decoded.
    pub(super) fn validate(&self) -> Result<()> {
        match &self.0 {
            Form::Raw(_) => Ok(()),
            Form::Frames(frames) => frames.validate(),
        }
    }

    /// The bytes where the index is mapped, if the file has them as
    /// they were attached, and nothing if it has them compressed.
    pub fn raw(&self) -> Option<&'a [u8]> {
        match self.0 {
            Form::Raw(bytes) => Some(bytes),
            Form::Frames(_) => None,
        }
    }

    /// All the bytes. Where the file has them in another form they are
    /// made in memory, as many as `len` says: `pieces` and
    /// `AttachmentReader` are for those of a file of any length.
    pub fn bytes(&self) -> Result<Cow<'a, [u8]>> {
        if let Some(bytes) = self.raw() {
            return Ok(Cow::Borrowed(bytes));
        }
        // the length is what a file says, and the bytes are made as
        // the frames give them
        let mut all = Vec::new();
        let mut pieces = self.pieces();
        while let Some(piece) = pieces.next_piece()? {
            all.extend_from_slice(piece);
        }
        Ok(Cow::Owned(all))
    }

    /// The bytes from the first to the last, a piece at a time.
    pub fn pieces(&self) -> Pieces<'a> {
        Pieces {
            payload: *self,
            next: 0,
            decoded: Vec::new(),
        }
    }

    /// The bytes of a piece, but for the last.
    fn step(&self) -> u64 {
        match &self.0 {
            Form::Raw(_) => PIECE as u64,
            Form::Frames(frames) => frames.frame(),
        }
    }

    fn count(&self) -> u64 {
        self.len().div_ceil(self.step())
    }

    /// The piece that has the byte `at`, which is before the last, and
    /// where the piece begins.
    fn piece_of(&self, at: u64) -> (u64, u64) {
        let n = at / self.step();
        (n, n * self.step())
    }

    /// The piece `n`, which is below `count`: where the file is
    /// mapped, or in `decoded`.
    fn piece<'b>(&self, n: u64, decoded: &'b mut Vec<u8>) -> Result<&'b [u8]>
    where
        'a: 'b,
    {
        match &self.0 {
            Form::Raw(bytes) => {
                let from = n as usize * PIECE;
                Ok(&bytes[from..bytes.len().min(from + PIECE)])
            }
            Form::Frames(frames) => {
                frames.decode(n, decoded)?;
                Ok(decoded)
            }
        }
    }
}

/// What `Payload::pieces` gives.
pub struct Pieces<'a> {
    payload: Payload<'a>,
    next: u64,
    decoded: Vec<u8>,
}

impl Pieces<'_> {
    /// The next piece, which is at least one byte, or nothing after
    /// the last.
    pub fn next_piece(&mut self) -> Result<Option<&[u8]>> {
        if self.next == self.payload.count() {
            return Ok(None);
        }
        self.next += 1;
        self.payload
            .piece(self.next - 1, &mut self.decoded)
            .map(Some)
    }
}

/// An attachment as a file that is read and sought in. It holds the
/// index, or a reference to one, so an index that is given to it stays
/// mapped for as long as it is read, also when another file takes the
/// name of that one. Of an attachment in frames it holds the one that
/// was read last. The bytes are not summed.
pub struct AttachmentReader<I: Borrow<Index>> {
    index: I,
    attachment: Attachment,
    at: u64,
    /// The frame that was decoded last, and which one it is.
    decoded: Vec<u8>,
    frame: Option<u64>,
}

impl<I: Borrow<Index>> AttachmentReader<I> {
    /// The attachment `name` of `index` from its first byte, or
    /// nothing if the index has none of that name.
    pub fn new(index: I, name: &str) -> Result<Option<AttachmentReader<I>>> {
        if index.borrow().attachment(name)?.is_none() {
            return Ok(None);
        }
        let attachment = index.borrow().attachments()[name];
        Ok(Some(AttachmentReader {
            index,
            attachment,
            at: 0,
            decoded: Vec::new(),
            frame: None,
        }))
    }

    /// The number of its bytes.
    pub fn len(&self) -> u64 {
        self.attachment.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn give(&mut self, out: &mut [u8]) -> Result<usize> {
        if self.at >= self.len() || out.is_empty() {
            return Ok(0);
        }
        let payload = self.index.borrow().payload(&self.attachment)?;
        let (n, begins) = payload.piece_of(self.at);
        let piece = match self.frame == Some(n) {
            true => &self.decoded[..],
            false => {
                self.frame = None;
                let piece = payload.piece(n, &mut self.decoded)?;
                if payload.raw().is_none() {
                    self.frame = Some(n);
                }
                piece
            }
        };
        let from = (self.at - begins) as usize;
        let n = out.len().min(piece.len() - from);
        out[..n].copy_from_slice(&piece[from..from + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl<I: Borrow<Index>> std::io::Read for AttachmentReader<I> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        self.give(out).map_err(as_io)
    }
}

impl<I: Borrow<Index>> std::io::Seek for AttachmentReader<I> {
    /// A place after the last byte is one, where nothing is read, as
    /// it is of a file.
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            std::io::SeekFrom::Start(at) => Some(at),
            std::io::SeekFrom::End(by) => self.len().checked_add_signed(by),
            std::io::SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        match at {
            Some(at) => {
                self.at = at;
                Ok(at)
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "a place before the first byte",
            )),
        }
    }
}

/// An error of the library where one of the system is asked for.
pub(crate) fn as_io(e: Error) -> std::io::Error {
    match e {
        Error::Io(_, e) => e,
        e => std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()),
    }
}
