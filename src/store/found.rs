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
    pub(super) fn of(file: &File, last: &Last) -> std::io::Result<Found> {
        Ok(Found {
            file: same_file::Handle::from_file(file.try_clone()?)?,
            last: last.clone(),
            len: file.metadata()?.len(),
        })
    }

    /// Whether it is what has the name `path` now, with nothing more.
    pub fn is_at(&self, path: &Path) -> bool {
        has(path, &self.file, &self.last, Some(self.len)).unwrap_or(false)
    }

    /// Whether it is `file`.
    pub(super) fn is(&self, file: &File) -> bool {
        let file = file.try_clone().and_then(same_file::Handle::from_file);
        file.is_ok_and(|file| file == self.file)
    }
}

/// Whether what has the name `path` is the file of a writer, with the
/// root `last` in it, whatever the writer wrote after that.
pub(super) fn is_there(path: &Path, file: &File, last: &Last) -> bool {
    let file = file.try_clone().and_then(same_file::Handle::from_file);
    file.and_then(|file| has(path, &file, last, None))
        .unwrap_or(false)
}

fn has(
    path: &Path,
    file: &same_file::Handle,
    last: &Last,
    len: Option<u64>,
) -> std::io::Result<bool> {
    let mut now = File::open(path)?;
    Ok(same_file::Handle::from_file(now.try_clone()?)? == *file
        && len.is_none_or(|len| now.metadata().is_ok_and(|m| m.len() == len))
        && last.is_of(&mut now)?)
}
