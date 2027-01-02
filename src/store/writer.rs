//! The one writer of a file: it holds the lock, appends segments and
//! publishes them with a root (`docs/durability.md`).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::compressed::compress;
use super::found::{Block, Found, Last, is_there, may_write};
use super::identity::Identity;
use super::scratch::Numbers;
use crate::error::{Error, Result};
use crate::format::attachment::{self, Attachment, Form};
use crate::format::bytes::pad8;
use crate::format::frames::Encoder;
use crate::format::record::{Record, encode};
use crate::format::root::{Root, SegmentRef};
use crate::format::rows::Rows;
use crate::format::segment::{PartKind, SegmentHead};
use crate::format::{Header, MAX_RECORDS, VERSION};
use crate::search::int8::{PIECE, head, steps};

/// `path` with `suffix` after its last name.
pub fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

/// How the name of a file begins that a writer makes beside an index.
/// It is not the name of the index with more after it, which a system
/// may find too long.
const NEW: &str = ".aildb-new";

/// Whether `name` is one that a writer gives to such a file.
pub fn names_new(name: &str) -> bool {
    let number = |n: &str| n.parse::<u32>().is_ok_and(|v| v.to_string() == n);
    name.strip_prefix(NEW)
        .and_then(|rest| rest.strip_prefix('.')?.split_once('.'))
        .is_some_and(|(process, n)| number(process) && number(n))
}

/// A file `.aildb-new.<process>.<number>` in the directory of `index`
/// that was not there, made with `how`: what has a name already is
/// another's, and is not opened. The name is never that of the index,
/// in letters of either case.
pub(super) fn exclusive(index: &Path, how: &mut OpenOptions) -> Result<(PathBuf, String, File)> {
    let mut n = 0u32;
    loop {
        let name = format!("{NEW}.{}.{n}", std::process::id());
        let path = index.with_file_name(&name);
        if index
            .file_name()
            .is_some_and(|i| i.eq_ignore_ascii_case(&name))
        {
            n += 1;
            continue;
        }
        match how.create_new(true).open(&path) {
            Ok(file) => return Ok((path, name, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(Error::io(format!("cannot create {}", path.display()), e)),
        }
    }
}

/// The lock of the writers of an index, held until it is dropped. The
/// file says what new file its holder writes, so that the next one
/// removes what a writer that was killed left, and nothing else.
pub struct Lock(File);

/// What a lock file says.
enum Said {
    Nothing,
    /// The name of the new file, and which file it is.
    Writes(String, Identity),
    /// It is the file of someone else, and is never written.
    Other,
}

impl Lock {
    fn says(&mut self) -> Said {
        let mut text = String::new();
        let read = self.0.seek(SeekFrom::Start(0)).and_then(|_| {
            // more than any line of a writer has
            (&self.0).take(1024).read_to_string(&mut text)
        });
        if read.is_err() {
            return Said::Other;
        }
        if text.is_empty() {
            return Said::Nothing;
        }
        let parts = || {
            let (name, file) = text.strip_prefix("aildb writes ")?.split_once(' ')?;
            let file = Identity::parse(file.strip_suffix('\n')?)?;
            // the whole of it is what a writer writes, to the letter
            (names_new(name) && line(name, &file) == text).then(|| (name.to_string(), file))
        };
        parts().map_or(Said::Other, |(name, file)| Said::Writes(name, file))
    }

    /// Has the lock file say that the new file is `name`, or that there
    /// is none. Where it cannot be written, or the system does not say
    /// which file the new one is, what a killed writer leaves stays.
    fn say(&mut self, new: Option<(&str, &File)>) {
        if matches!(self.says(), Said::Other) {
            return;
        }
        let _ = self.0.set_len(0);
        if let Some((name, file)) = new
            && let Some(file) = Identity::of(file)
        {
            let _ = self.0.seek(SeekFrom::Start(0));
            let _ = self.0.write_all(line(name, &file).as_bytes());
        }
    }

    /// Removes the new file of a writer of `index` that was killed,
    /// unless another has its name by now.
    fn clear(&mut self, index: &Path) {
        if let Said::Writes(name, file) = self.says() {
            let left = index.with_file_name(name);
            if Identity::at(&left) == Some(file) {
                let _ = std::fs::remove_file(left);
            }
            self.say(None);
        }
    }
}

fn line(name: &str, file: &Identity) -> String {
    format!("aildb writes {name} {}\n", file.as_str())
}

impl Drop for Lock {
    fn drop(&mut self) {
        // given back, and not only left to the closing of the file: a
        // process that this one starts on another thread has the file
        // too between its fork and its exec, and the system keeps the
        // lock of a file for as long as any process has it open
        let _ = self.0.unlock();
    }
}

/// The lock of the writers of `path`: the file `<path>.lock`, which is
/// made if it is not there and is left where it is. It is held until it
/// is dropped.
pub fn lock(path: &Path) -> Result<Lock> {
    let name = beside(path, ".lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&name)
        .map_err(|e| Error::io(format!("cannot open {}", name.display()), e))?;
    match file.try_lock() {
        Ok(()) => {
            let mut lock = Lock(file);
            lock.clear(path);
            Ok(lock)
        }
        Err(TryLockError::WouldBlock) => Err(Error::Busy(format!(
            "another process is writing {}",
            path.display()
        ))),
        Err(TryLockError::Error(e)) => Err(Error::io(format!("cannot lock {}", name.display()), e)),
    }
}

/// The records of a segment that is to be written.
pub struct NewSegment<'a> {
    /// The elements of the vectors, 4 bytes each, in the order of the
    /// records, as runs of bytes that follow each other; each run is
    /// whole vectors. A writer copies none of them.
    pub vectors: &'a [&'a [u8]],
    pub records: &'a [Record],
    /// The data of each record, if they are kept.
    pub data: Option<&'a [&'a [u8]]>,
    /// Whether the vectors are written as integers of 8 bits too.
    pub integers: bool,
    /// The groups part, if the records are in the order of groups
    /// (`search::groups::arrange`).
    pub groups: Option<&'a [u8]>,
}

/// What takes the bytes of a part, piece by piece.
pub type Sink<'s> = dyn FnMut(&[u8]) -> Result<()> + 's;

/// The bytes of a part of a segment, given piece by piece so that the
/// part is never in memory whole. A writer asks for them more than
/// once, and every time they are the same bytes.
pub trait Part {
    fn feed(&self, to: &mut Sink) -> Result<()>;
}

/// Runs of bytes that follow each other.
pub struct Runs<'a>(pub &'a [&'a [u8]]);

impl Part for Runs<'_> {
    fn feed(&self, to: &mut Sink) -> Result<()> {
        self.0.iter().try_for_each(|r| to(r))
    }
}

/// The rows `order` names, in that order.
pub struct Ordered<'a> {
    pub rows: &'a Rows<'a>,
    pub order: &'a Numbers,
}

impl Part for Ordered<'_> {
    fn feed(&self, to: &mut Sink) -> Result<()> {
        self.order
            .iter()
            .try_for_each(|i| to(self.rows.row(i as usize)))
    }
}

/// A part of offsets and bytes, one run of bytes for each record: the
/// data part, and after the keys the records part
/// (`format::record::encode_blobs`).
pub struct Items<'a> {
    /// What the part has before its offsets.
    pub before: &'a [u8],
    /// Gives the bytes of each record to what it is called with, in
    /// the order of the records.
    pub each: &'a dyn Fn(&mut Sink) -> Result<()>,
}

impl Part for Items<'_> {
    fn feed(&self, to: &mut Sink) -> Result<()> {
        to(self.before)?;
        // where each ends, and then the bytes
        let mut ends = Vec::with_capacity(PIECE);
        let mut end = 0u64;
        ends.extend_from_slice(&end.to_le_bytes());
        (self.each)(&mut |item| {
            end += item.len() as u64;
            ends.extend_from_slice(&end.to_le_bytes());
            if ends.len() >= PIECE {
                to(&ends)?;
                ends.clear();
            }
            Ok(())
        })?;
        to(&ends)?;
        (self.each)(to)
    }
}

/// The integers part of the vectors that `vectors` gives, with its
/// scale.
struct Integers<'a> {
    scale: f32,
    vectors: &'a dyn Part,
}

impl Part for Integers<'_> {
    fn feed(&self, to: &mut Sink) -> Result<()> {
        to(&head(self.scale))?;
        let mut some = Vec::with_capacity(PIECE / 4);
        self.vectors.feed(&mut |run| {
            for piece in run.chunks(PIECE) {
                some.clear();
                steps(self.scale, piece, &mut some);
                to(&some)?;
            }
            Ok(())
        })
    }
}

/// A segment that is to be written, as its parts. Its records are not
/// checked: `add` checks those it is given, and `build` and a
/// compaction give what they checked.
pub struct Parts<'a> {
    pub records: u64,
    /// The elements of the vectors, 4 bytes each, in the order of the
    /// records; every piece is whole elements.
    pub vectors: &'a dyn Part,
    /// The records part (`docs/format.md`, "Records").
    pub fields: &'a dyn Part,
    /// The data part, if the data are kept.
    pub data: Option<&'a dyn Part>,
    pub integers: bool,
    pub groups: Option<&'a [u8]>,
}

/// A place of a writer to go back to: the segments it had added and
/// the end of what it had written.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    /// The writer it was taken of, and its number among the marks of
    /// that one: it is a place of that writer until its next
    /// publication and until the writer goes back to before it, and
    /// of no other.
    writer: u64,
    serial: u64,
    segments: usize,
    end: u64,
    /// How many attachments the writer had put or taken away since
    /// its last publication.
    attached: usize,
}

/// Some of the bytes that `name` is to keep, as `Read::read` gives
/// them.
pub(super) fn some_of(name: &str, from: &mut dyn Read, to: &mut [u8]) -> Result<usize> {
    loop {
        match from.read(to) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            got => {
                return got
                    .map_err(|e| Error::io(format!("cannot read what {name:?} is to keep"), e));
            }
        }
    }
}

/// What is said of an attachment whose bytes ended too early.
pub(super) fn ended(name: &str, left: u64, len: u64) -> Error {
    Error::invalid(format!(
        "what {name:?} is to keep ended {left} bytes before its {len}"
    ))
}

/// The writers of this process, counted: each has a number that no
/// other has.
static WRITERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_writer() -> u64 {
    WRITERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What a new file expects to find by the name it is to have. The lock
/// keeps other writers out, and not a program that copies or moves a
/// file there.
pub enum Expected {
    /// Whatever is there is replaced, as `build` is told to.
    Anything,
    Nothing,
    /// The index that was read, which the new one is made of.
    This(Found),
}

/// What is said where another program changed what has the name `path`,
/// and what became of this writer's work.
fn changed(path: &Path, so: &str) -> Error {
    Error::Busy(format!(
        "another program wrote or moved {} meanwhile: {so}",
        path.display()
    ))
}

pub struct Writer {
    path: PathBuf,
    /// Where the bytes go: the file itself, or for a new file the one
    /// that takes its name when it is published.
    target: PathBuf,
    file: File,
    new: bool,
    expected: Expected,
    /// The root in use as the file has it; none for a file that is new.
    last: Option<Last>,
    /// What was added since that root, for an append to find it in the
    /// file before it is named. A new file has a name of its own until
    /// it is published, and is not read again.
    added: Vec<Block>,
    /// How long the file is by what the writer did; none after a write
    /// that failed.
    extent: Option<u64>,
    header: Header,
    root: Root,
    end: u64,
    /// Whether a segment was written since the last sync.
    unsynced: bool,
    /// Whether the file may have bytes after `end`, of a write that
    /// was not whole or of segments that were taken back.
    torn: bool,
    /// Its number among the writers of the process, the marks it
    /// gave, and those of them that are still places of it, in the
    /// order they were taken.
    number: u64,
    serials: u64,
    marks: Vec<u64>,
    /// The attachments as the next publication is to name them, and
    /// what each that was put or taken away since the last one was
    /// before, in the order it was done, for `back_to`.
    attachments: BTreeMap<String, Attachment>,
    undo: Vec<(String, Option<Attachment>)>,
    /// What compresses the attachments, once one was to be compressed.
    encoder: Option<Encoder>,
    /// The lock, which is there until the writer gives it on.
    lock: Option<Lock>,
}

impl Writer {
    /// A writer of a new file at `path`, which replaces what is there
    /// when it is published. Until then `path` is as it was.
    pub fn create(path: &Path, header: Header) -> Result<Writer> {
        Writer::create_held(path, header, lock(path)?)
    }

    /// `create`, for whoever took the lock of `path` already, with
    /// `lock`, to write files of its own beside the index before the
    /// header was known.
    pub fn create_held(path: &Path, header: Header, mut lock: Lock) -> Result<Writer> {
        // its members are anyone's to set: what no reader takes is not
        // written in the place of an index
        let bytes = header.encode();
        Header::decode(&bytes)?;
        let (target, name, file) = exclusive(path, OpenOptions::new().read(true).write(true))?;
        lock.say(Some((&name, &file)));
        // dropped, it takes the file away
        let mut writer = Writer {
            path: path.to_path_buf(),
            target,
            file,
            new: true,
            expected: Expected::Anything,
            last: None,
            added: Vec::new(),
            extent: None,
            header,
            root: Root::default(),
            end: bytes.len() as u64,
            unsynced: true,
            number: next_writer(),
            torn: false,
            serials: 0,
            marks: Vec::new(),
            attachments: BTreeMap::new(),
            undo: Vec::new(),
            encoder: None,
            lock: Some(lock),
        };
        let written = writer.file.write_all(&bytes);
        written.map_err(|e| writer.write_error(e))?;
        Ok(writer)
    }

    /// A writer that appends to the file at `path`. What the file has
    /// after its root in use, which a writer that was interrupted left,
    /// is taken away. An attachment that the root names where the
    /// file has none is not one of the writer, and its next root
    /// does not name it: a compaction by an aildb before 0.4.0, which
    /// knows no attachment, leaves the section that names them and
    /// none of their blocks.
    pub fn append(path: &Path) -> Result<Writer> {
        Writer::append_held(path, lock(path)?)
    }

    /// `append`, for whoever took the lock of `path` already, with
    /// `lock`, to read the file before it chose to append to it.
    pub fn append_held(path: &Path, lock: Lock) -> Result<Writer> {
        Writer::append_to(path, lock, None)
    }

    /// `append_held`, to the index that was `read`: where another
    /// program changed it since, it is `Error::Busy` and nothing of it
    /// is changed.
    pub fn append_read(path: &Path, lock: Lock, read: &Found) -> Result<Writer> {
        Writer::append_to(path, lock, Some(read))
    }

    fn append_to(path: &Path, lock: Lock, read: Option<&Found>) -> Result<Writer> {
        let name = path.display();
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| Error::io(format!("cannot open {name} to write"), e))?;
        let (last, header, root, end, tail, attachments) = {
            let (found, index) = Found::open(path)?;
            if !found.is(&file) || read.is_some_and(|read| *read != found) {
                return Err(changed(path, "it is left as it is"));
            }
            (
                found.into_last(),
                index.header(),
                index.root().clone(),
                index.end(),
                index.tail(),
                index
                    .attachments()
                    .iter()
                    .filter(|(_, a)| index.has(a))
                    .map(|(name, a)| (name.clone(), *a))
                    .collect::<BTreeMap<String, Attachment>>(),
            )
        };
        let mut extent = end;
        if tail > 0 && (crate::hook::fails("cut") || file.set_len(end).is_err()) {
            extent += tail;
            // Windows does not cut a file that a reader has mapped:
            // zeros, which are no block, are written in the place of
            // what is not cut
            file.seek(SeekFrom::Start(end))
                .and_then(|_| std::io::copy(&mut std::io::repeat(0).take(tail), &mut file))
                .and_then(|_| file.sync_data())
                .map_err(|e| Error::io(format!("cannot clear the end of {name}"), e))?;
        }
        file.seek(SeekFrom::Start(end))
            .map_err(|e| Error::io(format!("cannot write {name}"), e))?;
        Ok(Writer {
            path: path.to_path_buf(),
            target: path.to_path_buf(),
            file,
            new: false,
            expected: Expected::Anything,
            last: Some(last),
            added: Vec::new(),
            extent: Some(extent),
            header,
            root,
            end,
            unsynced: false,
            number: next_writer(),
            torn: false,
            serials: 0,
            marks: Vec::new(),
            attachments,
            undo: Vec::new(),
            encoder: None,
            lock: Some(lock),
        })
    }

    /// The writer ended and its lock given on, for whoever writes
    /// the file next with no other writer in between, as a compaction
    /// of what this one published does. What was added and not
    /// published is left, as when a writer is dropped. With it is
    /// which index the writer left, if it published one.
    pub(super) fn into_lock(mut self) -> Result<(PathBuf, Lock, Option<Found>)> {
        let found = match &self.last {
            Some(last) => Some(
                Found::of(&self.file, last, self.length()?)
                    .map_err(|e| Error::io(format!("cannot read {}", self.path.display()), e))?,
            ),
            None => None,
        };
        // the lock is there from the making of a writer until this
        // function, which takes the writer itself
        let lock = self.lock.take().expect("a writer has its lock");
        Ok((self.path.clone(), lock, found))
    }

    pub fn header(&self) -> Header {
        self.header
    }

    /// The root as the next publication is to write it, but for its
    /// sequence.
    pub fn root(&self) -> &Root {
        &self.root
    }

    /// The sections of the next root. The one of the attachments is
    /// written by `publish` from what the writer has of them,
    /// whatever is put under its name here.
    pub fn sections(&mut self) -> &mut BTreeMap<String, Vec<u8>> {
        &mut self.root.sections
    }

    fn write_error(&self, e: std::io::Error) -> Error {
        Error::io(format!("cannot write {}", self.target.display()), e)
    }

    /// A segment appended to the file. It is of the index once
    /// `publish` has written a root.
    pub fn add(&mut self, s: &NewSegment) -> Result<()> {
        let n = s.records.len() as u64;
        if n == 0 {
            return Err(Error::invalid("a segment of no records cannot be written"));
        }
        let width = self.header.dimension as usize * 4;
        let bytes: u64 = s.vectors.iter().map(|r| r.len() as u64).sum();
        if bytes != n * width as u64 || s.vectors.iter().any(|r| r.len() % width != 0) {
            return Err(Error::invalid(format!(
                "{bytes} bytes of vectors are not {n} vectors of the dimension {}",
                self.header.dimension
            )));
        }
        if s.data.is_some_and(|d| d.len() as u64 != n) {
            return Err(Error::invalid(
                "the data are not one run of bytes for each record",
            ));
        }
        for r in s.records {
            r.validate()?;
        }
        let fields = encode(s.records)?;
        let fields = [&fields[..]];
        let each = |to: &mut Sink| s.data.unwrap_or(&[]).iter().try_for_each(|i| to(i));
        let data = Items {
            before: &[],
            each: &each,
        };
        self.add_parts(&Parts {
            records: n,
            vectors: &Runs(s.vectors),
            fields: &Runs(&fields),
            data: s.data.map(|_| &data as &dyn Part),
            integers: s.integers,
            groups: s.groups,
        })
    }

    /// `add`, for a segment whose parts are given piece by piece: the
    /// writer holds none of them.
    pub fn add_parts(&mut self, s: &Parts) -> Result<()> {
        let n = s.records;
        if n == 0 {
            return Err(Error::invalid("a segment of no records cannot be written"));
        }
        if self.root.live().saturating_add(n) > MAX_RECORDS {
            return Err(Error::invalid("an index has more than 2^40 records"));
        }
        // each part is made twice, once for its length and its sum,
        // which the head before the parts has, and once into the file:
        // nothing that was written is written over
        let sum = |part: &dyn Part, each: &mut dyn FnMut(&[u8])| -> Result<(u64, u32)> {
            let mut hasher = crc32fast::Hasher::new();
            let mut len = 0u64;
            part.feed(&mut |b| {
                hasher.update(b);
                len += b.len() as u64;
                each(b);
                Ok(())
            })?;
            Ok((len, hasher.finalize()))
        };
        // the scale of the integers is found as the vectors are summed
        let (mut scale, mut whole) = (0f32, true);
        let (len, crc) = sum(s.vectors, &mut |b| {
            let (elements, rest) = b.as_chunks::<4>();
            whole &= rest.is_empty();
            if s.integers {
                for e in elements {
                    scale = scale.max(f32::from_le_bytes(*e).abs());
                }
            }
        })?;
        if !whole || len != n * self.header.dimension as u64 * 4 {
            return Err(Error::invalid(format!(
                "{len} bytes of vectors are not {n} vectors of the dimension {}",
                self.header.dimension
            )));
        }
        let integers = Integers {
            scale: if scale == 0.0 { 1.0 } else { scale },
            vectors: s.vectors,
        };
        let groups = s.groups.map(|g| [g]);
        let groups = groups.as_ref().map(|g| Runs(g));
        let mut parts: Vec<(PartKind, &dyn Part)> = vec![
            (PartKind::Vectors, s.vectors),
            (PartKind::Records, s.fields),
        ];
        if let Some(d) = s.data {
            parts.push((PartKind::Data, d));
        }
        if s.integers {
            parts.push((PartKind::Integers, &integers));
        }
        if let (Some(g), Some(part)) = (s.groups, &groups) {
            crate::search::groups::Groups::open(g, n, self.header.dimension as usize)?;
            parts.push((PartKind::Groups, part));
        }
        let mut sums: Vec<(PartKind, u64, u32)> = vec![(PartKind::Vectors, len, crc)];
        for (kind, part) in &parts[1..] {
            let (len, crc) = sum(*part, &mut |_| {})?;
            sums.push((*kind, len, crc));
        }
        let (block, head) = SegmentHead::layout(n, &sums);
        // until the segment is whole, what is written of it is bytes
        // after the end of what the writer has
        self.at_end()?;
        let extent = self.extent.take();
        self.torn = true;
        let zeros = [0u8; 8];
        let failed = |e| self.write_error(e);
        let mut out = BufWriter::with_capacity(1 << 20, &self.file);
        out.write_all(&block.encode()).map_err(failed)?;
        out.write_all(&head).map_err(failed)?;
        for ((_, part), (_, len, _)) in parts.iter().zip(&sums) {
            let mut written = 0u64;
            part.feed(&mut |b| {
                written += b.len() as u64;
                out.write_all(b).map_err(failed)
            })?;
            if written != *len {
                return Err(Error::invalid(
                    "a part of a segment was not the same bytes when it was written",
                ));
            }
            out.write_all(&zeros[..pad8(*len as usize) - *len as usize])
                .map_err(failed)?;
        }
        out.flush().map_err(failed)?;
        drop(out);
        self.torn = false;
        self.root.segments.push(SegmentRef {
            offset: self.end,
            records: n,
            removed: Vec::new(),
        });
        let mut whole = block.encode().to_vec();
        whole.extend_from_slice(&head);
        let parts = sums.iter().map(|&(_, len, crc)| (len, crc)).collect();
        self.wrote(whole, parts, 32 + block.body_len, extent);
        self.unsynced = true;
        Ok(())
    }

    /// The attachments as the next publication is to name them.
    pub fn attachments(&self) -> &BTreeMap<String, Attachment> {
        &self.attachments
    }

    /// The `len` bytes that `from` gives first, appended to the file
    /// as the attachment `name`, in the place of the one the index
    /// has of that name. It is of the index once `publish` has
    /// written a root. The bytes are read once and never held whole:
    /// `from` that ends before it gave `len` bytes is refused, and
    /// what was written of it is taken away by the next write.
    ///
    /// In a file whose version has compressed attachments they are
    /// compressed first, in a file beside the index where they are
    /// more than 1 MiB, and stored as they are where that would not
    /// make them fewer by a fiftieth.
    pub fn attach(&mut self, name: &str, len: u64, from: &mut dyn Read) -> Result<()> {
        if !attachment::name_is_valid(name) {
            return Err(Error::invalid(format!(
                "an attachment cannot have the name {name:?}"
            )));
        }
        let raw = |offset, crc| Attachment::raw(offset, len, crc);
        if self.header.version == VERSION || len == 0 {
            return self.put(name, len, from, &raw);
        }
        let encoder = match &mut self.encoder {
            Some(encoder) => encoder,
            none => none.insert(
                Encoder::new()
                    .map_err(|e| Error::io("cannot begin to compress an attachment", e))?,
            ),
        };
        let compressed = compress(encoder, &self.path, name, len, from)?;
        crate::hook::stop("attachment-compressed");
        match compressed.stored() {
            Some((table, frames)) => {
                let stored = (table.len() + frames.len()) as u64;
                let of = |offset, stored_crc| Attachment {
                    offset,
                    stored,
                    stored_crc,
                    form: Form::Frames,
                    len,
                    crc: compressed.crc,
                };
                self.put(name, stored, &mut (&table[..]).chain(frames), &of)
            }
            None => self.put(name, len, &mut compressed.again().chain(from), &raw),
        }
    }

    /// A block of the `stored` bytes that `from` gives first, which is
    /// of the attachment `name`: `of` says which one it is, from where
    /// the block is and the CRC-32 of those bytes.
    fn put(
        &mut self,
        name: &str,
        stored: u64,
        from: &mut dyn Read,
        of: &dyn Fn(u64, u32) -> Attachment,
    ) -> Result<()> {
        let header = attachment::block_header(stored);
        self.at_end()?;
        let extent = self.extent.take();
        self.torn = true;
        let failed = |e| self.write_error(e);
        let mut out = BufWriter::with_capacity(1 << 20, &self.file);
        out.write_all(&header.encode()).map_err(failed)?;
        let mut hasher = crc32fast::Hasher::new();
        let mut buffer = vec![0u8; 1 << 16];
        let mut left = stored;
        while left > 0 {
            let want = buffer
                .len()
                .min(usize::try_from(left).unwrap_or(usize::MAX));
            let got = some_of(name, from, &mut buffer[..want])?;
            if got == 0 {
                return Err(ended(name, left, stored));
            }
            hasher.update(&buffer[..got]);
            out.write_all(&buffer[..got]).map_err(failed)?;
            left -= got as u64;
        }
        let zeros = [0u8; 8];
        out.write_all(&zeros[..(header.body_len - stored) as usize])
            .map_err(failed)?;
        out.flush().map_err(failed)?;
        drop(out);
        self.torn = false;
        let crc = hasher.finalize();
        self.name(name, of(self.end, crc));
        let whole = header.encode().to_vec();
        self.wrote(whole, vec![(stored, crc)], 32 + header.body_len, extent);
        self.unsynced = true;
        crate::hook::stop("attachment-written");
        Ok(())
    }

    /// The attachment `a` of another file, of which that file stores
    /// the bytes `stored`, appended to this one as it is there.
    pub(super) fn attach_stored(
        &mut self,
        name: &str,
        a: &Attachment,
        mut stored: &[u8],
    ) -> Result<()> {
        let of = |offset, stored_crc| Attachment {
            offset,
            stored_crc,
            ..*a
        };
        self.put(name, a.stored, &mut stored, &of)
    }

    /// `name` is of the same block as `a`, which is an attachment of
    /// the next root: only a file whose version has one block for
    /// several is given two names of one.
    pub(super) fn share(&mut self, name: &str, a: Attachment) {
        self.name(name, a);
    }

    /// `name` is the attachment `a` as of the next publication.
    fn name(&mut self, name: &str, a: Attachment) {
        let before = self.attachments.insert(name.to_string(), a);
        self.undo.push((name.to_string(), before));
    }

    /// A block that is whole in the file, of `len` bytes, is what the
    /// writer has at its end; the file was `extent` bytes before it.
    fn wrote(&mut self, head: Vec<u8>, parts: Vec<(u64, u32)>, len: u64, extent: Option<u64>) {
        if self.last.is_some() {
            self.added.push(Block {
                at: self.end,
                head,
                parts,
            });
        }
        self.end += len;
        self.extent = Some(extent.unwrap_or(0).max(self.end));
    }

    /// The attachment `name` taken out of the index, as of the next
    /// publication, and whether it had one. Its bytes stay in the
    /// file until a compaction.
    pub fn detach(&mut self, name: &str) -> bool {
        match self.attachments.remove(name) {
            Some(before) => {
                self.undo.push((name.to_string(), Some(before)));
                true
            }
            None => false,
        }
    }

    /// Where the writer is, for `back_to`.
    pub fn mark(&mut self) -> Mark {
        self.serials += 1;
        self.marks.push(self.serials);
        Mark {
            writer: self.number,
            serial: self.serials,
            segments: self.root.segments.len(),
            end: self.end,
            attached: self.undo.len(),
        }
    }

    /// The segments that were added since `mark` was taken are no
    /// longer to be of the index, and their bytes are taken away; the
    /// attachments are those the writer had then. The
    /// mark is one of this writer, taken since its last publication,
    /// which a publication that was refused is not,
    /// and not after a mark it went back to since: any other is
    /// refused, and nothing is changed. What a publication wrote is of
    /// the index and is not taken back, and a mark that was taken of
    /// what the writer went back over is a place of bytes that are
    /// others now. The mark itself holds, and those before it.
    pub fn back_to(&mut self, mark: &Mark) -> Result<()> {
        if mark.writer != self.number {
            return Err(Error::invalid("a mark of another writer was given"));
        }
        let Some(at) = self.marks.iter().position(|s| *s == mark.serial) else {
            return Err(Error::invalid(
                "a mark that was taken before a publication, or of what was taken back, was given",
            ));
        };
        // a mark that is still a place of this writer is no further
        // than the writer is
        if mark.end > self.end
            || mark.segments > self.root.segments.len()
            || mark.attached > self.undo.len()
        {
            return Err(Error::invalid("a mark is after where its writer is"));
        }
        // what is to be cut is what this writer wrote, before any of it
        // is forgotten
        if self.end > mark.end && !self.is_there(&self.added)? {
            return Err(changed(&self.path, "nothing of it is taken away"));
        }
        self.marks.truncate(at + 1);
        self.root.segments.truncate(mark.segments);
        for (name, before) in self.undo.drain(mark.attached..).rev() {
            match before {
                Some(a) => self.attachments.insert(name, a),
                None => self.attachments.remove(&name),
            };
        }
        self.torn |= self.end > mark.end;
        self.end = mark.end;
        self.added.retain(|b| b.at < mark.end);
        self.at_end()
    }

    /// The file is cut where the writer is, if a write that failed or
    /// segments that were taken back left bytes after it, and the next
    /// write goes there: a write that fails leaves the file at any
    /// place within what it was writing.
    fn at_end(&mut self) -> Result<()> {
        let len = self.file.metadata().map_err(|e| self.write_error(e))?.len();
        // what another program put in the file is not written over, nor
        // cut: its length is the one this writer left, where that is
        // known, and no root is after the one in use
        if let Some(last) = &self.last {
            let same = self.extent.is_none_or(|extent| extent == len)
                && match self.torn {
                    true => self.has(last, len, &[])?,
                    false => may_write(&mut self.file, last, self.added.last(), self.end).map_err(
                        |e| Error::io(format!("cannot read {}", self.path.display()), e),
                    )?,
                };
            if !same {
                return Err(changed(&self.path, "nothing more is written to it"));
            }
        }
        if self.torn {
            let tail = len.saturating_sub(self.end);
            if tail > 0 && (crate::hook::fails("cut") || self.file.set_len(self.end).is_err()) {
                // as for the tail that an interrupted writer left:
                // zeros where Windows does not cut a file that is
                // mapped
                self.file
                    .seek(SeekFrom::Start(self.end))
                    .and_then(|_| std::io::copy(&mut std::io::repeat(0).take(tail), &mut self.file))
                    .map_err(|e| self.write_error(e))?;
            }
            self.torn = false;
            self.extent = None;
        }
        // as long as the writer has it, or longer by zeros
        if self.extent.is_none() {
            self.extent = Some(self.length()?);
        }
        self.file
            .seek(SeekFrom::Start(self.end))
            .map(|_| ())
            .map_err(|e| self.write_error(e))
    }

    /// The records `first` to `first + count - 1` of the segment
    /// `segment` of the root taken out of the index, as of the next
    /// publication. A segment of which nothing is left then leaves the
    /// root.
    pub fn remove(&mut self, segment: usize, first: u64, count: u64) -> Result<()> {
        let s = self
            .root
            .segments
            .get_mut(segment)
            .ok_or_else(|| Error::invalid("a segment the index has not was named"))?;
        if count == 0 || first.checked_add(count).is_none_or(|e| e > s.records) {
            return Err(Error::invalid(
                "records that their segment has not were taken out",
            ));
        }
        let mut ranges = std::mem::take(&mut s.removed);
        ranges.push((first, count));
        ranges.sort_unstable();
        for (a, n) in ranges {
            match s.removed.last_mut() {
                // a range that touches the one before it is one with it
                Some(last) if a <= last.0 + last.1 => {
                    last.1 = last.1.max(a + n - last.0);
                }
                _ => s.removed.push((a, n)),
            }
        }
        Ok(())
    }

    /// What was added and taken out becomes the index, and where its
    /// root ends is returned: the length of the file, but where bytes
    /// after the end of the writer could not be cut and are zeros,
    /// which a reader counts as the tail of the file. The writer can go on after it, and
    /// what it adds then is of the index at its next publication: the segments are
    /// synced, a root is written and synced, and a new file takes its
    /// name. `Error::Unconfirmed` says that the index is the new one
    /// and that the system did not confirm it is on the disk.
    pub fn publish(&mut self) -> Result<u64> {
        // the root that is to be written is made beside the one the
        // writer has: if it is refused, is not written whole, or is
        // of a new file that does not get its name, the writer is as
        // it was, with its marks, and what it added can still be
        // taken back or published again
        let mut root = self.root.clone();
        root.segments.retain(|s| s.live() > 0);
        match self.attachments.is_empty() {
            true => root.sections.remove(attachment::SECTION),
            false => root.sections.insert(
                attachment::SECTION.to_string(),
                attachment::encode(self.header.version, &self.attachments),
            ),
        };
        root.sequence += 1;
        root.validate()?;
        if self.unsynced {
            self.file.sync_data().map_err(|e| self.write_error(e))?;
            self.unsynced = false;
        }
        crate::hook::stop("segments-synced");
        if !self.is_there(&self.added)? {
            return Err(changed(&self.path, "nothing is published"));
        }
        let block = root.block();
        // the root is bytes after the end of what the writer has
        // until it is of the index: if it is not written whole, or
        // the new file does not get its name, the next write cuts it
        self.at_end()?;
        let extent = self.extent.take();
        self.torn = true;
        self.file
            .write_all(&block)
            .map_err(|e| self.write_error(e))?;
        let last = Last::new(self.end, &block);
        let len = self.end + block.len() as u64;
        let extent = extent.unwrap_or(0).max(len);
        crate::hook::stop("root-written");
        let synced = self.file.sync_all();
        if !self.new {
            // a reader finds the root, whatever the system says of
            // the disk
            self.published(root, last, len, extent);
            synced.map_err(|e| {
                Error::Unconfirmed(format!("cannot sync {}", self.path.display()), e)
            })?;
            return self.still_there().map(|()| len);
        }
        // a new file that is not known to be on the disk is not given
        // the name: what was there stays
        synced.map_err(|e| self.write_error(e))?;
        crate::hook::stop("file-synced");
        self.take_name()?;
        // the file has its name: nothing is to be removed, and what
        // follows is appended to it
        self.published(root, last, len, extent);
        self.new = false;
        self.expected = Expected::Anything;
        self.target = self.path.clone();
        if let Some(lock) = &mut self.lock {
            lock.say(None);
        }
        crate::hook::stop("renamed");
        sync_directory(&self.path).map(|()| len).map_err(|e| {
            Error::Unconfirmed(
                format!("cannot sync the directory of {}", self.path.display()),
                e,
            )
        })
    }

    /// The new file given its name, if what is there is what it expects.
    fn take_name(&mut self) -> Result<()> {
        if !self.is_target() {
            return Err(Error::io(
                format!("cannot rename {}", self.target.display()),
                std::io::Error::other("another file has that name now"),
            ));
        }
        let another = || changed(&self.path, "it is left as it is");
        match &self.expected {
            Expected::Anything => {}
            Expected::This(found) => {
                if !found.is_at(&self.path) {
                    return Err(another());
                }
            }
            Expected::Nothing => {
                // a second name is an error where the name is taken,
                // which a rename is not
                let linked = match crate::hook::fails("link") {
                    true => Err(std::io::ErrorKind::Unsupported.into()),
                    false => std::fs::hard_link(&self.target, &self.path),
                };
                if linked.is_ok() {
                    // the file by the name that stays: what follows is
                    // not written through the one that goes
                    if let Ok(file) = OpenOptions::new().read(true).write(true).open(&self.path) {
                        self.file = file;
                    }
                    let _ = std::fs::remove_file(&self.target);
                    return Ok(());
                }
                // the name is taken, or the system has no second names
                // and the file is renamed
                match std::fs::symlink_metadata(&self.path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    _ => return Err(another()),
                }
            }
        }
        std::fs::rename(&self.target, &self.path).map_err(|e| {
            Error::io(
                format!(
                    "cannot rename {} to {}",
                    self.target.display(),
                    self.path.display()
                ),
                e,
            )
        })
    }

    /// The writer of a new file with what it expects to find by its
    /// name: where it finds another thing, `publish` is `Error::Busy`
    /// and changes nothing.
    pub fn expects(mut self, expected: Expected) -> Writer {
        self.expected = expected;
        self
    }

    /// An error if what the writer published is not what has the name
    /// of the index any more: what is said of it would be said of
    /// another.
    pub fn still_there(&self) -> Result<()> {
        match self.is_there(&[])? {
            true => Ok(()),
            false => Err(changed(
                &self.path,
                "what was indexed is in the file that had the name, if it is anywhere",
            )),
        }
    }

    /// Whether the index still has its name, with the blocks `added`
    /// and nothing that the writer did not write; a new file has no
    /// name yet.
    fn is_there(&self, added: &[Block]) -> Result<bool> {
        match &self.last {
            Some(last) => self.has(last, self.length()?, added),
            None => Ok(true),
        }
    }

    fn has(&self, last: &Last, len: u64, added: &[Block]) -> Result<bool> {
        is_there(&self.path, &self.file, last, len, added)
            .map_err(|e| Error::io(format!("cannot read {}", self.path.display()), e))
    }

    /// The bytes of the file that the writer has, as it left them:
    /// where its last root ends, but where bytes after it could not be
    /// cut.
    pub fn length(&self) -> Result<u64> {
        match self.extent {
            Some(extent) => Ok(extent),
            None => self
                .file
                .metadata()
                .map(|m| m.len())
                .map_err(|e| self.write_error(e)),
        }
    }

    /// Whether the new file still has the name it was made by.
    fn is_target(&self) -> bool {
        let this = self.file.try_clone().and_then(same_file::Handle::from_file);
        let named = same_file::Handle::from_path(&self.target);
        matches!((this, named), (Ok(a), Ok(b)) if a == b)
    }

    /// The root that was written is of the index, which is `end`
    /// bytes: the marks that were taken are of what is published now.
    fn published(&mut self, root: Root, last: Last, end: u64, extent: u64) {
        self.added.clear();
        self.extent = Some(extent);
        self.root = root;
        self.last = Some(last);
        self.marks.clear();
        self.undo.clear();
        self.end = end;
        self.torn = false;
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // a new file that was not published is taken away; what an
        // append left is cut by the next writer
        if self.new {
            if self.is_target() {
                let _ = std::fs::remove_file(&self.target);
            }
            if let Some(lock) = &mut self.lock {
                lock.say(None);
            }
        }
    }
}

/// The directory of `path` synced, so that a rename in it is on the
/// disk. Windows has no such call, and the rename there is asked to be
/// written through by the system.
fn sync_directory(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let dir = match path.parent() {
            Some(d) if !d.as_os_str().is_empty() => d,
            _ => Path::new("."),
        };
        File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}
