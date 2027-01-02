//! An index that is open for reading: the file mapped, the root in use
//! found, and the heads of its segments checked (`docs/format.md`,
//! "Which root a reader takes" and "Integrity checks").

use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

use memmap2::Mmap;

use super::payload::Payload;
use crate::error::{Error, Result};
use crate::format::attachment::{self, Attachment, Form};
use crate::format::bytes::{crc, f32s};
use crate::format::frames::Frames;
use crate::format::record::{Blobs, Records};
use crate::format::root::{Root, SegmentRef};
use crate::format::segment::{Part, PartKind, SegmentHead, padding_is_zero};
use crate::format::{
    BLOCK_HEADER_LEN, BlockHeader, BlockKind, HEADER_LEN, Header, Measure, VERSION,
};
use crate::search::groups::Groups;
use crate::search::score::is_unit;

/// A block that the walk of a file passed.
#[derive(Clone, Copy, Debug)]
struct Block {
    at: usize,
    header: BlockHeader,
}

impl Block {
    fn body(&self) -> usize {
        self.at + BLOCK_HEADER_LEN
    }

    fn end(&self) -> usize {
        // the walk checked that the block ends within the file
        self.body() + self.header.body_len as usize
    }
}

/// A segment of the root in use.
#[derive(Debug)]
pub struct Segment {
    pub reference: SegmentRef,
    pub head: SegmentHead,
    body: usize,
}

pub struct Index {
    map: Mmap,
    header: Header,
    root: Root,
    root_at: usize,
    root_end: usize,
    /// The sequences of the whole roots before the one in use, in the
    /// order of the file; 0 for one that could not be read.
    earlier: Vec<u64>,
    segments: Vec<Segment>,
    /// The attachments the root names, and the blocks of attachments
    /// that the file has before the root, in the order of the file.
    attachments: BTreeMap<String, Attachment>,
    loose: Vec<Block>,
}

/// What `check` says of a file that it accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The version of the format that the file has.
    pub version: u32,
    pub dimension: u32,
    pub measure: &'static str,
    pub records: u64,
    pub removed: u64,
    pub segments: usize,
    /// The groups of all segments, and how many segments have
    /// integers of 8 bits.
    pub groups: u64,
    pub integers: usize,
    pub sequence: u64,
    /// Where the root in use ends: the bytes of the index.
    pub bytes: u64,
    /// The bytes of the file after that.
    pub tail: u64,
    pub sections: Vec<(String, u64)>,
    /// The attachments of the index, the bytes they are, those that
    /// the file has of them, each block counted once, and the bytes
    /// of the blocks of attachments that the root names no longer,
    /// which a compaction leaves out.
    pub attachments: u64,
    pub attached: u64,
    pub stored: u64,
    pub detached: u64,
}

impl Index {
    pub fn open(path: &Path) -> Result<Index> {
        let name = path.display();
        let file = File::open(path).map_err(|e| Error::io(format!("cannot open {name}"), e))?;
        let meta = file
            .metadata()
            .map_err(|e| Error::io(format!("cannot read {name}"), e))?;
        if !meta.is_file() {
            return Err(Error::invalid(format!("{name} is not a regular file")));
        }
        if meta.len() < HEADER_LEN as u64 {
            return Err(Error::invalid("the file is shorter than a header"));
        }
        // SAFETY: the mapping is read-only and private to this process.
        // A file of aildb is only appended to, and what is cut from it is
        // after the root in use, of which nothing is read here; a
        // compaction puts another file in its place and leaves this one
        // as it is. A program of other authors that changes the bytes
        // under the mapping can make a read give other values than the
        // checks saw, which every read here takes within its bounds.
        let map =
            unsafe { Mmap::map(&file) }.map_err(|e| Error::io(format!("cannot map {name}"), e))?;
        Index::from_map(map)
    }

    fn from_map(map: Mmap) -> Result<Index> {
        let file: &[u8] = &map;
        let header = Header::decode(file)?;
        let blocks = walk(file);
        let mut found: Option<usize> = None;
        for (i, b) in blocks.iter().enumerate() {
            if b.header.kind == BlockKind::Root
                && crc(&file[b.body()..b.end()]) == b.header.head_crc
            {
                found = Some(i);
            }
        }
        let Some(found) = found else {
            return Err(Error::invalid("the file has no root"));
        };
        let block = blocks[found];
        let root = Root::decode(&file[block.body()..block.end()], block.at as u64)?;
        let earlier = blocks[..found]
            .iter()
            .filter(|b| b.header.kind == BlockKind::Root)
            .map(|b| {
                let body = &file[b.body()..b.end()];
                if crc(body) == b.header.head_crc && body.len() >= 8 {
                    crate::format::bytes::u64_at(body, 0)
                } else {
                    0
                }
            })
            .collect();
        let mut segments = Vec::with_capacity(root.segments.len());
        for r in &root.segments {
            let b = blocks[..found]
                .binary_search_by(|b| (b.at as u64).cmp(&r.offset))
                .ok()
                .map(|i| blocks[i])
                .filter(|b| b.header.kind == BlockKind::Segment)
                .ok_or_else(|| {
                    Error::invalid("the root names a segment where the file has none")
                })?;
            let head = &file[b.body()..b.body() + b.header.head_len as usize];
            if crc(head) != b.header.head_crc {
                return Err(Error::invalid(
                    "the head of a segment has another CRC-32 than its block says",
                ));
            }
            let head = SegmentHead::decode(head, b.header.body_len, header.dimension)?;
            if head.records != r.records {
                return Err(Error::invalid(
                    "a segment has another number of records than the root says",
                ));
            }
            segments.push(Segment {
                reference: r.clone(),
                head,
                body: b.body(),
            });
        }
        let attachments = match root.sections.get(attachment::SECTION) {
            Some(section) => attachment::decode(header.version, section)?,
            None => BTreeMap::new(),
        };
        let loose = blocks[..found]
            .iter()
            .filter(|b| attachment::is_block(&b.header))
            .copied()
            .collect();
        Ok(Index {
            attachments,
            loose,
            header,
            root,
            root_at: block.at,
            root_end: block.end(),
            earlier,
            segments,
            map,
        })
    }

    pub fn header(&self) -> Header {
        self.header
    }

    pub fn root(&self) -> &Root {
        &self.root
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Where the block header of the root in use starts.
    pub fn root_at(&self) -> u64 {
        self.root_at as u64
    }

    /// The block of the root in use, as the file has it.
    pub(super) fn root_block(&self) -> &[u8] {
        &self.map[self.root_at..self.root_end]
    }

    /// Where the root in use ends. A writer appends there.
    pub fn end(&self) -> u64 {
        self.root_end as u64
    }

    /// The bytes of the file after the root in use.
    pub fn tail(&self) -> u64 {
        (self.map.len() - self.root_end) as u64
    }

    fn part(&self, s: &Segment, p: Part) -> &[u8] {
        // the head was decoded against the length of the body, and the
        // walk saw the body end within the file
        let at = s.body + p.offset as usize;
        &self.map[at..at + p.len as usize]
    }

    fn part_of(&self, s: &Segment, kind: PartKind) -> Option<&[u8]> {
        s.head.part(kind).map(|p| self.part(s, p))
    }

    /// The vectors of a segment, 4 bytes for each element.
    pub fn vectors(&self, s: &Segment) -> &[u8] {
        // a head without vectors is not decoded
        self.part_of(s, PartKind::Vectors).unwrap_or(&[])
    }

    pub fn records(&self, s: &Segment) -> Result<Records<'_>> {
        let bytes = self.part_of(s, PartKind::Records).unwrap_or(&[]);
        Records::open(bytes, record_count(s)?)
    }

    /// The data of the records of a segment, if it keeps them.
    pub fn data(&self, s: &Segment) -> Result<Option<Blobs<'_>>> {
        match self.part_of(s, PartKind::Data) {
            Some(bytes) => Ok(Some(Blobs::open(bytes, record_count(s)?)?)),
            None => Ok(None),
        }
    }

    /// The integers of a segment, if it has them: their scale, and one
    /// byte for each element of its vectors.
    pub fn integers(&self, s: &Segment) -> Result<Option<(f32, &[u8])>> {
        match self.part_of(s, PartKind::Integers) {
            None => Ok(None),
            Some(part) => match crate::search::int8::scale(part) {
                Some(scale) => Ok(Some((scale, &part[crate::search::int8::HEAD..]))),
                None => Err(Error::invalid(
                    "the integers of a segment have a scale that is not a positive number",
                )),
            },
        }
    }

    /// The groups of a segment, if it has them.
    pub fn groups(&self, s: &Segment) -> Result<Option<Groups<'_>>> {
        match self.part_of(s, PartKind::Groups) {
            None => Ok(None),
            Some(part) => Ok(Some(Groups::open(
                part,
                s.head.records,
                self.header.dimension as usize,
            )?)),
        }
    }

    /// The attachments that the root names, by their names.
    pub fn attachments(&self) -> &BTreeMap<String, Attachment> {
        &self.attachments
    }

    /// The block of an attachment, if the file has it where the root
    /// says: a whole block of an attachment before the root, of the
    /// length that the bytes need.
    fn attached(&self, a: &Attachment) -> Option<Block> {
        let at = usize::try_from(a.offset).ok()?;
        let i = self.loose.binary_search_by(|b| b.at.cmp(&at)).ok()?;
        let block = self.loose[i];
        (block.header.body_len == a.stored.checked_add(7)? / 8 * 8).then_some(block)
    }

    /// The bytes of the attachment `name`, or nothing if the index
    /// has none of that name. They are not summed: `check` does that,
    /// and whoever is to trust them sums them against the CRC-32 that
    /// `attachments` has. None is decoded before it is asked for.
    pub fn attachment(&self, name: &str) -> Result<Option<Payload<'_>>> {
        let Some(a) = self.attachments.get(name) else {
            return Ok(None);
        };
        if !self.has(a) {
            return Err(Error::invalid(format!(
                "the root names the attachment {name:?} where the file has none"
            )));
        }
        self.payload(a).map(Some)
    }

    /// The names of the attachments whose bytes cannot be asked for:
    /// the file has no block of one, or the table of its frames is
    /// not one. No frame is decoded, so bytes that were changed within
    /// one are for `verify` to find. What several names share is
    /// looked at once.
    pub fn damaged(&self) -> std::collections::BTreeSet<String> {
        let mut seen: BTreeMap<u64, (Attachment, bool)> = BTreeMap::new();
        let mut is_whole = |a: &Attachment| match seen.get(&a.offset) {
            Some((same, whole)) if same == a => *whole,
            _ => {
                let whole = self.payload(a).and_then(|p| p.validate()).is_ok();
                seen.insert(a.offset, (*a, whole));
                whole
            }
        };
        self.attachments
            .iter()
            .filter(|(_, a)| !is_whole(a))
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Whether the file has the block of the attachment where the root
    /// says. That what is in it can be read is not looked at.
    pub fn has(&self, a: &Attachment) -> bool {
        self.attached(a).is_some()
    }

    /// The bytes that the file has of an attachment, in the form it
    /// has them.
    pub(super) fn stored(&self, a: &Attachment) -> Result<&[u8]> {
        let block = self
            .attached(a)
            .ok_or_else(|| Error::invalid("the file has not the attachment that was named"))?;
        // the walk saw the body end within the file, and the bytes
        // are no more than the body
        Ok(&self.map[block.body()..block.body() + a.stored as usize])
    }

    pub(super) fn payload(&self, a: &Attachment) -> Result<Payload<'_>> {
        let stored = self.stored(a)?;
        match a.form {
            Form::Raw => Ok(Payload::raw_of(stored)),
            Form::Frames => Frames::open(stored, a.len).map(Payload::frames_of),
        }
    }

    /// The bytes of the attachments of the index, as they were given
    /// and those of each name, and the bytes of the blocks of attachments before the root that it does not
    /// name, with their block headers.
    pub fn attachment_bytes(&self) -> (u64, u64) {
        let named: std::collections::BTreeSet<u64> =
            self.attachments.values().map(|a| a.offset).collect();
        let mut detached = 0;
        for b in &self.loose {
            if !named.contains(&(b.at as u64)) {
                detached += BLOCK_HEADER_LEN as u64 + b.header.body_len;
            }
        }
        (self.attachments.values().map(|a| a.len).sum(), detached)
    }

    /// Everything `docs/format.md` lists under "Validation" that
    /// `open` has not checked.
    pub fn verify(&self) -> Result<Report> {
        let mut want = 1;
        for &seq in &self.earlier {
            if seq != want {
                return Err(Error::invalid(
                    "the roots of the file have sequences that do not rise by 1",
                ));
            }
            want += 1;
        }
        if self.root.sequence != want {
            return Err(Error::invalid(
                "the roots of the file have sequences that do not rise by 1",
            ));
        }
        for (n, s) in self.segments.iter().enumerate() {
            for p in &s.head.parts {
                let at = s.body + p.offset as usize;
                let bytes = self.part(s, *p);
                if crc(bytes) != p.crc {
                    return Err(Error::invalid(format!(
                        "a part of the segment {n} has another CRC-32 than its head says"
                    )));
                }
                if !padding_is_zero(&self.map[at..], bytes.len()) {
                    return Err(Error::invalid(format!(
                        "the segment {n} has bytes that are not zeros after a part"
                    )));
                }
            }
            if f32s(self.vectors(s)).any(|x| !x.is_finite()) {
                return Err(Error::invalid(format!(
                    "the segment {n} has a vector with an element that is not finite"
                )));
            }
            if self.header.measure == Measure::Cosine {
                let width = self.header.dimension as usize * 4;
                if let Some(i) = self
                    .vectors(s)
                    .chunks_exact(width)
                    .position(|v| !is_unit(v))
                {
                    return Err(Error::invalid(format!(
                        "the vector of the record {i} of the segment {n} has not the length 1"
                    )));
                }
            }
            if self
                .part_of(s, PartKind::Integers)
                .is_some_and(|part| !crate::search::int8::is_of(part, self.vectors(s)))
            {
                return Err(Error::invalid(format!(
                    "the integers of the segment {n} are not those of its vectors"
                )));
            }
            if let Some(g) = self.groups(s)? {
                g.validate(self.vectors(s))?;
            }
            self.records(s)?.validate()?;
            if let Some(d) = self.data(s)? {
                d.validate()?;
            }
        }
        let mut places: BTreeMap<u64, Attachment> = BTreeMap::new();
        for (name, a) in &self.attachments {
            // for an error that names it
            if !self.has(a) {
                self.attachment(name)?;
            }
            match places.insert(a.offset, *a) {
                None => {}
                // what was checked of the block is so of this name too
                Some(same) if same == *a && self.header.version != VERSION => continue,
                Some(_) => {
                    return Err(Error::invalid(format!(
                        "the attachment {name:?} is in the block of another"
                    )));
                }
            }
            let bytes = self.stored(a)?;
            if crc(bytes) != a.stored_crc {
                return Err(Error::invalid(format!(
                    "the attachment {name:?} has another CRC-32 than the root says"
                )));
            }
            let at = a.offset as usize + BLOCK_HEADER_LEN;
            if !padding_is_zero(&self.map[at..], bytes.len()) {
                return Err(Error::invalid(format!(
                    "the attachment {name:?} has bytes that are not zeros after it"
                )));
            }
            if a.form == Form::Raw {
                continue;
            }
            // what it decodes to
            let of = |e: Error| Error::invalid(format!("the attachment {name:?}: {e}"));
            let frames = Frames::open(bytes, a.len).map_err(of)?;
            frames.validate().map_err(of)?;
            let mut pieces = Payload::frames_of(frames).pieces();
            let mut sum = crc32fast::Hasher::new();
            while let Some(piece) = pieces.next_piece().map_err(of)? {
                sum.update(piece);
            }
            if sum.finalize() != a.crc {
                return Err(Error::invalid(format!(
                    "the attachment {name:?} decodes to bytes of another CRC-32 than the root says"
                )));
            }
        }
        let (attached, detached) = self.attachment_bytes();
        let stored = places.values().map(|a| a.stored).sum();
        let total: u64 = self.root.segments.iter().map(|s| s.records).sum();
        let mut groups = 0;
        for s in &self.segments {
            groups += self.groups(s)?.map_or(0, |g| g.len() as u64);
        }
        let integers = self
            .segments
            .iter()
            .filter(|s| s.head.part(PartKind::Integers).is_some())
            .count();
        Ok(Report {
            version: self.header.version,
            dimension: self.header.dimension,
            measure: self.header.measure.name(),
            records: self.root.live(),
            removed: total - self.root.live(),
            segments: self.segments.len(),
            groups,
            integers,
            sequence: self.root.sequence,
            bytes: self.end(),
            tail: self.tail(),
            sections: self
                .root
                .sections
                .iter()
                .map(|(k, v)| (k.clone(), v.len() as u64))
                .collect(),
            attachments: self.attachments.len() as u64,
            attached,
            stored,
            detached,
        })
    }
}

impl Segment {
    /// Whether the root took the record `i` out.
    pub fn is_removed(&self, i: u64) -> bool {
        let r = &self.reference.removed;
        let n = r.partition_point(|&(first, _)| first <= i);
        n > 0 && i < r[n - 1].0 + r[n - 1].1
    }
}

impl Segment {
    /// The runs of `live_ranges` that are within the records `first`
    /// to `first + count - 1`.
    pub fn live_within(&self, first: u64, count: u64) -> Vec<(u64, u64)> {
        let end = first + count;
        self.live_ranges()
            .into_iter()
            .filter_map(|(a, n)| {
                let (lo, hi) = (a.max(first), (a + n).min(end));
                (lo < hi).then(|| (lo, hi - lo))
            })
            .collect()
    }

    /// The runs of records that the root did not take out: the first
    /// of each and how many.
    pub fn live_ranges(&self) -> Vec<(u64, u64)> {
        let mut out = Vec::with_capacity(self.reference.removed.len() + 1);
        let mut at = 0;
        for &(first, count) in &self.reference.removed {
            if first > at {
                out.push((at, first - at));
            }
            at = first + count;
        }
        if at < self.reference.records {
            out.push((at, self.reference.records - at));
        }
        out
    }
}

fn record_count(s: &Segment) -> Result<usize> {
    usize::try_from(s.head.records).map_err(|_| Error::invalid("a segment is too large"))
}

/// The whole blocks of a file, from the first to the one before the
/// first that is not whole.
fn walk(file: &[u8]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut at = HEADER_LEN;
    while let Some(header) = file.get(at..).and_then(BlockHeader::decode) {
        let left = (file.len() - at - BLOCK_HEADER_LEN) as u64;
        if header.body_len > left {
            break;
        }
        blocks.push(Block { at, header });
        at += BLOCK_HEADER_LEN + header.body_len as usize;
    }
    blocks
}
