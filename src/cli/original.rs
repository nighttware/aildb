//! `aildb original FILE PATH -o OUTPUT`.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;
use sha2::{Digest, Sha256};

use aildb::error::{Error, Result};
use aildb::index::{Original, index_path, original};
use aildb::store::{Index, Payload};

pub fn run(file: &Path, path: &str, output: &Path, out: &mut dyn Write) -> Result<()> {
    let file = match file.is_dir() {
        true => index_path(file),
        false => file.to_path_buf(),
    };
    let index = Index::open(&file)?;
    let bytes = match original(&index, path)? {
        Original::Kept(bytes) => bytes,
        Original::NotKept(why) => {
            return Err(Error::invalid(format!(
                "{} keeps no original of {path}: {why}",
                file.display()
            )));
        }
    };
    // the index is mapped, and a file that is written over it would
    // be read as it is written
    let same = is_index(&file, output).map_err(|e| {
        Error::io(
            format!("cannot tell whether {} is the index", output.display()),
            e,
        )
    })?;
    if same {
        return Err(Error::Usage(format!(
            "{} is the index, and no file to write an original to",
            output.display()
        )));
    }
    // the sum of what is written, which was summed before against what
    // the index says of it
    let mut sum = Sha256::new();
    write(output, &bytes, &mut sum)
        .map_err(|e| Error::io(format!("cannot write {}", output.display()), e))?;
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    // the file has its name from here on, and an error is of the
    // line alone: it says so, and is not the line of a file that was
    // not written. The output is flushed here for the error of a
    // line that was held to be said so too
    let line = json!({
        "path": path,
        "bytes": bytes.len(),
        "sha256": sum,
    });
    writeln!(out, "{line}")
        .and_then(|()| out.flush())
        .map_err(|e| {
            Error::io(
                format!(
                    "{} is written, and the line that says so cannot be printed",
                    output.display()
                ),
                e,
            )
        })
}

/// Whether `output` is the file `index`, under whatever name: the
/// same file of the same volume, as the system says it, and not the
/// same path, since a file has as many paths as it has hard links.
/// How a system says it is the crate `same-file`'s to know. Only a
/// regular file is asked, which is all an index is, so that nothing
/// else is opened to be looked at.
///
/// A path that names no file is not the index. Of a file that is
/// there the answer is the system's or an error, and never a guess:
/// the crate opens the two to ask, and a system that refuses to
/// open one, as a process that has every file open it may have,
/// has not said that they are two.
fn is_index(index: &Path, output: &Path) -> std::io::Result<bool> {
    match std::fs::metadata(output) {
        Ok(m) if m.is_file() => same_file::is_same_file(index, output),
        Ok(_) => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// `bytes` as the file `output`, whole or not at all: they are
/// written to a new file beside it, which takes its name when every
/// byte is written and synced, and is removed if one is not. So a
/// write that fails leaves the file that was there as it was, and
/// none where none was.
///
/// What is there and is no regular file, a pipe or a device, is
/// written where it is: it keeps nothing that a write could spoil,
/// and a file is not to take its place. A symbolic link is followed,
/// as a write to its path would follow it: the new file is beside
/// the file it names, and the link stays. So it is for a link that
/// names a file that is not there, which is made as a new file is,
/// whole or not at all. Where the system does not say what is
/// there, or what a link names, nothing is written.
fn write(output: &Path, bytes: &Payload, sum: &mut Sha256) -> std::io::Result<()> {
    let there = match std::fs::metadata(output) {
        Ok(m) => Some(m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let link = std::fs::symlink_metadata(output).is_ok_and(|m| m.file_type().is_symlink());
    let place = match (&there, link) {
        (Some(m), _) if !m.is_file() => {
            return copy(bytes, &mut std::fs::File::create(output)?, sum);
        }
        (Some(_), true) => output.canonicalize()?,
        (None, true) => named(output)?,
        (_, false) => output.to_path_buf(),
    };
    let dir = match place.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let (temporary, mut file) = temporary(dir)?;
    let written = copy(bytes, &mut file, sum)
        .and_then(|()| {
            // the file that was there gives its mode to the one that
            // takes its place, where the system has one to give: a
            // system that refuses has the mode of a new file
            if let Some(m) = &there {
                let _ = file.set_permissions(m.permissions());
            }
            file.sync_all()
        })
        .and_then(|()| {
            drop(file);
            std::fs::rename(&temporary, &place)
        });
    if written.is_err() {
        // nothing more can be done for a file that is not removed
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// The bytes written to `to` a piece at a time, and summed.
fn copy(bytes: &Payload, to: &mut std::fs::File, sum: &mut Sha256) -> std::io::Result<()> {
    let mut pieces = bytes.pieces();
    loop {
        let piece = pieces
            .next_piece()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        let Some(piece) = piece else {
            return Ok(());
        };
        sum.update(piece);
        to.write_all(piece)?;
    }
}

/// The links that are followed from the one that is named to a file
/// that is not there: as many as Linux follows in one path, and
/// more than any path that is no loop has.
const LINKS: usize = 40;

/// The path of the file that the symbolic link `link` names and that
/// is not there: what the link says, from the directory of the link
/// when it is no path from the root, and so on while that is a link
/// too. The system is not asked for it, since it makes a path
/// canonical only when a file is at its end. What the last link
/// that is followed names is looked at as every path before it, so
/// a file behind `LINKS` links is made, and one link more is
/// refused.
fn named(link: &Path) -> std::io::Result<PathBuf> {
    let mut at = link.to_path_buf();
    let mut followed = 0;
    loop {
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => {
                if followed == LINKS {
                    return Err(std::io::Error::other("too many symbolic links"));
                }
                followed += 1;
                let to = std::fs::read_link(&at)?;
                at = match at.parent() {
                    Some(dir) => dir.join(to),
                    None => to,
                };
            }
            Ok(_) => return Ok(at),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(at),
            Err(e) => return Err(e),
        }
    }
}

/// A new file of `dir` under a name that no file of it has, open to
/// be written: the name has the number of the process, and a number
/// that is counted up while a file of the name is there.
fn temporary(dir: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    let mut n = 0u32;
    loop {
        let path = dir.join(format!(".aildb-original.{}.{n}.tmp", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < u32::MAX => n += 1,
            Err(e) => return Err(e),
        }
    }
}
