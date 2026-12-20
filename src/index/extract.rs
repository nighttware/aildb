//! The readers of the files of a directory: each format has one, and
//! a run asks the one that is chosen for a file what it gives
//! (`docs/index.md`, "Which files").

use std::collections::BTreeMap;
use std::path::Path;

use super::chunk::{self, Chunk, Limits};
use super::docx;
use super::picture;
use super::xlsx;

/// Where a chunk is in its file, for a format whose chunks are not
/// lines of a text or a page: what a record of the chunk says of it
/// beside `start` and `end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Rows of a sheet of a workbook: the name of the sheet and the
    /// range of the cells as Excel writes it, `A2:F40`. `start` and
    /// `end` of the chunk are its first and its last row.
    Cells { sheet: String, cells: String },
    /// Blocks of a document of Word, which are numbered from 1 in
    /// their order, a heading, a paragraph and a table each one:
    /// `start` and `end` of the chunk are its first and its last
    /// block. `heading` is the heading the blocks are under, empty
    /// where they are under none, and `table` says of a chunk that
    /// is rows of a table the number of the table among those of
    /// the document, from 1, and its first and its last row, from 1.
    Blocks {
        heading: String,
        table: Option<(u64, u32, u32)>,
    },
    /// A picture, which is one chunk without a text: its width and
    /// its height in points. `start` and `end` of the chunk are 1.
    Picture { width: u32, height: u32 },
    /// An interval of a recording or of a video, in milliseconds
    /// from where it begins to play: `start_ms` is of the interval
    /// and `end_ms` is the first that is not. `frame_ms` is of a
    /// scene alone, the time of the frame that was embedded for it.
    /// `start` and `end` of the chunk are not said of it.
    Interval {
        modality: Modality,
        start_ms: u64,
        end_ms: u64,
        frame_ms: Option<u64>,
    },
}

/// What of a recording or of a video a record is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modality {
    /// What is said in the interval: the record is of its words.
    Speech,
    /// What is shown in the interval: the record is of one frame.
    Visual,
}

impl Modality {
    /// As a record and a `source` say it: `speech` or `visual`.
    pub fn name(self) -> &'static str {
        match self {
            Modality::Speech => "speech",
            Modality::Visual => "visual",
        }
    }

    /// The modality of that name.
    pub fn named(name: &str) -> Option<Modality> {
        [Modality::Speech, Modality::Visual]
            .into_iter()
            .find(|m| m.name() == name)
    }
}

/// The formats of a recording and of a video, as a record says one
/// as its `language` and a `source` as its `format`.
pub const MEDIA: [&str; 9] = [
    "wav", "mp3", "flac", "m4a", "ogg", "mp4", "mkv", "webm", "mov",
];

/// What a reader gives of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extracted {
    /// The format of the reader that gave it, as `pdf`; `text` for a
    /// file that was read as a text.
    pub format: &'static str,
    /// The chunks of the file, in its order.
    pub chunks: Vec<Chunk>,
    /// The place of each chunk, as many as the chunks, for a format
    /// that has places; none for a text and a PDF file, whose chunks
    /// say their lines and their page.
    pub places: Vec<Place>,
    /// The numbers of the parts of the file that the reader could not
    /// read, from 1 and in their order, where the format has parts
    /// that are read one by one: the pages of a PDF file.
    pub unread: Vec<u64>,
    /// The size of a picture that can be read: it has no chunk here,
    /// and is one record of an index whose model embeds an image.
    pub picture: Option<picture::Size>,
}

/// The reader of a format.
pub trait FileExtractor: Sync {
    /// The name of the format, as `pdf`.
    fn format(&self) -> &'static str;

    /// The number of what the reader gives: a reader that gives other
    /// chunks of the same bytes than it did, or whose chunks the
    /// engine embeds otherwise than it did, has a greater one, and a
    /// run then reads again the files that the format names, once
    /// (`docs/index.md`, "An index of another version").
    fn version(&self) -> u64 {
        1
    }

    /// Whether the path names a file of the format, by its end.
    fn names(&self, path: &str) -> bool;

    /// Whether a file that begins with these bytes, its first `FIRST`
    /// or all it has, is one of the format.
    fn begins(&self, first: &[u8]) -> bool;

    /// Whether these bytes, the whole of a file that is named and
    /// begins as the format, are of it, where the first bytes say too
    /// little: a ZIP package is asked for the part that makes it a
    /// workbook or a document.
    fn holds(&self, _bytes: &[u8]) -> bool {
        true
    }

    /// Whether a file of the format is read whole into memory,
    /// whatever its length. One that is not is read in parts when it
    /// is long (`chunk::stream`).
    fn whole(&self) -> bool;

    /// The most bytes of a file of the format that are read, where it
    /// is read whole and has a limit: a file of more gives no record,
    /// and is said (`Skipped`).
    fn most(&self) -> Option<u64> {
        None
    }

    /// What the bytes of a file give, or why they cannot be read as
    /// the format: a line for a person, which follows the path of the
    /// file.
    fn extract(&self, bytes: &[u8], limits: Limits) -> Result<Extracted, String>;
}

/// The bytes of the beginning of a file that a reader is chosen by.
pub const FIRST: usize = 8;

/// A text: every file that no other reader is chosen for is read as
/// one, and gives nothing if it is none (`chunk::text`).
pub struct Text;

impl FileExtractor for Text {
    fn format(&self) -> &'static str {
        "text"
    }

    /// 2 since a text that has the name of a PDF file is said as a
    /// text (`language`), where it was said as `pdf`: only the files
    /// named so are read again for it, and only those that are texts
    /// are embedded again. 3 since a chunk that a blank line ends has
    /// a least number of words (`chunk::LEAST_WORDS`): the texts are
    /// read again for it, and only those that are cut otherwise than
    /// they were are embedded again. 4 since a run that reads an
    /// index of older readers keeps a file that waits for its batch
    /// among those that are read again: a run of the number 3 that
    /// ended before the batch of a text may have left its records as
    /// they were cut before, which nothing in its index says, so the
    /// texts of such an index are read for the two cuts once more.
    fn version(&self) -> u64 {
        4
    }

    fn names(&self, _: &str) -> bool {
        true
    }

    fn begins(&self, _: &[u8]) -> bool {
        true
    }

    fn whole(&self) -> bool {
        false
    }

    fn extract(&self, bytes: &[u8], limits: Limits) -> Result<Extracted, String> {
        chunk::text(bytes)
            .map(|text| Extracted {
                format: self.format(),
                chunks: chunk::cut(text, limits),
                ..Extracted::default()
            })
            .ok_or_else(|| "it is no text".to_string())
    }
}

/// A PDF file, read for the text of its pages (`chunk::pdf`).
pub struct Pdf;

impl FileExtractor for Pdf {
    fn format(&self) -> &'static str {
        "pdf"
    }

    fn names(&self, path: &str) -> bool {
        ends(path, &[".pdf"])
    }

    fn begins(&self, first: &[u8]) -> bool {
        first.starts_with(chunk::PDF)
    }

    fn whole(&self) -> bool {
        true
    }

    fn extract(&self, bytes: &[u8], limits: Limits) -> Result<Extracted, String> {
        chunk::pdf(bytes, limits)
            .map(|read| Extracted {
                format: self.format(),
                chunks: read.chunks,
                unread: read.unread,
                ..Extracted::default()
            })
            .ok_or_else(|| "it cannot be read as a PDF file".to_string())
    }
}

/// Whether the path ends with one of these, in either case.
fn ends(path: &str, ends: &[&str]) -> bool {
    let path = path.as_bytes();
    ends.iter().any(|end| {
        path.len() >= end.len()
            && path[path.len() - end.len()..].eq_ignore_ascii_case(end.as_bytes())
    })
}

/// The bytes a PNG file begins with.
pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The bytes a JPEG file begins with.
pub const JPEG: &[u8] = b"\xff\xd8\xff";
/// The bytes a ZIP package begins with, as those of Word and Excel.
pub const ZIP: &[u8] = b"PK\x03\x04";

/// The most bytes of a picture that are read: 64 MiB.
pub const MAX_PICTURE: u64 = 64 << 20;
/// The most points of a picture, its width by its height, that are
/// read: one of more would be gigabytes when it is drawn.
pub const MAX_POINTS: u64 = 1 << 28;
/// The most bytes of a package of Word or of Excel that are read:
/// 256 MiB.
pub const MAX_PACKAGE: u64 = 256 << 20;
/// The most bytes that the parts of such a package may be when they
/// are expanded, all together: 1 GiB.
pub const MAX_EXPANDED: u64 = 1 << 30;

/// The bytes a file of Office begins with that is no ZIP package:
/// one of the format before 2007, and one that is encrypted with a
/// password, which is kept in such a file.
pub const COMPOUND: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

/// Whether the parts of a ZIP package can be expanded and are no more
/// than `MAX_EXPANDED` bytes together, or why not. Every part is
/// expanded for it, and its bytes are counted and not kept: what a
/// package says of the length of a part is not believed. A part that
/// is encrypted, and one whose sum is not that of its bytes, is why
/// not.
pub fn expanded(bytes: &[u8]) -> Result<(), String> {
    expanded_within(bytes, MAX_EXPANDED)
}

/// `expanded` for another limit than `MAX_EXPANDED`, which a test
/// gives a package of few bytes.
pub fn expanded_within(bytes: &[u8], most: u64) -> Result<(), String> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("it cannot be opened as a ZIP package: {e}"))?;
    let mut left = most;
    for i in 0..archive.len() {
        let part = archive
            .by_index(i)
            .map_err(|e| format!("a part of its package cannot be read: {e}"))?;
        if part.encrypted() {
            return Err("a part of its package is encrypted".to_string());
        }
        let name = part.name().map(|n| n.into_owned()).unwrap_or_default();
        // one byte more than is left says that there are too many
        let read = std::io::copy(&mut part.take(left + 1), &mut std::io::sink())
            .map_err(|e| format!("the part {name} of its package cannot be expanded: {e}"))?;
        if read > left {
            return Err(format!(
                "the parts of its package are more than {most} bytes when they are expanded"
            ));
        }
        left -= read;
    }
    Ok(())
}

/// A picture of PNG. Its reader says whether the picture can be read
/// and of what size it is: it has no text, and a run gives it to a
/// model that embeds an image.
pub struct Png;

impl FileExtractor for Png {
    fn format(&self) -> &'static str {
        "png"
    }

    /// 2 since the engine gives a model no picture of more tokens
    /// than were asked for and reads the points of one itself
    /// (`docs/embedding.md`, "A model of images"): the reader says
    /// of a file what it said, and the vector of the same bytes may
    /// be another, or the file one that is read now or is not. Which
    /// pictures those are only the model says, so every file that
    /// the format names is given to it again, once.
    fn version(&self) -> u64 {
        2
    }

    fn names(&self, path: &str) -> bool {
        ends(path, &[".png"])
    }

    fn begins(&self, first: &[u8]) -> bool {
        first.starts_with(PNG)
    }

    fn whole(&self) -> bool {
        true
    }

    fn most(&self) -> Option<u64> {
        Some(MAX_PICTURE)
    }

    fn extract(&self, bytes: &[u8], _: Limits) -> Result<Extracted, String> {
        let size = picture::size(bytes)?;
        picture::within(size)?;
        Ok(Extracted {
            format: self.format(),
            picture: Some(size),
            ..Extracted::default()
        })
    }
}

/// A picture of JPEG, as one of PNG is.
pub struct Jpeg;

impl FileExtractor for Jpeg {
    fn format(&self) -> &'static str {
        "jpeg"
    }

    /// 2 since the same day and for the same as the reader of PNG.
    /// 3 since the engine makes no points of a file that has a
    /// segment which cannot be read before its first scan, or no
    /// scan (`embed::check`): an index of the number 2 may have the
    /// record of such a file, with a vector of points that were not
    /// read, so every file that the format names is tried again,
    /// once. 4 since it makes none of a file that ends in its frame
    /// or in the head of its first scan, of which an index of the
    /// number 3 may have such a record: every file is tried again,
    /// once.
    fn version(&self) -> u64 {
        4
    }

    fn names(&self, path: &str) -> bool {
        ends(path, &[".jpg", ".jpeg"])
    }

    fn begins(&self, first: &[u8]) -> bool {
        first.starts_with(JPEG)
    }

    fn whole(&self) -> bool {
        true
    }

    fn most(&self) -> Option<u64> {
        Some(MAX_PICTURE)
    }

    fn extract(&self, bytes: &[u8], _: Limits) -> Result<Extracted, String> {
        let size = picture::size(bytes)?;
        picture::within(size)?;
        Ok(Extracted {
            format: self.format(),
            picture: Some(size),
            ..Extracted::default()
        })
    }
}

/// What a ZIP package of Word or of Excel is, by the part it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    /// It has `xl/workbook.xml`: a workbook of Excel.
    Workbook,
    /// It has `word/document.xml`: a document of Word.
    Document,
    /// It has neither.
    Other,
}

/// What the ZIP package of these bytes is, or nothing for bytes that
/// are no ZIP package that can be opened. Only the list of its parts
/// is read. A package that has both parts is a workbook.
pub fn package(bytes: &[u8]) -> Option<Package> {
    let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let has = |name: &str| archive.index_for_name(name).is_some();
    Some(if has("xl/workbook.xml") {
        Package::Workbook
    } else if has("word/document.xml") {
        Package::Document
    } else {
        Package::Other
    })
}

/// The ends of the names of the two packages: which of the two a
/// file is, is what its parts say, and not which of these it has.
const PACKAGES: &[&str] = &[".xlsx", ".docx"];

/// A workbook of Excel, read for the rows of its sheets
/// (`xlsx::sheets`, `xlsx::cut`).
pub struct Xlsx;

impl FileExtractor for Xlsx {
    fn format(&self) -> &'static str {
        "xlsx"
    }

    fn names(&self, path: &str) -> bool {
        ends(path, PACKAGES)
    }

    fn begins(&self, first: &[u8]) -> bool {
        first.starts_with(ZIP)
    }

    fn holds(&self, bytes: &[u8]) -> bool {
        package(bytes) == Some(Package::Workbook)
    }

    fn whole(&self) -> bool {
        true
    }

    fn most(&self) -> Option<u64> {
        Some(MAX_PACKAGE)
    }

    fn extract(&self, bytes: &[u8], limits: Limits) -> Result<Extracted, String> {
        expanded(bytes)?;
        let sheets = xlsx::sheets(bytes).ok_or("it cannot be read as a workbook of Excel")?;
        let (chunks, places) = xlsx::cut(&sheets, limits);
        Ok(Extracted {
            format: self.format(),
            chunks,
            places,
            ..Extracted::default()
        })
    }
}

/// A document of Word, read for its headings, its paragraphs and its
/// tables (`docx::blocks`, `docx::cut`).
pub struct Docx;

impl FileExtractor for Docx {
    fn format(&self) -> &'static str {
        "docx"
    }

    fn names(&self, path: &str) -> bool {
        ends(path, PACKAGES)
    }

    fn begins(&self, first: &[u8]) -> bool {
        first.starts_with(ZIP)
    }

    fn holds(&self, bytes: &[u8]) -> bool {
        package(bytes) == Some(Package::Document)
    }

    fn whole(&self) -> bool {
        true
    }

    fn most(&self) -> Option<u64> {
        Some(MAX_PACKAGE)
    }

    fn extract(&self, bytes: &[u8], limits: Limits) -> Result<Extracted, String> {
        expanded(bytes)?;
        let blocks = docx::blocks(bytes).ok_or("it cannot be read as a document of Word")?;
        let (chunks, places) = docx::cut(&blocks, limits);
        Ok(Extracted {
            format: self.format(),
            chunks,
            places,
            ..Extracted::default()
        })
    }
}

/// The readers of the formats that are no text, in the order they are
/// asked.
pub static READERS: [&dyn FileExtractor; 5] = [&Pdf, &Png, &Jpeg, &Xlsx, &Docx];

/// The readers of this aildb, each by the name of its format with its
/// number, as a manifest keeps them: those of the formats that are
/// no text, and the one of a text. And the reading of a recording
/// or a video, which is none of them and is named as they are, so
/// that an index says whether it knew such a file as what it is;
/// and, in an executable that decodes the pictures of a video, the
/// reading of those.
pub fn versions() -> BTreeMap<String, u64> {
    let visual = cfg!(feature = "video").then(|| {
        (
            super::audio::VISUAL.to_string(),
            super::audio::VISUAL_VERSION,
        )
    });
    let text: &dyn FileExtractor = &Text;
    READERS
        .iter()
        .copied()
        .chain([text])
        .map(|r| (r.format().to_string(), r.version()))
        .chain([(super::audio::READER.to_string(), super::audio::VERSION)])
        .chain(visual)
        .collect()
}

/// The reader that the name and the first bytes of a file choose: the
/// first whose format the path names and the bytes begin, and the one
/// of a text for every other file, also for one that is named as a
/// format and does not begin as it. It is the reader of the file but
/// where the whole of the bytes says another (`of`), and says whether
/// the file is read whole.
pub fn reader(path: &str, first: &[u8]) -> &'static dyn FileExtractor {
    READERS
        .iter()
        .copied()
        .find(|r| r.names(path) && r.begins(first))
        .unwrap_or(&Text)
}

/// The reader of a file whose bytes are these: the first whose format
/// the path names, the bytes begin and the whole of them holds, and
/// the one of a text for every other file.
pub fn of(path: &str, bytes: &[u8]) -> &'static dyn FileExtractor {
    let first = &bytes[..bytes.len().min(FIRST)];
    READERS
        .iter()
        .copied()
        .find(|r| r.names(path) && r.begins(first) && r.holds(bytes))
        .unwrap_or(&Text)
}

/// Whether the path names a file of a format that is no text, by its
/// end: only such a file is opened for its first bytes before it is
/// read.
pub fn named(path: &str) -> bool {
    READERS.iter().any(|r| r.names(path))
}

/// The first bytes of a file, as many as `FIRST` or all it has. One
/// that cannot be read has none: whoever reads it next finds why.
pub fn first(file: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(FIRST);
    match std::fs::File::open(file) {
        Ok(f) => match f.take(FIRST as u64).read_to_end(&mut bytes) {
            Ok(_) => bytes,
            Err(_) => Vec::new(),
        },
        Err(_) => Vec::new(),
    }
}

/// The format that the name of a file says, by its end, or nothing
/// for a name of no format: that of the first reader that the path
/// names, and that of a document for a name that ends as one, which
/// the reader of a workbook names too and is asked before.
fn called(path: &str) -> Option<&'static str> {
    if ends(path, &[".docx"]) {
        return Some(Docx.format());
    }
    READERS.iter().find(|r| r.names(path)).map(|r| r.format())
}

/// Why a file of `bytes` bytes gives nothing, of which the reader
/// that its name and its first bytes chose reads at most `most`. A
/// package is said as one of either kind: which of the two it is,
/// is what its parts say, and they were not looked at.
pub fn over(reader: &dyn FileExtractor, bytes: u64, most: u64) -> String {
    let format = reader.format();
    let what = match format == Xlsx.format() || format == Docx.format() {
        true => "a package of Word or of Excel".to_string(),
        false => format!("a file of {format}"),
    };
    format!("it has {bytes} bytes, and {what} of at most {most} is read")
}

/// Why a file that has the name of a format and neither its bytes nor
/// those of a text gives nothing. The format is the one that the end
/// of the name says, `docx` for a name that ends so. `bytes` is the whole of the file,
/// or what it begins with (`first`) for one that is read in parts,
/// which does not begin as a format that is read whole: a ZIP
/// package is asked for its parts, and is always given whole.
pub fn unlike(path: &str, bytes: &[u8]) -> String {
    let Some(named) = called(path) else {
        return "it is no text".to_string();
    };
    let package = ends(path, PACKAGES);
    if package && bytes.starts_with(COMPOUND) {
        return "it is encrypted with a password, or of the format of Office before 2007"
            .to_string();
    }
    if package && bytes.starts_with(ZIP) {
        return match self::package(bytes) {
            None => "it begins as a ZIP package and cannot be opened as one".to_string(),
            Some(_) => "it is a ZIP package that is neither a workbook nor a document".to_string(),
        };
    }
    format!("it has the name of a file of {named} and does not begin as one")
}

/// What a file gives: what the reader that is chosen for it gives,
/// and what the reader of a text gives of a file that the chosen one
/// cannot read as its format. Nothing for a file that is no text and
/// has the name of no format, which is passed over; and why, for a
/// file of a format that cannot be read, or with the name of one and
/// the bytes of nothing that is read.
pub fn extract(path: &str, bytes: &[u8], limits: Limits) -> Result<Option<Extracted>, String> {
    let chosen = of(path, bytes);
    if chosen.format() == Text.format() {
        return match Text.extract(bytes, limits) {
            Ok(read) => Ok(Some(read)),
            Err(_) if named(path) => Err(unlike(path, bytes)),
            Err(_) => Ok(None),
        };
    }
    match chosen.extract(bytes, limits) {
        Ok(read) => Ok(Some(read)),
        // one that is a text all the same is read as one
        Err(why) => match Text.extract(bytes, limits) {
            Ok(read) => Ok(Some(read)),
            Err(_) => Err(why),
        },
    }
}
