//! What the bytes of an index are, by the kind of their part:
//! `cargo run --release --example parts -- INDEX [DATA]`.
//!
//! `INDEX` is the file of an index, or a directory that was indexed.
//! For each kind of part the bytes that the segments of the root in
//! use have of it are printed, then every other byte of the file by
//! what it is, so that the lines before `file` add up to it, and then
//! the originals by the last name of their paths and how many bytes
//! of them are of distinct contents. With `DATA` the data of every
//! record that was not taken out are written to that file one after
//! another, as `tools/parts.sh` compresses them.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use aildb::error::{Error, Result};
use aildb::format::segment::PartKind;
use aildb::format::{BLOCK_HEADER_LEN, BlockHeader, BlockKind, HEADER_LEN};
use aildb::index::index_path;
use aildb::store::{Found, Index};
use sha2::{Digest, Sha256};

/// The bytes of a file that are no part of a segment in use, by what
/// they are.
#[derive(Default)]
struct Rest {
    /// The header of the file and those of its blocks.
    headers: u64,
    /// The heads of the segments in use and the zeros of their parts.
    heads: u64,
    /// The root in use, and the roots before it.
    root: u64,
    roots: u64,
    /// The attachments in use, and the zeros after them.
    attached: u64,
    zeros: u64,
    /// What no root names any more.
    segments: u64,
    detached: u64,
}

/// The blocks of the file up to the end of the root in use, each
/// counted once. `parts` is the bytes of the parts in use.
fn rest((found, index): (&Found, &Index), path: &Path, parts: u64) -> Result<Rest> {
    use std::io::{Read, Seek, SeekFrom};
    let failed = |e| Error::io(format!("cannot read {}", path.display()), e);
    let mut file = std::fs::File::open(path).map_err(failed)?;
    let another = || Error::invalid("the file is another than the one that was opened");
    if !found.is(&file) {
        return Err(another());
    }
    // with each in its block the bytes of none are more than those
    for name in index.attachments().keys() {
        index.attachment(name)?;
    }
    let segments: BTreeSet<u64> = index.root().segments.iter().map(|s| s.offset).collect();
    let attachments: BTreeMap<u64, u64> = index
        .attachments()
        .values()
        .map(|a| (a.offset, a.stored))
        .collect();
    let mut rest = Rest {
        headers: HEADER_LEN as u64,
        ..Rest::default()
    };
    let mut at = HEADER_LEN as u64;
    while at < index.end() {
        let mut header = [0u8; BLOCK_HEADER_LEN];
        file.seek(SeekFrom::Start(at)).map_err(failed)?;
        file.read_exact(&mut header).map_err(failed)?;
        let block = BlockHeader::decode(&header).ok_or_else(another)?;
        let body = block.body_len;
        rest.headers += BLOCK_HEADER_LEN as u64;
        match block.kind {
            BlockKind::Root if at == index.root_at() => rest.root += body,
            BlockKind::Root => rest.roots += body,
            BlockKind::Segment if segments.contains(&at) => rest.heads += body,
            BlockKind::Segment => match attachments.get(&at) {
                Some(len) => {
                    rest.attached += len;
                    rest.zeros += body.checked_sub(*len).ok_or_else(another)?;
                }
                None if block.head_len == 0 => rest.detached += body,
                None => rest.segments += body,
            },
        }
        at += BLOCK_HEADER_LEN as u64 + body;
    }
    rest.heads = rest.heads.checked_sub(parts).ok_or_else(another)?;
    Ok(rest)
}

/// What is after the last dot of the last name of `path`.
fn ending(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() => end.to_lowercase(),
        _ => "none".to_string(),
    }
}

/// The originals by their ending, and the bytes of distinct contents.
fn originals(index: &Index) -> Result<()> {
    let mut kinds: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let (mut all, mut distinct) = (0u64, 0u64);
    for (path, a) in index.attachments() {
        let kind = kinds.entry(ending(path)).or_default();
        kind.0 += 1;
        kind.1 += a.len;
        all += a.len;
        let mut sum = Sha256::new();
        if let Some(payload) = index.attachment(path)? {
            let mut pieces = payload.pieces();
            while let Some(piece) = pieces.next_piece()? {
                sum.update(piece);
            }
        }
        if seen.insert(<[u8; 32]>::from(sum.finalize())) {
            distinct += a.len;
        }
    }
    println!(
        "originals {}, bytes {all}, distinct {}, bytes {distinct}",
        index.attachments().len(),
        seen.len()
    );
    for (kind, (files, bytes)) in kinds {
        println!("originals .{kind} {files}, bytes {bytes}");
    }
    Ok(())
}

fn run(index: &Path, data: Option<&Path>) -> Result<()> {
    let path = match index.is_dir() {
        true => index_path(index),
        false => index.to_path_buf(),
    };
    let (found, index) = Found::open(&path)?;
    let kinds = [
        (PartKind::Vectors, "vectors"),
        (PartKind::Records, "records"),
        (PartKind::Data, "data"),
        (PartKind::Integers, "integers"),
        (PartKind::Groups, "groups"),
    ];
    let mut parts = 0u64;
    for (kind, name) in kinds {
        let bytes: u64 = index
            .segments()
            .iter()
            .filter_map(|s| s.head.part(kind))
            .map(|p| p.len)
            .sum();
        parts += bytes;
        println!("{name} {bytes}");
    }
    let file = index.end() + index.tail();
    let rest = rest((&found, &index), &path, parts)?;
    let others = [
        (rest.attached, "attachments"),
        (rest.zeros, "zeros after attachments"),
        (rest.headers, "headers"),
        (rest.heads, "heads of segments"),
        (rest.root, "root"),
        (rest.roots, "roots before it"),
        (rest.segments, "segments not in use"),
        (rest.detached, "attachments not in use"),
        (index.tail(), "tail"),
    ];
    for (bytes, name) in others {
        println!("{name} {bytes}");
    }
    let sum = parts + others.iter().map(|(bytes, _)| bytes).sum::<u64>();
    if sum != file {
        return Err(Error::invalid(format!(
            "the parts are {sum} bytes and the file {file}"
        )));
    }
    println!("file {file}");
    println!(
        "records {}, segments {}",
        index.root().live(),
        index.segments().len()
    );
    originals(&index)?;
    let Some(out) = data else {
        return Ok(());
    };
    let failed = |e| Error::io(format!("cannot write {}", out.display()), e);
    let mut to = std::io::BufWriter::new(std::fs::File::create(out).map_err(failed)?);
    let mut texts = 0u64;
    for s in index.segments() {
        let Some(blobs) = index.data(s)? else {
            continue;
        };
        for (first, count) in s.live_ranges() {
            for i in first..first + count {
                let text = blobs.get(i as usize)?;
                texts += text.len() as u64;
                to.write_all(text).map_err(failed)?;
            }
        }
    }
    to.flush().map_err(failed)?;
    println!("data of the records {texts}");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (index, data) = match &args[..] {
        [index] => (index, None),
        [index, data] => (index, Some(Path::new(data))),
        _ => {
            eprintln!("usage: parts INDEX [DATA]");
            return ExitCode::from(2);
        }
    };
    match run(Path::new(index), data) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("parts: {e}");
            ExitCode::from(e.status() as u8)
        }
    }
}
