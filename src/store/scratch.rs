//! Files beside an index that hold, while it is written, what a writer
//! would otherwise hold in memory for each record: they are written
//! once, mapped, and gone when they are let go, also when the process
//! is killed (`docs/durability.md`, "A new file").

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use memmap2::{Mmap, MmapMut};

use super::writer::{beside, exclusive};
use crate::error::{Error, Result};

/// A file that the system removes when this is dropped, or when the
/// process ends however it ends.
pub struct Scratch {
    path: PathBuf,
    file: File,
}

impl Scratch {
    /// A file `<at>.<tag>.<process>.<number>` that was not there.
    pub fn create(at: &Path, tag: &str) -> Result<Scratch> {
        let base = beside(at, &format!(".{tag}"));
        let mut how = OpenOptions::new();
        how.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // GENERIC_READ, GENERIC_WRITE and DELETE, and
            // FILE_FLAG_DELETE_ON_CLOSE, which needs the last of them
            how.access_mode(0xC001_0000).custom_flags(0x0400_0000);
        }
        let (path, file) = exclusive(&base, &mut how)?;
        // the file has no name from here on, and its bytes are there
        // for as long as it is open or mapped
        #[cfg(unix)]
        std::fs::remove_file(&path)
            .map_err(|e| Error::io(format!("cannot remove {}", path.display()), e))?;
        Ok(Scratch { path, file })
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    pub fn error(&self, e: std::io::Error) -> Error {
        Error::io(format!("cannot write {}", self.path.display()), e)
    }

    /// What was written to the file, mapped to be read. The file is
    /// gone when the bytes are dropped.
    pub fn read(self) -> Result<Bytes> {
        let len = self.file.metadata().map_err(|e| self.error(e))?.len();
        if len == 0 {
            return Ok(Bytes {
                map: None,
                _file: self,
            });
        }
        // SAFETY: the file is this writer's own, made by `create` under
        // the lock of the index, and nothing writes to it after this:
        // the mapping is read-only. A program of other authors that
        // changes the file can make the index other than what was
        // checked, which `check` then says of it.
        let map = unsafe { Mmap::map(&self.file) }
            .map_err(|e| Error::io(format!("cannot map {}", self.path.display()), e))?;
        Ok(Bytes {
            map: Some(map),
            _file: self,
        })
    }

    /// The file as `len` numbers of 32 bits, all 0, that are read and
    /// written where it is mapped.
    pub fn numbers(self, len: usize) -> Result<Numbers> {
        if len == 0 {
            return Ok(Numbers::Held(Vec::new()));
        }
        self.file
            .set_len(len as u64 * 4)
            .map_err(|e| self.error(e))?;
        // SAFETY: as in `read`; the mapping is shared so that its pages
        // are those of the file and no memory of this process, and
        // nothing else has the file open.
        let map = unsafe { MmapMut::map_mut(&self.file) }
            .map_err(|e| Error::io(format!("cannot map {}", self.path.display()), e))?;
        Ok(Numbers::Mapped(map, self))
    }
}

/// The bytes of a scratch file. The mapping is declared before the
/// file, so it is let go before the file is removed.
pub struct Bytes {
    map: Option<Mmap>,
    _file: Scratch,
}

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match &self.map {
            Some(m) => m,
            None => &[],
        }
    }
}

/// Numbers of 32 bits, one for each record of a segment: in memory, or
/// in a scratch file that is mapped.
pub enum Numbers {
    Held(Vec<u32>),
    Mapped(MmapMut, Scratch),
}

impl Numbers {
    /// `len` numbers, all 0: in a scratch file if `beside`
    /// names one, in memory otherwise.
    pub fn new(len: usize, beside: Option<&Path>, tag: &str) -> Result<Numbers> {
        match beside {
            Some(path) => Scratch::create(path, tag)?.numbers(len),
            None => Ok(Numbers::Held(vec![0; len])),
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Numbers::Held(v) => v.len(),
            Numbers::Mapped(m, _) => m.len() / 4,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The number `i`, which is below `len`.
    pub fn get(&self, i: usize) -> u32 {
        match self {
            Numbers::Held(v) => v[i],
            Numbers::Mapped(m, _) => crate::format::bytes::u32_at(m, i * 4),
        }
    }

    pub fn set(&mut self, i: usize, value: u32) {
        match self {
            Numbers::Held(v) => v[i] = value,
            Numbers::Mapped(m, _) => m[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes()),
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }

    pub fn to_vec(&self) -> Vec<u32> {
        self.iter().collect()
    }

    /// The numbers as bytes, four each with the low byte first, to be
    /// written by several threads, each its own part.
    pub fn fill(&mut self, each: impl Fn(usize) -> u32 + Sync) {
        use rayon::prelude::*;
        match self {
            Numbers::Held(v) => v.par_iter_mut().enumerate().for_each(|(i, x)| *x = each(i)),
            Numbers::Mapped(m, _) => m
                .par_chunks_exact_mut(4)
                .enumerate()
                .for_each(|(i, b)| b.copy_from_slice(&each(i).to_le_bytes())),
        }
    }
}
