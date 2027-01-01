//! Which index has a name: the file, and its root in use. The lock of
//! an index keeps other writers out, and not a program that copies or
//! moves a file, which may put another file by the name or other bytes
//! in the same one.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::reader::Index;
use crate::error::{Error, Result};
use crate::format::{BLOCK_HEADER_LEN, BlockHeader, BlockKind};

/// A root by its bytes: the sequence of one may be that of another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Last {
    at: u64,
    end: u64,
    sum: [u8; 32],
}

impl Last {
    pub(super) fn new(at: u64, block: &[u8]) -> Last {
        Last {
            at,
            end: at + block.len() as u64,
            sum: Sha256::digest(block).into(),
        }
    }

    /// Whether `file` has the root where it was.
    fn is_of(&self, file: &mut File) -> std::io::Result<bool> {
        file.seek(SeekFrom::Start(self.at))?;
        let mut sum = Sha256::new();
        let mut left = self.end - self.at;
        let mut part = vec![0; left.min(1 << 16) as usize];
        while left > 0 {
            let want = left.min(part.len() as u64) as usize;
            let got = match file.read(&mut part[..want]) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                got => got?,
            };
            if got == 0 {
                return Ok(false);
            }
            sum.update(&part[..got]);
            left -= got as u64;
        }
        Ok(<[u8; 32]>::from(sum.finalize()) == self.sum)
    }
}

/// An index as it was found. The file is held open, so that no other is
/// given its number.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    file: same_file::Handle,
    last: Last,
    len: u64,
}

impl Found {
    /// The index at `path`, and which it is. Where another gets the
    /// name between the two, they are not of each other, and no later
    /// look finds the same.
    pub fn open(path: &Path) -> Result<(Found, Index)> {
        let file = same_file::Handle::from_path(path)
            .map_err(|e| Error::io(format!("cannot open {}", path.display()), e))?;
        let index = Index::open(path)?;
        let found = Found {
            file,
            last: Last::new(index.root_at(), index.root_block()),
            len: index.end() + index.tail(),
        };
        Ok((found, index))
    }

    pub(super) fn into_last(self) -> Last {
        self.last
    }

    /// What a writer has in `file`, whose root in use is `last`.
    pub(super) fn of(file: &File, last: &Last, len: u64) -> std::io::Result<Found> {
        Ok(Found {
            file: same_file::Handle::from_file(file.try_clone()?)?,
            last: last.clone(),
            len,
        })
    }

    /// Whether it is what has the name `path` now, with nothing more.
    pub fn is_at(&self, path: &Path) -> bool {
        File::open(path)
            .and_then(|mut now| has(&mut now, &self.file, &self.last, self.len))
            .unwrap_or(false)
    }

    /// Whether it is `file`.
    pub(super) fn is(&self, file: &File) -> bool {
        let file = file.try_clone().and_then(same_file::Handle::from_file);
        file.is_ok_and(|file| file == self.file)
    }
}

/// A block that a writer added and no root names yet, as it is to be in
/// the file.
#[derive(Debug)]
pub(super) struct Block {
    pub at: u64,
    /// The header of the block, and the head of a segment.
    pub head: Vec<u8>,
    /// Each part that follows: its bytes, with the zeros after them
    /// left out, and their CRC-32.
    pub parts: Vec<(u64, u32)>,
}

impl Block {
    fn has_head(&self, file: &mut File) -> std::io::Result<bool> {
        file.seek(SeekFrom::Start(self.at))?;
        let mut head = vec![0; self.head.len()];
        Ok(whole(file.read_exact(&mut head))? && head == self.head)
    }

    /// `part` is where the bytes are read to.
    fn is_of(&self, file: &mut File, part: &mut [u8]) -> std::io::Result<bool> {
        if !self.has_head(file)? {
            return Ok(false);
        }
        for &(len, crc) in &self.parts {
            let mut sum = crc32fast::Hasher::new();
            let mut left = len;
            while left > 0 {
                let want = left.min(part.len() as u64) as usize;
                if !whole(file.read_exact(&mut part[..want]))? {
                    return Ok(false);
                }
                sum.update(&part[..want]);
                left -= want as u64;
            }
            let mut zeros = [0; 8];
            let zeros = &mut zeros[..(len.next_multiple_of(8) - len) as usize];
            if !whole(file.read_exact(zeros))? || zeros.iter().any(|b| *b != 0) {
                return Ok(false);
            }
            if sum.finalize() != crc {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Whether what was read was there; other errors stay errors.
fn whole(read: std::io::Result<()>) -> std::io::Result<bool> {
    match read {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// Whether what has the name `path` is the file of a writer, of `len`
/// bytes, with the root `last`, no other after it, and the blocks
/// `added`.
pub(super) fn is_there(
    path: &Path,
    file: &File,
    last: &Last,
    len: u64,
    added: &[Block],
) -> std::io::Result<bool> {
    let file = same_file::Handle::from_file(file.try_clone()?)?;
    let mut now = match File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        now => now?,
    };
    if !has(&mut now, &file, last, len)? {
        return Ok(false);
    }
    if added.is_empty() {
        return Ok(true);
    }
    let mut part = vec![0; 1 << 18];
    for block in added {
        if !block.is_of(&mut now, &mut part)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether a writer may write at `end`, where what it has in `file`
/// ends: what it wrote last is there, and no root after it. It is asked
/// before each block, and so reads no more than the head of the last.
pub(super) fn may_write(
    file: &mut File,
    last: &Last,
    added: Option<&Block>,
    end: u64,
) -> std::io::Result<bool> {
    let there = match added {
        Some(block) => block.has_head(file)?,
        None => last.is_of(file)?,
    };
    Ok(there && !has_root(file, end)?)
}

/// Whether a reader of the file finds a root from `at` on, where a block
/// begins. It would take that one: what a writer leaves after its last
/// root has none, whole or not.
fn has_root(file: &mut File, mut at: u64) -> std::io::Result<bool> {
    let len = file.metadata()?.len();
    let mut header = [0; BLOCK_HEADER_LEN];
    loop {
        file.seek(SeekFrom::Start(at))?;
        if !whole(file.read_exact(&mut header))? {
            return Ok(false);
        }
        let Some(header) = BlockHeader::decode(&header) else {
            return Ok(false);
        };
        at += BLOCK_HEADER_LEN as u64;
        if header.body_len > len.saturating_sub(at) {
            return Ok(false);
        }
        if header.kind == BlockKind::Root {
            return Ok(true);
        }
        at += header.body_len;
    }
}

fn has(now: &mut File, file: &same_file::Handle, last: &Last, len: u64) -> std::io::Result<bool> {
    Ok(same_file::Handle::from_file(now.try_clone()?)? == *file
        && now.metadata()?.len() == len
        && last.is_of(now)?
        && !has_root(now, last.end)?)
}
