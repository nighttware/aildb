//! What it costs and saves to compress the files that an index keeps:
//! `cargo run --release --example originals -- DIRECTORY WORK`.
//!
//! Every file below `DIRECTORY`, but for those of `WORK`, is attached to an index in the
//! directory `WORK`, whose files are written over: of version 1, of
//! version 2, and each of the two compacted. No model is asked, and
//! beside the files each index has the same records with vectors that
//! are generated, by which a search is timed. Printed are the bytes of
//! the files and of each form of them, what other lengths of a frame
//! and other levels of Zstandard would give, and times in
//! milliseconds: of the writing, of opening it, of the look at its files
//! that a run over a directory begins with, of `check`, of every file read and
//! summed, of one file opened, which is to sum it and to read it, of a
//! read of 64 KiB at any place of the largest file, and of a search of
//! the index that was just opened. All are of a file whose pages are in
//! the memory of the system: `check` has read it. `RECORDS` and `TIMES`
//! of the environment are other numbers of records and of times than
//! 5000 and 400.

use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use aildb::error::{Error, Result};
use aildb::format::attachment::Form;
use aildb::format::bytes::put_f32s;
use aildb::format::frames::{Encoder, decode_frame, is_worth};
use aildb::format::record::Record;
use aildb::format::{Header, Measure};
use aildb::search::{Query, search};
use aildb::store::{AttachmentReader, Index, NewSegment, Writer, compact};
use sha2::{Digest, Sha256};

const DIMENSION: usize = 768;

/// The number that the environment has of `name`.
fn number(name: &str, usual: usize) -> usize {
    let given = std::env::var(name).ok().and_then(|n| n.parse().ok());
    given.filter(|n| *n > 0).unwrap_or(usual)
}

/// The records of each index, `RECORDS`.
fn records_wanted() -> usize {
    number("RECORDS", 5000)
}

/// How often each thing is timed, `TIMES`.
fn times_wanted() -> usize {
    number("TIMES", 400)
}

/// Numbers that are the same in each run.
pub struct Numbers(u64);

impl Numbers {
    pub fn new(seed: u64) -> Numbers {
        Numbers(seed)
    }

    /// One of 31 bits.
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    /// One below `n`, which may be the length of any file.
    pub fn below(&mut self, n: u64) -> u64 {
        match n {
            0..=0x8000_0000 => self.next() % n.max(1),
            _ => (self.next() << 62 | self.next() << 31 | self.next()) % n,
        }
    }

    fn vector(&mut self) -> Vec<f32> {
        (0..DIMENSION)
            .map(|_| self.below(2001) as f32 / 1000.0 - 1.0)
            .collect()
    }
}

/// The files below `dir` but for those below `work`, which are written
/// over as they are measured. Both are as `canonicalize` gives them.
fn files(dir: &Path, work: &Path, all: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if dir == work {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files(&entry.path(), work, all)?;
        } else if kind.is_file() {
            all.push(entry.path());
        }
    }
    Ok(())
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// The middle one and the one that 95 of 100 are not above.
fn middle(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    let at = |share: f64| all[((all.len() as f64 * share) as usize).min(all.len() - 1)];
    format!("median {:.3} p95 {:.3}", at(0.5), at(0.95))
}

fn write(path: &Path, header: Header, all: &[PathBuf], base: &Path) -> Result<()> {
    let mut w = Writer::create(path, header)?;
    let mut numbers = Numbers(1);
    let mut vectors = Vec::new();
    let mut records = Vec::new();
    for i in 0..records_wanted() {
        put_f32s(&mut vectors, &numbers.vector());
        records.push(Record::new(format!("r{i}")));
    }
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &records,
        data: None,
        integers: true,
        groups: None,
    })?;
    for file in all {
        let failed = |e| Error::io(format!("cannot read {}", file.display()), e);
        let mut from = std::fs::File::open(file).map_err(failed)?;
        let len = from.metadata().map_err(failed)?.len();
        let name = file.strip_prefix(base).unwrap_or(file).to_string_lossy();
        w.attach(&name, len, &mut from)?;
    }
    w.publish().map(|_| ())
}

fn sum(index: &Index, name: &str) -> Result<u64> {
    let mut sum = Sha256::new();
    let mut crc = crc32fast::Hasher::new();
    let mut len = 0;
    if let Some(payload) = index.attachment(name)? {
        let mut pieces = payload.pieces();
        while let Some(piece) = pieces.next_piece()? {
            sum.update(piece);
            crc.update(piece);
            len += piece.len() as u64;
        }
    }
    std::hint::black_box((sum.finalize(), crc.finalize()));
    Ok(len)
}

/// The lines of one index.
fn measured(what: &str, path: &Path) -> Result<()> {
    let failed = |e| Error::io("cannot read an original", e);
    let begun = Instant::now();
    let index = Index::open(path)?;
    let opened = ms(begun);
    let begun = Instant::now();
    let damaged = index.damaged().len();
    println!(
        "{what}: opened in {opened:.3}, the blocks and tables of its files looked at in {:.3}",
        ms(begun)
    );
    if damaged > 0 {
        return Err(Error::invalid("the index has a file that is damaged"));
    }
    let begun = Instant::now();
    let report = index.verify()?;
    let checked = ms(begun);
    let bytes = report.stored;
    println!("{what}: file {}, stored {bytes}", report.bytes);
    println!("{what}: check {checked:.1}");
    let names: Vec<&String> = index.attachments().keys().collect();
    let begun = Instant::now();
    for name in &names {
        sum(&index, name)?;
    }
    println!("{what}: every file {:.1}", ms(begun));

    let mut numbers = Numbers(2);
    let mut times = Vec::new();
    for _ in 0..times_wanted() {
        let name = names[numbers.below(names.len() as u64) as usize];
        let begun = Instant::now();
        sum(&index, name)?;
        if let Some(payload) = index.attachment(name)? {
            let bytes = payload.bytes()?;
            std::hint::black_box(bytes.iter().map(|b| u64::from(*b)).sum::<u64>());
        }
        times.push(ms(begun));
    }
    println!("{what}: a file opened, {}", middle(times));

    if let Some((name, a)) = index.attachments().iter().max_by_key(|(_, a)| a.len) {
        let form = match a.form {
            Form::Raw => "as it is",
            Form::Frames => "in frames",
        };
        let Some(mut reader) = AttachmentReader::new(&index, name)? else {
            return Ok(());
        };
        let mut part = vec![0; a.len.min(1 << 16) as usize];
        let mut times = Vec::new();
        for _ in 0..times_wanted() {
            let at = numbers.below(a.len - part.len() as u64 + 1);
            let begun = Instant::now();
            reader.seek(SeekFrom::Start(at)).map_err(failed)?;
            let mut got = 0;
            while got < part.len() {
                match reader.read(&mut part[got..]).map_err(failed)? {
                    0 => break,
                    n => got += n,
                }
            }
            times.push(ms(begun));
        }
        println!(
            "{what}: a read of {} bytes of {}, {form}, {}",
            part.len(),
            a.len,
            middle(times)
        );
    }
    drop(index);

    let mut times = Vec::new();
    for _ in 0..times_wanted() {
        let vector = numbers.vector();
        let begun = Instant::now();
        let index = Index::open(path)?;
        let hits = search(
            &index,
            &Query {
                vector: &vector,
                limit: 10,
                filters: &[],
                integers: true,
                probes: None,
                recall: None,
                threads: 1,
            },
        )?;
        std::hint::black_box(hits);
        times.push(ms(begun));
    }
    println!("{what}: opened and searched, {}", middle(times));
    Ok(())
}

/// What the frames of one length and one level would be.
fn tried(all: &[PathBuf], frame: u64, level: i32) -> Result<()> {
    let failed = |e| Error::io("cannot compress a file", e);
    let mut encoder = Encoder::at(level).map_err(failed)?;
    let (mut best, mut frames_of) = (0u64, Vec::new());
    let (mut encoding, mut decoding, mut decoded) = (0.0, 0.0, 0u64);
    for file in all {
        let bytes = std::fs::read(file).map_err(failed)?;
        let begun = Instant::now();
        frames_of.clear();
        for part in bytes.chunks(frame as usize) {
            frames_of.push((part.len(), encoder.encode(part).map_err(failed)?));
        }
        encoding += ms(begun);
        let sum: u64 = frames_of.iter().map(|f| f.1.len() as u64).sum();
        let (count, len) = (frames_of.len() as u64, bytes.len() as u64);
        if !is_worth(count, sum, len) {
            best += len;
            continue;
        }
        best += sum + 8 + 8 * count;
        let mut out = Vec::new();
        let begun = Instant::now();
        for (len, one) in &frames_of {
            decode_frame(one, *len, &mut out)?;
        }
        decoding += ms(begun);
        decoded += len;
    }
    let speed = decoded as f64 / 1e6 / (decoding / 1000.0).max(1e-9);
    println!(
        "frames of {frame}, level {level}: stored {best}, compressed in {encoding:.0}, decoded at {speed:.0} MB/s"
    );
    Ok(())
}

fn run(dir: &Path, work: &Path) -> Result<()> {
    let failed = |e| Error::io(format!("cannot read {}", dir.display()), e);
    std::fs::create_dir_all(work).map_err(failed)?;
    let (dir, work) = (
        &dir.canonicalize().map_err(failed)?,
        &work.canonicalize().map_err(failed)?,
    );
    if dir.starts_with(work) {
        return Err(Error::Usage(
            "the directory is in the one that is written over".into(),
        ));
    }
    let mut all = Vec::new();
    files(dir, work, &mut all).map_err(failed)?;
    all.sort();
    if all.is_empty() {
        return Err(Error::Usage("the directory has no file".into()));
    }
    let (mut bytes, mut distinct, mut seen) = (0u64, 0u64, BTreeSet::new());
    for file in &all {
        let b = std::fs::read(file).map_err(failed)?;
        bytes += b.len() as u64;
        if seen.insert(<[u8; 32]>::from(Sha256::digest(&b))) {
            distinct += b.len() as u64;
        }
    }
    println!("files {}, bytes {bytes}", all.len());
    println!("distinct {}, bytes {distinct}", seen.len());
    let header = Header::new(DIMENSION as u32, Measure::L2)?;
    for (name, header) in [("version 1", header), ("version 2", header.compressed())] {
        let path = work.join(name.replace(' ', "-"));
        let begun = Instant::now();
        write(&path, header, &all, dir)?;
        println!("{name}: written in {:.1}", ms(begun));
        measured(name, &path)?;
        let begun = Instant::now();
        compact(&path)?;
        let what = format!("{name} compacted");
        println!("{what}: written in {:.1}", ms(begun));
        measured(&what, &path)?;
    }
    for frame in [1 << 18, 1 << 20, 1 << 22] {
        for level in [1, 3, 9] {
            tried(&all, frame, level)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, work] = &args[..] else {
        eprintln!("usage: originals DIRECTORY WORK");
        return ExitCode::from(2);
    };
    match run(Path::new(dir), Path::new(work)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("originals: {e}");
            ExitCode::from(e.status() as u8)
        }
    }
}
