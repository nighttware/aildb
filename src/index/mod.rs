//! The index of a directory: the file `.aildb` in it, made and
//! refreshed from the files of the directory (`docs/index.md`).

pub mod audio;
pub mod chunk;
pub mod docx;
pub mod extract;
pub mod picture;
pub mod repository;
pub mod restore;
#[cfg(feature = "video")]
pub mod scene;
pub mod source;
pub mod speech;
pub mod state;
pub mod tree;
#[cfg(feature = "video")]
pub mod video;
pub mod xlsx;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::embed::{self, Embedder, Kind};
use crate::error::{Error, Result};
use crate::format::bytes::put_f32s;
use crate::format::record::{Record, Value, ValueRef};
use crate::format::rows::Rows;
use crate::format::{Header, MAX_SEGMENTS, Measure, VERSION};
use crate::search::groups::{arrange, count_within, permute, reorder};
use crate::search::score::normalize;
use crate::store::writer::Expected;
use crate::store::writer::lock;
use crate::store::{Found, Index, NewSegment, Payload, Writer, compact_held};
use crate::transcribe::{self, Transcriber};
use chunk::{Chunk, Limits, MAX_FILE};
use extract::{FileExtractor, Modality, Place};
use repository::{Fetched, Origin, REPOSITORY, no_files, of_repository, origin};
use state::{CONFIG, Config, Filed, MANIFEST, Manifest, RULES, Rules};

/// The chunks that are embedded and written before the index is
/// published again: a run that is ended keeps what it published.
pub const BATCH: usize = 1024;
/// The most segments that a file read in parts is written as. A root
/// has at most 65536, and those of a file are of the index together.
pub const FILE_SEGMENTS: u64 = 16384;

/// How many chunks a segment has of a file read in parts that has
/// `chunks` of them: `BATCH`, and more for a file that would be more
/// than `FILE_SEGMENTS` segments so.
pub fn part_chunks(chunks: u64) -> usize {
    usize::try_from(chunks.div_ceil(FILE_SEGMENTS))
        .unwrap_or(usize::MAX)
        .max(BATCH)
}

/// The texts the engine is given at a time.
const TEXTS: usize = 16;
/// The most segments a run leaves: with more, it compacts the file.
pub const SEGMENTS: usize = 16;
/// A segment of fewer records than this is not written in groups.
pub const GROUPED: usize = 1024;

/// What a run is asked for. What is `None` stays as the index has it,
/// or as `docs/index.md` says for an index that is new.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub model: Option<String>,
    /// The projector of a model that embeds images; it is of the
    /// model, so a run that names a model and no projector has none.
    pub projector: Option<String>,
    /// The model of speech, by which what is said in a recording or
    /// a video is heard: a file of whisper.cpp. An empty name is
    /// none, whatever the index had.
    pub speech_model: Option<String>,
    pub document_prefix: Option<String>,
    pub query_prefix: Option<String>,
    pub lines: Option<usize>,
    pub bytes: Option<usize>,
    pub store: Option<bool>,
    pub groups: Option<bool>,
    pub integers: Option<bool>,
    /// How the engine is asked to run, which is not kept, but for
    /// `image_tokens`, the most tokens of a picture: it is of the
    /// configuration, and `None` is what the index has, or 576.
    pub engine: embed::Options,
    /// Set by whoever wants the run to end: it then ends before its
    /// next part, with what it published kept.
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The window of the scenes of the videos that this run reads,
    /// in milliseconds (`scene::Policy`): `None` is `scene::WINDOW_MS`
    /// and 0 is no window. It is not kept, and a video that a run
    /// does not read keeps the scenes it has. It is for
    /// `make eval-media`, which measures the windows beside one
    /// another, and for the tests.
    pub scene_window_ms: Option<u64>,
}

/// The number of the older reader of the pictures that a test says
/// this run reads as, by the point `visual-1`, `visual-2` or
/// `visual-3`: the first cut a scene by the colours of the whole
/// picture, which the test asks for with no window, and the second
/// at a window alone. The scenes of the third are not made, only
/// its number is written: they were those of now but for a scene
/// that ended at a cut.
fn older_visual() -> Option<u64> {
    (1..audio::VISUAL_VERSION).find(|number| crate::hook::fails(&format!("visual-{number}")))
}

/// Whether this executable reads the pictures of a video. A test says
/// that it does not, to make the index that such an executable leaves.
fn decodes() -> bool {
    cfg!(feature = "video") && !crate::hook::fails("no-video")
}

/// The readers of this executable, each with its number.
fn readers() -> BTreeMap<String, u64> {
    let mut readers = extract::versions();
    if !decodes() {
        readers.remove(audio::VISUAL);
    } else if let Some(number) = older_visual() {
        // a test says that it reads the pictures as an older reader
        // did, to make the index of an older executable
        readers.insert(audio::VISUAL.to_string(), number);
    }
    readers
}

/// What a run did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// The files the index is of, and its records.
    pub files: u64,
    pub records: u64,
    /// The files that were new, that had other bytes, that went away
    /// and that were as the index had them.
    pub added: u64,
    pub changed: u64,
    pub removed: u64,
    pub unchanged: u64,
    /// The chunks that were embedded.
    pub embedded: u64,
    /// The names that gave no record: a link, a name that is not
    /// UTF-8, a file that is no text or has nothing but blank lines.
    pub passed_over: u64,
    /// Whether the index was made anew, for another configuration.
    pub rebuilt: bool,
    /// Whether the run wrote the file again as one segment.
    pub compacted: bool,
    /// Whether the run was told to end before it had done everything:
    /// the index is then what it published.
    pub stopped: bool,
    pub git: bool,
    pub bytes: u64,
    /// The files of the index whose bytes it keeps, as they were when
    /// their records were made (`original`).
    pub originals: u64,
    /// The pictures of the index that have no record because its
    /// model embeds no image, whichever run read them.
    pub images_skipped: u64,
    /// The recordings and the videos of the index that have no
    /// record because it has no model of speech, whichever run read
    /// them.
    pub speech_skipped: u64,
    /// The milliseconds of recordings and videos that this run
    /// heard.
    pub transcribed_ms: u64,
    /// The PDF files of the index of which pages were not read, by
    /// their path, whichever run read them.
    pub partial: Vec<Partial>,
    /// The files of the index of a format that has a reader of which
    /// the reader could read nothing, by their path, whichever run
    /// read them: the index has no record of them, and they are
    /// counted in `passed_over` by the run that reads them. A
    /// picture that the engine could not read is one of them.
    pub skipped: Vec<Skipped>,
    /// The recordings and the videos of the index that have records
    /// and of which a track was not read to its end, or not at all,
    /// whichever run read them: one for a model the index has not is
    /// none of them (`speech_skipped`).
    pub incomplete: Vec<Incomplete>,
}

/// A track of a recording or a video that has records, of which
/// not everything is in the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incomplete {
    pub path: String,
    /// `sound` or `pictures`.
    pub track: String,
    /// Why, as a line for a person that follows the path: its codec
    /// is not read, the reading ended before the end of the file, or
    /// packets of it could not be decoded.
    pub reason: String,
}

/// The tracks that were not read to their end, as the sections of
/// the root of an index say them: none for an index that names none.
pub fn incomplete(sections: &BTreeMap<String, Vec<u8>>) -> Result<Vec<Incomplete>> {
    match sections.get(MANIFEST) {
        Some(m) => Ok(incomplete_of(&Rules::decode(m)?)),
        None => Ok(Vec::new()),
    }
}

fn incomplete_of(rules: &Rules) -> Vec<Incomplete> {
    rules
        .incomplete
        .iter()
        .flat_map(|(path, tracks)| {
            tracks.iter().map(|(track, reason)| Incomplete {
                path: path.clone(),
                track: track.clone(),
                reason: reason.clone(),
            })
        })
        .collect()
}

/// A file of which a reader could read nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub path: String,
    /// Why, as a line for a person that follows the path: the file
    /// is corrupt, encrypted, of a kind that is not read or too
    /// large.
    pub reason: String,
}

/// The files of which a reader could read nothing, as the sections of
/// the root of an index say them: none for an index that names none.
pub fn skipped(sections: &BTreeMap<String, Vec<u8>>) -> Result<Vec<Skipped>> {
    match sections.get(MANIFEST) {
        Some(m) => Ok(skipped_of(&Rules::decode(m)?)),
        None => Ok(Vec::new()),
    }
}

fn skipped_of(rules: &Rules) -> Vec<Skipped> {
    rules
        .skipped
        .iter()
        .map(|(path, reason)| Skipped {
            path: path.clone(),
            reason: reason.clone(),
        })
        .collect()
}

/// A PDF file of which the index has not every page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partial {
    pub path: String,
    /// The numbers of the pages that the reader could not read, from
    /// 1 and in their order. A page without text is none of them.
    pub pages: Vec<u64>,
}

/// Whether the sections of a root are those of the index of a
/// directory, whose records have a file and a place in it
/// (`source::of`).
pub fn of_directory(sections: &BTreeMap<String, Vec<u8>>) -> bool {
    sections.contains_key(CONFIG) && sections.contains_key(MANIFEST)
}

/// The PDF files of which pages were not read, as the sections of the
/// root of an index say them: none for an index that names none, as
/// one that is of no directory.
pub fn partial(sections: &BTreeMap<String, Vec<u8>>) -> Result<Vec<Partial>> {
    match sections.get(MANIFEST) {
        Some(m) => Ok(partial_of(&Rules::decode(m)?)),
        None => Ok(Vec::new()),
    }
}

fn partial_of(rules: &Rules) -> Vec<Partial> {
    rules
        .partial
        .iter()
        .map(|(path, pages)| Partial {
            path: path.clone(),
            pages: pages.clone(),
        })
        .collect()
}

/// How far a run is, for whoever shows it.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub files_done: u64,
    pub files: u64,
    pub embedded: u64,
    /// The milliseconds of recordings and videos that the run has
    /// heard: it goes on while a long one is heard, where the other
    /// numbers stay.
    pub transcribed_ms: u64,
}

/// Why an index has not the bytes of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotKept {
    /// The index has no file of that path.
    NoFile,
    /// The file gave no record, and only a file that has one has its
    /// bytes kept.
    NoRecord,
    /// The index keeps neither the data of its records nor the bytes
    /// of its files (`--store off`).
    StoreOff,
    /// The index has the records of the file and not its bytes: an
    /// aildb before 0.4.0 wrote them, or the file was written while
    /// a run read it. The next run keeps them.
    NotYet,
}

impl std::fmt::Display for NotKept {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            NotKept::NoFile => "the index has no file of that path",
            NotKept::NoRecord => "the file gave no record, and the bytes of such a file are not kept",
            NotKept::StoreOff => "the index was made with --store off",
            NotKept::NotYet => {
                "the index has its records and not its bytes, which the next run of aildb index keeps"
            }
        })
    }
}

/// The bytes of a file as an index keeps them, or why it has them
/// not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Original<'a> {
    Kept(Payload<'a>),
    NotKept(NotKept),
}

impl<'a> Original<'a> {
    /// All the bytes, in memory where the index has them in another
    /// form than the file had (`Payload::bytes`), or nothing if it
    /// keeps none.
    pub fn bytes(&self) -> Result<Option<std::borrow::Cow<'a, [u8]>>> {
        match self {
            Original::Kept(payload) => payload.bytes().map(Some),
            Original::NotKept(_) => Ok(None),
        }
    }
}

/// The bytes of the file `path` of the index of a directory, as they
/// were when its records were made: `path` is as the records have
/// it, from the directory and with `/` between its names. They are
/// read where the index is mapped and none is copied, and they are
/// summed before they are given: an index that has other bytes than
/// its root and its list say is an error. The directory is not read, and
/// need not be there.
pub fn original<'a>(index: &'a Index, path: &str) -> Result<Original<'a>> {
    // nothing tells it to end, so it has ended with what it found
    original_until(index, path, None)?
        .ok_or_else(|| Error::invalid("the bytes of a file were not summed to their end"))
}

/// What `original` gives, or nothing where `stop` was set before the
/// bytes were summed to their end: it is asked after each `SUMMED`
/// of them, so whoever waits for the bytes of a long video is not
/// kept for the whole of it once nobody wants them.
pub fn original_until<'a>(
    index: &'a Index,
    path: &str,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Option<Original<'a>>> {
    let (config, manifest) = of_files(index)?;
    original_of(index, (&config, &manifest), path, stop)
}

/// The configuration and the list of the files of the index of a
/// directory.
fn of_files(index: &Index) -> Result<(Config, Manifest)> {
    let sections = &index.root().sections;
    let (Some(config), Some(manifest)) = (sections.get(CONFIG), sections.get(MANIFEST)) else {
        return Err(Error::invalid(
            "the file is no index of a directory, and keeps the bytes of no file",
        ));
    };
    Ok((Config::decode(config)?, Manifest::decode(manifest)?))
}

/// The paths of the files of the index of a directory, in their
/// order, also of those that gave no record.
fn files_of(index: &Index) -> Result<Vec<String>> {
    Ok(of_files(index)?.1.files.into_keys().collect())
}

/// What `original` gives of each file of the index, in the order of
/// their paths.
fn each_original<'a>(
    index: &'a Index,
    each: &mut dyn FnMut(&str, Original<'a>) -> Result<()>,
) -> Result<()> {
    let (config, manifest) = of_files(index)?;
    for path in manifest.files.keys() {
        if let Some(original) = original_of(index, (&config, &manifest), path, None)? {
            each(path, original)?;
        }
    }
    Ok(())
}

fn original_of<'a>(
    index: &'a Index,
    (config, manifest): (&Config, &Manifest),
    path: &str,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Option<Original<'a>>> {
    let told = || stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed));
    let found = |o: Original<'a>| Ok(Some(o));
    let Some(filed) = manifest.files.get(path) else {
        return found(Original::NotKept(NotKept::NoFile));
    };
    let absent = match (config.store, filed.chunks) {
        (false, _) => NotKept::StoreOff,
        (true, 0) => NotKept::NoRecord,
        (true, _) => NotKept::NotYet,
    };
    let Some(named) = index.attachments().get(path) else {
        return found(Original::NotKept(absent));
    };
    // an attachment that the root names where the file has none is
    // what a compaction by an aildb before 0.4.0 leaves, which writes
    // version 1 alone. Anything else that cannot be read is damage
    let first = index.header().version == VERSION;
    if first && !index.has(named) {
        return found(Original::NotKept(absent));
    }
    let payload = index.attachment(path).map_err(|e| {
        Error::invalid(format!(
            "the bytes that the index keeps of {path} cannot be read: {e}"
        ))
    })?;
    let Some(payload) = payload else {
        return found(Original::NotKept(absent));
    };
    // the two sums of the bytes, a part at a time
    let mut crc = crc32fast::Hasher::new();
    let mut sum = Sha256::new();
    let mut pieces = payload.pieces();
    loop {
        if told() {
            return Ok(None);
        }
        let part = pieces.next_piece().map_err(|e| {
            Error::invalid(format!(
                "the bytes that the index keeps of {path} cannot be read: {e}"
            ))
        })?;
        let Some(part) = part else {
            break;
        };
        crc.update(part);
        sum.update(part);
    }
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if crc.finalize() != named.crc {
        return Err(Error::invalid(format!(
            "the bytes that the index keeps of {path} have another CRC-32 than its root says"
        )));
    }
    // bytes of the file as it was before its records were made
    // again, which a run of an aildb before 0.4.0 leaves. Its rules
    // are older, and stay so in an index that is then compressed
    if payload.len() != filed.bytes || sum != filed.sha256 {
        let rules = index.root().sections.get(MANIFEST);
        let older = rules.map_or(Ok(true), |m| Rules::decode(m).map(|r| r.number < 3))?;
        if first || older {
            return found(Original::NotKept(NotKept::NotYet));
        }
        return Err(Error::invalid(format!(
            "the bytes that the index keeps of {path} are not those its records were made of"
        )));
    }
    found(Original::Kept(payload))
}

/// The bytes that are summed between two looks at what tells a sum
/// to end.
const SUMMED: usize = 1 << 20;

/// The SHA-256 of what `source` gives from where it is to its end,
/// in hexadecimal, which is read as it is summed and not held; or
/// nothing where `stop` was set before the end, which is asked after
/// each `SUMMED` bytes. It is how a program that shows a file of a
/// directory knows that the file is the one an index was made of
/// (`Filed::sha256`), from the file that it then reads.
pub fn sum_until(
    source: &mut dyn std::io::Read,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> std::io::Result<Option<String>> {
    let mut sum = Sha256::new();
    let mut part = vec![0u8; SUMMED];
    loop {
        if stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed)) {
            return Ok(None);
        }
        let mut got = 0;
        while got < part.len() {
            match source.read(&mut part[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        sum.update(&part[..got]);
        if got < part.len() {
            break;
        }
    }
    Ok(Some(
        sum.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    ))
}

pub fn index_path(dir: &Path) -> PathBuf {
    dir.join(tree::INDEX)
}

/// The file of the index at `place`: that of a directory, or the file
/// itself, as the index of a repository is and one that was moved.
fn file_at(place: &Path) -> PathBuf {
    match place.is_dir() {
        true => index_path(place),
        false => place.to_path_buf(),
    }
}

fn now() -> i128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i128)
}

/// The bytes of originals that a run keeps before it publishes them,
/// where it keeps those of files whose records the index has
/// already: 256 MiB.
const ORIGINALS: u64 = 256 << 20;

/// What is read of a file, summed as it is read.
struct Summed<R> {
    from: R,
    sum: Sha256,
}

impl<R: std::io::Read> std::io::Read for Summed<R> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let n = self.from.read(to)?;
        self.sum.update(&to[..n]);
        Ok(n)
    }
}

/// The bytes of `file` kept in the index as the original of `path`,
/// in the place of what it kept of it, and whether they were: they
/// are kept only if they are the bytes the run read, those of the
/// length and of the sum that `filed` has. Of a file that is another
/// by now, or went away, the index keeps no original, and the next
/// run finds the file changed, or without its original, and reads
/// it. The bytes are copied from the file as they are summed, and
/// none is kept in memory.
fn keep(writer: &mut Writer, file: &Path, path: &str, filed: &Filed) -> Result<bool> {
    use std::io::Read;
    writer.detach(path);
    let from = match std::fs::File::open(file) {
        Ok(from) => from,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
    };
    let mark = writer.mark();
    let mut from = Summed {
        from,
        sum: Sha256::new(),
    };
    let same = match writer.attach(path, filed.bytes, &mut from) {
        Ok(()) => {
            // no byte more than it had, and the sum it had
            let mut one = [0u8; 1];
            let ended = loop {
                match from.from.read(&mut one) {
                    Ok(n) => break n == 0,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
                }
            };
            let sum: String = from
                .sum
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            ended && sum == filed.sha256
        }
        // it ended before the bytes it had
        Err(Error::Invalid(_)) => false,
        Err(e) => return Err(e),
    };
    if !same {
        writer.back_to(&mark)?;
    }
    Ok(same)
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The identity of the model `model`: the SHA-256 of its file, its
/// length and its time. `known` is what an index has of a model; if
/// the file has that length and that time it is not read again.
fn identify(model: &str, known: Option<&Config>) -> Result<(String, u64, i128)> {
    #[cfg(feature = "fake-embedder")]
    if model.starts_with("fake:") || model.starts_with("fake-images:") {
        return Ok((model.to_string(), 0, 0));
    }
    // what the index has of the file of the model, before the sum
    // of a projector
    let known = known
        .filter(|k| k.model == model)
        .map(|k| (sum_of(&k.model_sha256, 0), k.model_bytes, k.model_modified));
    identify_file("model", model, known)
}

/// The sum of the model, 0, or of its projector, 1, in the identity
/// of a model: the two with a `+` between them, or the first alone.
fn sum_of(identity: &str, which: usize) -> &str {
    identity.split('+').nth(which).unwrap_or("")
}

/// The SHA-256, the length and the time of the file `name`, which is
/// read only if it has not the length and the time that are `known`
/// of it with its sum.
fn identify_file(
    what: &str,
    name: &str,
    known: Option<(&str, u64, i128)>,
) -> Result<(String, u64, i128)> {
    let path = Path::new(name);
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::Embedding(format!("cannot read the {what} {name}: {e}")))?;
    let (bytes, modified) = (meta.len(), tree::modified(&meta));
    if let Some((sum, had, when)) = known
        && had == bytes
        && when == modified
        && !sum.is_empty()
    {
        return Ok((sum.to_string(), bytes, modified));
    }
    let sum = embed::file_sha256(path)
        .map_err(|e| Error::Embedding(format!("cannot read the {what} {name}: {e}")))?;
    Ok((sum, bytes, modified))
}

/// The identity of a model whose sum is `model_sum` with the
/// projector `projector`, which is none if it is empty, and the
/// length and the time of the projector: the two sums with a `+`
/// between them, so that the two files are one model.
fn identify_with(
    model_sum: String,
    projector: &str,
    known: Option<&Config>,
) -> Result<(String, u64, i128)> {
    if projector.is_empty() {
        return Ok((model_sum, 0, 0));
    }
    let known = known.filter(|k| k.projector == projector).map(|k| {
        (
            sum_of(&k.model_sha256, 1),
            k.projector_bytes,
            k.projector_modified,
        )
    });
    let (sum, bytes, modified) = identify_file("projector", projector, known)?;
    Ok((format!("{model_sum}+{sum}"), bytes, modified))
}

/// The identity of the model of speech `model`, which is none if it
/// is empty: the SHA-256 of its file, its length and its time, the
/// file read only if it is not as `known` has it.
fn identify_speech(model: &str, known: Option<&Config>) -> Result<(String, u64, i128)> {
    if model.is_empty() {
        return Ok((String::new(), 0, 0));
    }
    #[cfg(feature = "fake-embedder")]
    if model.starts_with("fake-speech:") {
        return Ok((model.to_string(), 0, 0));
    }
    let known = known
        .filter(|k| k.speech_model == model)
        .map(|k| (k.speech_sha256.as_str(), k.speech_bytes, k.speech_modified));
    identify_file("model of speech", model, known)
}

/// The configuration of a run: that of the index, changed by what the
/// options name.
fn configure(old: Option<&Config>, options: &Options) -> Result<Config> {
    let model = match (&options.model, old) {
        (Some(m), _) => m.clone(),
        (None, Some(c)) => c.model.clone(),
        (None, None) => {
            return Err(Error::Usage(
                "a directory that has no index needs a model: -m FILE".into(),
            ));
        }
    };
    let (model_sha256, model_bytes, model_modified) = identify(&model, old)?;
    // the projector is of the model: a run that names a model has
    // the projector it names, or none
    let projector = match (&options.projector, &options.model, old) {
        (Some(p), _, _) => p.clone(),
        (None, None, Some(c)) => c.projector.clone(),
        _ => String::new(),
    };
    let (model_sha256, projector_bytes, projector_modified) =
        identify_with(model_sha256, &projector, old)?;
    let speech_model = match (&options.speech_model, old) {
        (Some(m), _) => m.clone(),
        (None, Some(c)) => c.speech_model.clone(),
        (None, None) => String::new(),
    };
    let (speech_sha256, speech_bytes, speech_modified) = identify_speech(&speech_model, old)?;
    let limits = Limits {
        lines: options
            .lines
            .unwrap_or(old.map_or(Limits::default().lines, |c| c.limits.lines)),
        bytes: options
            .bytes
            .unwrap_or(old.map_or(Limits::default().bytes, |c| c.limits.bytes)),
    };
    if limits.lines == 0 || limits.bytes < 64 || limits.bytes > 1 << 16 {
        return Err(Error::Usage(
            "a chunk has at least 1 line and 64 to 65536 bytes".into(),
        ));
    }
    let text = |given: &Option<String>, kept: fn(&Config) -> &String| {
        given
            .clone()
            .unwrap_or_else(|| old.map(|c| kept(c).clone()).unwrap_or_default())
    };
    let image_tokens =
        embed::image_tokens(options.engine.image_tokens.or(old.map(|c| c.image_tokens)))?;
    Ok(Config {
        model,
        model_sha256,
        model_bytes,
        model_modified,
        projector,
        projector_bytes,
        projector_modified,
        speech_model,
        speech_sha256,
        speech_bytes,
        speech_modified,
        image_tokens,
        document_prefix: text(&options.document_prefix, |c| &c.document_prefix),
        query_prefix: text(&options.query_prefix, |c| &c.query_prefix),
        limits,
        store: options.store.unwrap_or(old.is_none_or(|c| c.store)),
        groups: options.groups.unwrap_or(old.is_none_or(|c| c.groups)),
        integers: options.integers.unwrap_or(old.is_some_and(|c| c.integers)),
    })
}

/// The configuration and the manifest that the root of an index has.
pub fn state(sections: &BTreeMap<String, Vec<u8>>, path: &Path) -> Result<(Config, Manifest)> {
    match (sections.get(CONFIG), sections.get(MANIFEST)) {
        (Some(c), Some(m)) => Ok((Config::decode(c)?, Manifest::decode(m)?)),
        _ => Err(Error::invalid(format!(
            "{} is no index of a directory: aildb index did not write it",
            path.display()
        ))),
    }
}

/// A file that is to be embedded.
struct Todo {
    path: String,
    filed: Filed,
    /// What its records say as `language`: the format of the reader
    /// that gave its chunks, and for a text what the end of its path
    /// names.
    language: &'static str,
    chunks: Vec<Chunk>,
    /// The place of each chunk, for a format that has places.
    places: Vec<Place>,
    /// The pages of a PDF file that were not read.
    unread: Vec<u64>,
    /// Why a reader could read nothing of it.
    skipped: Option<String>,
    /// Whether it is a picture that the model of the index does not
    /// embed.
    picture: bool,
    /// The format of a recording or a video that the run hears: its
    /// chunks are known when it has been, and it is alone in its
    /// batch.
    media: Option<&'static str>,
    /// Whether it is a recording or a video that is not heard, since
    /// the index has no model of speech; a video may be read for
    /// its scenes all the same.
    recording: bool,
    /// Whether it is a video that is read for its scenes: the index
    /// has a model of images and the executable decodes one.
    #[cfg(feature = "video")]
    shown: bool,
    /// Whether it is read for its scenes alone: the index has what
    /// is said in these bytes, and those records stay.
    seen_only: bool,
    new: bool,
    /// Whether it is read in parts when it is embedded: `chunks` is
    /// empty then.
    long: bool,
}

impl Todo {
    /// These chunks of the file, which are all of them, or those of
    /// a text that is read in parts, which has no places.
    fn of<'a>(&'a self, chunks: &'a [Chunk]) -> Of<'a> {
        Of {
            path: &self.path,
            language: self.language,
            chunks,
            places: &self.places,
            sha256: &self.filed.sha256,
            images: &[],
        }
    }

    /// These chunks of what is said in it, a recording or a video of
    /// the format `format`, each with its interval.
    fn heard<'a>(
        &'a self,
        format: &'static str,
        chunks: &'a [Chunk],
        places: &'a [Place],
    ) -> Of<'a> {
        Of {
            path: &self.path,
            language: format,
            chunks,
            places,
            sha256: &self.filed.sha256,
            images: &[],
        }
    }

    /// These scenes of it, a video of the format `format`, each
    /// with its interval and its frame.
    #[cfg(feature = "video")]
    fn seen<'a>(
        &'a self,
        format: &'static str,
        chunks: &'a [Chunk],
        places: &'a [Place],
        images: &'a [Vec<u8>],
    ) -> Of<'a> {
        Of {
            images,
            ..self.heard(format, chunks, places)
        }
    }
}

/// The block of the segment of a record and its place in it, for
/// each record of a path.
type Places = BTreeMap<String, Vec<(u64, u64)>>;

/// Where the records of each path in `paths` are. Of a path in
/// `seen` only the records of its scenes are given, and the others
/// are counted in the second map.
fn places(
    path: &Path,
    paths: &BTreeSet<String>,
    seen: &BTreeSet<&str>,
) -> Result<(Places, BTreeMap<String, u64>)> {
    let mut out: Places = BTreeMap::new();
    let mut stay: BTreeMap<String, u64> = BTreeMap::new();
    if paths.is_empty() {
        return Ok((out, stay));
    }
    let index = Index::open(path)?;
    for s in index.segments() {
        let records = index.records(s)?;
        for i in 0..records.len() {
            if s.is_removed(i as u64) {
                continue;
            }
            let record = records.get(i)?;
            if let Some(ValueRef::Text(p)) = record.field("path")
                && paths.contains(p)
            {
                if seen.contains(p)
                    && record.field("modality") != Some(ValueRef::Text(Modality::Visual.name()))
                {
                    *stay.entry(p.to_string()).or_default() += 1;
                    continue;
                }
                out.entry(p.to_string())
                    .or_default()
                    .push((s.reference.offset, i as u64));
            }
        }
    }
    Ok((out, stay))
}

fn take_out(writer: &mut Writer, places: &[(u64, u64)]) -> Result<()> {
    for &(offset, record) in places {
        let segment = writer
            .root()
            .segments
            .iter()
            .position(|s| s.offset == offset)
            .ok_or_else(|| Error::invalid("a segment of the index went away during the run"))?;
        writer.remove(segment, record, 1)?;
    }
    Ok(())
}

/// The chunks of a file that are embedded together, and what their
/// records say of the file.
struct Of<'a> {
    path: &'a str,
    language: &'static str,
    chunks: &'a [Chunk],
    places: &'a [Place],
    /// The sum of the bytes of the file as the run read it: a
    /// picture is read again when it is embedded, and is embedded
    /// only if it has that sum.
    sha256: &'a str,
    /// For the scenes of a video, the frame of each chunk as a file
    /// of PNG, which is what is embedded of it; empty otherwise.
    images: &'a [Vec<u8>],
}

/// The tracks of a recording or a video, as `Incomplete` names them.
const SOUND: &str = "sound";
#[cfg(feature = "video")]
const PICTURES: &str = "pictures";

/// The pictures of a list of files that have no record because the
/// model of the index embeds no image: those a reader read as a
/// picture, which the list names. The name of a file alone says
/// nothing: a text without a chunk may have the name of a picture.
fn without_image(manifest: &Manifest, rules: &Rules, config: &Config) -> u64 {
    if config.images() {
        return 0;
    }
    rules
        .pictures
        .iter()
        .filter(|path| manifest.files.contains_key(*path))
        .count() as u64
}

/// The recordings and the videos of a list of files that have no
/// record because the index has no model of speech.
fn without_speech(manifest: &Manifest, rules: &Rules, config: &Config) -> u64 {
    if config.speech() {
        return 0;
    }
    rules
        .recordings
        .iter()
        .filter(|path| manifest.files.contains_key(*path))
        .count() as u64
}

/// The length and the SHA-256 of a file, which is read as it is
/// summed and not held.
fn summed(file: &Path) -> std::io::Result<(u64, String)> {
    let mut from = Summed {
        from: std::fs::File::open(file)?,
        sum: Sha256::new(),
    };
    let bytes = std::io::copy(&mut from, &mut std::io::sink())?;
    let sum = from.sum.finalize();
    Ok((bytes, sum.iter().map(|b| format!("{b:02x}")).collect()))
}

/// The scenes of a video that are embedded and written together,
/// each with its frame: 16, as the pictures of a batch are.
#[cfg(feature = "video")]
const SCENES: usize = BATCH / PICTURE;

/// Why a file is said among those that were not read when the
/// engine could not read it as a picture: what the engine said, as
/// a line for a person that follows the path.
fn unread_picture(why: &str) -> String {
    format!("it begins as a picture and is not read as one: {why}")
}

/// Whether a text that is read in parts, and that was read with the
/// sum `sha256`, is cut otherwise than the reader of texts cut it
/// before its number 3: the file is read for the chunks of each of
/// the two cuts, of which none is held, and their lines and lengths
/// are summed and compared. A file that is another by then is said to be cut
/// otherwise, and is read again by the run that embeds it.
fn recut_long(file: &Path, limits: Limits, sha256: &str) -> Result<bool> {
    let lines = |least: usize| -> Result<Option<(chunk::Streamed, String)>> {
        let from = match std::fs::File::open(file) {
            Ok(from) => from,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
        };
        let mut sum = Sha256::new();
        let read = chunk::stream_with(from, file, limits, least, &mut |c| {
            sum.update((c.start as u64).to_le_bytes());
            sum.update((c.end as u64).to_le_bytes());
            sum.update((c.text.len() as u64).to_le_bytes());
            Ok(true)
        })?;
        let sum = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Ok(Some((read, sum)))
    };
    let (Some(now), Some(before)) = (lines(chunk::LEAST_WORDS)?, lines(0)?) else {
        return Ok(true);
    };
    Ok(now.0.sha256 != sha256 || before.0.sha256 != sha256 || now.1 != before.1)
}

/// What a picture counts as among the chunks of a batch: a run
/// publishes after 16 pictures or so, since a picture takes a model
/// as long as many chunks of text.
const PICTURE: usize = BATCH / 16;

/// What the chunks of a file count as in a batch.
fn weight(t: &Todo) -> usize {
    match t.places.first() {
        Some(Place::Picture { .. }) => PICTURE,
        _ => t.chunks.len(),
    }
}

/// What a text is said to be in: what the end of its path names,
/// but the format of a reader. A text that has the name of a PDF
/// file is said as a text, since `pdf` says that the reader of PDF
/// files gave the record and that its place is a page
/// (`source::of`).
fn language_of(format: &'static str, path: &str) -> &'static str {
    if format != extract::Text.format() {
        return format;
    }
    match chunk::language(path) {
        named if named == extract::Pdf.format() => format,
        named => named,
    }
}

/// What embeds the chunks of files and writes them as a segment.
struct Part<'a, 'e> {
    engine: Option<&'a mut (dyn Embedder + 'e)>,
    writer: &'a mut Writer,
    config: &'a Config,
    dimension: usize,
    stop: Option<&'a std::sync::atomic::AtomicBool>,
    files_done: u64,
    files: u64,
    /// The directory, from which a picture is read when it is
    /// embedded, and the paths of the pictures that were not the
    /// bytes the run had read, which have no record.
    dir: &'a Path,
    missed: Vec<String>,
    /// The paths of the pictures that the engine could not read,
    /// each with why: they have no record, and the model was not
    /// asked for them.
    unread: Vec<(String, String)>,
}

impl Part<'_, '_> {
    /// The chunks of `files`, each with its path, embedded and added
    /// to the writer as one segment, which is of the index at its next
    /// publication. `false` says that the run was told to end: nothing
    /// was added then, and the chunks are embedded again by the next
    /// run.
    fn add(
        &mut self,
        files: &[Of],
        summary: &mut Summary,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<bool> {
        let (config, dimension) = (self.config, self.dimension);
        let count = files.iter().map(|f| f.chunks.len()).sum();
        let engine = self
            .engine
            .as_deref_mut()
            .ok_or_else(|| Error::Embedding("the engine was not loaded".into()))?;
        let mut records = Vec::with_capacity(count);
        let mut texts: Vec<&str> = Vec::with_capacity(count);
        // for each record, the path and the sum of a picture, and
        // nothing for a chunk of text
        let mut pictures: Vec<Option<(&str, &str)>> = Vec::with_capacity(count);
        // and the path and the frame of a scene of a video
        let mut frames: Vec<Option<(&str, &[u8])>> = Vec::with_capacity(count);
        for f in files {
            let path = f.path;
            for (i, c) in f.chunks.iter().enumerate() {
                let place = f.places.get(i);
                if let Some(Place::Picture { width, height }) = place {
                    // a picture is one record of the name of its
                    // path, without lines
                    records.push(
                        Record::new(path.to_string())
                            .with("path", Value::Text(path.to_string()))
                            .with("language", Value::Text(f.language.to_string()))
                            .with("width", Value::Integer(i64::from(*width)))
                            .with("height", Value::Integer(i64::from(*height))),
                    );
                    texts.push(&c.text);
                    pictures.push(Some((path, f.sha256)));
                    frames.push(None);
                    continue;
                }
                pictures.push(None);
                frames.push(match place {
                    Some(Place::Interval {
                        modality: Modality::Visual,
                        ..
                    }) => f.images.get(i).map(|frame| (path, frame.as_slice())),
                    _ => None,
                });
                let name = match place {
                    None => format!("{}:{}-{}", path, c.start, c.end),
                    // a picture was a record above
                    Some(Place::Picture { .. }) => continue,
                    Some(Place::Interval {
                        modality,
                        start_ms,
                        end_ms,
                        ..
                    }) => format!("{path}:{}:{start_ms}-{end_ms}", modality.name()),
                    Some(Place::Cells { sheet, cells }) => format!("{path}:{sheet}!{cells}"),
                    Some(Place::Blocks { table: None, .. }) => {
                        format!("{}:{}-{}", path, c.start, c.end)
                    }
                    Some(Place::Blocks {
                        table: Some((_, first, last)),
                        ..
                    }) => format!("{}:{}-{}:{first}-{last}", path, c.start, c.end),
                };
                let mut record = Record::new(name).with("path", Value::Text(path.to_string()));
                // an interval is said in milliseconds, and has
                // neither lines nor blocks
                if !matches!(place, Some(Place::Interval { .. })) {
                    record = record
                        .with("start", Value::Integer(c.start as i64))
                        .with("end", Value::Integer(c.end as i64));
                }
                record = record.with("language", Value::Text(f.language.to_string()));
                match place {
                    None | Some(Place::Picture { .. }) => {}
                    Some(Place::Interval {
                        modality,
                        start_ms,
                        end_ms,
                        frame_ms,
                    }) => {
                        record = record
                            .with("modality", Value::Text(modality.name().to_string()))
                            .with("start_ms", Value::Integer(*start_ms as i64))
                            .with("end_ms", Value::Integer(*end_ms as i64));
                        if let Some(frame_ms) = frame_ms {
                            record = record.with("frame_ms", Value::Integer(*frame_ms as i64));
                        }
                    }
                    Some(Place::Cells { sheet, cells }) => {
                        record = record
                            .with("sheet", Value::Text(sheet.clone()))
                            .with("cells", Value::Text(cells.clone()));
                    }
                    Some(Place::Blocks { heading, table }) => {
                        if !heading.is_empty() {
                            record = record.with("heading", Value::Text(heading.clone()));
                        }
                        if let Some((number, first, last)) = table {
                            record = record
                                .with("table", Value::Integer(*number as i64))
                                .with("first_row", Value::Integer(i64::from(*first)))
                                .with("last_row", Value::Integer(i64::from(*last)));
                        }
                    }
                }
                records.push(record);
                texts.push(&c.text);
            }
        }
        let mut vectors: Vec<f32> = Vec::with_capacity(count * dimension);
        let told = |stop: Option<&std::sync::atomic::AtomicBool>| {
            stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
        };
        // the records in their order: the chunks of text that follow
        // one another a few at a time, and a picture alone
        let mut kept = vec![true; records.len()];
        let mut at = 0;
        while at < records.len() {
            if told(self.stop) {
                return Ok(false);
            }
            let got = match (frames[at], pictures[at]) {
                (Some((path, frame)), _) => {
                    at += 1;
                    engine.embed_images(&[frame]).map_err(|e| match e {
                        Error::Embedding(why) => Error::Embedding(format!("{path}: {why}")),
                        other => other,
                    })?
                }
                (None, Some((path, sum))) => {
                    // the bytes of the picture as the file has them
                    // now: other bytes than were read are no picture
                    // of this run, which the next one reads
                    let file = self.dir.join(path);
                    let bytes = match std::fs::read(&file) {
                        Ok(bytes) if sha256(&bytes) == sum => Some(bytes),
                        Ok(_) => None,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                        Err(e) => {
                            return Err(Error::io(format!("cannot read {}", file.display()), e));
                        }
                    };
                    at += 1;
                    match bytes.map(|bytes| engine.embed_images(&[&bytes])) {
                        Some(Ok(got)) => got,
                        // the head of the file said a picture, and
                        // the engine makes none of its bytes: the
                        // file is said and the run goes on
                        Some(Err(Error::Image(why))) => {
                            kept[at - 1] = false;
                            self.unread.push((path.to_string(), unread_picture(&why)));
                            continue;
                        }
                        Some(Err(Error::Embedding(why))) => {
                            return Err(Error::Embedding(format!("{path}: {why}")));
                        }
                        Some(Err(other)) => return Err(other),
                        None => {
                            kept[at - 1] = false;
                            self.missed.push(path.to_string());
                            continue;
                        }
                    }
                }
                (None, None) => {
                    let mut end = at;
                    while end < records.len()
                        && end - at < TEXTS
                        && pictures[end].is_none()
                        && frames[end].is_none()
                    {
                        end += 1;
                    }
                    let prefixed: Vec<String> = texts[at..end]
                        .iter()
                        .map(|t| format!("{}{t}", config.document_prefix))
                        .collect();
                    let refs: Vec<&str> = prefixed.iter().map(String::as_str).collect();
                    let got = engine.embed(&refs, Kind::Document)?;
                    if got.len() != refs.len() {
                        return Err(Error::Embedding(
                            "the engine gave other vectors than it was asked for".into(),
                        ));
                    }
                    at = end;
                    got
                }
            };
            if got.is_empty() || got.iter().any(|v| v.len() != dimension) {
                return Err(Error::Embedding(
                    "the engine gave other vectors than it was asked for".into(),
                ));
            }
            summary.embedded += got.len() as u64;
            for mut v in got {
                normalize(&mut v).map_err(|e| Error::Embedding(e.to_string()))?;
                vectors.extend_from_slice(&v);
            }
            progress(Progress {
                files_done: self.files_done,
                files: self.files,
                embedded: summary.embedded,
                transcribed_ms: summary.transcribed_ms,
            });
        }
        // the pictures that were not embedded have no record
        if kept.iter().any(|k| !k) {
            let mut keep = kept.iter();
            records.retain(|_| keep.next().copied().unwrap_or(true));
            let mut keep = kept.iter();
            texts.retain(|_| keep.next().copied().unwrap_or(true));
        }
        let count = records.len();
        if count == 0 {
            return Ok(true);
        }
        let mut bytes = Vec::with_capacity(vectors.len() * 4);
        put_f32s(&mut bytes, &vectors);
        drop(vectors);
        let mut data: Vec<&[u8]> = texts.iter().map(|t| t.as_bytes()).collect();
        let mut groups = None;
        if config.groups && count >= GROUPED {
            let arranged = arrange(
                &Rows::whole(dimension * 4, &bytes),
                dimension,
                // as many groups as the index it joins asks for
                count_within(count, self.writer.root().live() as usize + count),
                Measure::Cosine,
                // a part of a run is few records: their numbers
                // are in memory
                None,
            )?;
            let order = arranged.order.to_vec();
            permute(&mut bytes, dimension * 4, &order);
            records = reorder(records, &order);
            data = reorder(data, &order);
            groups = Some(arranged.part);
        }
        self.writer.add(&NewSegment {
            vectors: &[&bytes],
            records: &records,
            data: config.store.then_some(&data),
            integers: config.integers,
            groups: groups.as_deref(),
        })?;
        Ok(true)
    }
}

/// The index of `dir` made, or refreshed for what changed in the
/// directory since its last run.
pub fn run(dir: &Path, options: &Options, progress: &mut dyn FnMut(Progress)) -> Result<Summary> {
    run_with(dir, options, None, progress)
}

/// An engine that is loaded already, and the SHA-256 of its model as
/// the configuration of an index says it.
pub struct Loaded<'a> {
    pub model_sha256: &'a str,
    pub engine: &'a mut dyn Embedder,
}

/// What a run says of `index` if it is as its files are, or
/// nothing if `options` ask for another configuration than it has, if
/// this executable has other readers than the one that wrote it, as
/// one of the same version built otherwise has, if a file waits to
/// be read again, or if the index does not say all that is said here.
fn as_it_is(index: &Index, options: &Options) -> Result<Option<Summary>> {
    let (config, manifest, rules) = listed_by(index)?;
    if configure(Some(&config), options)? != config
        || rules.number != RULES
        || rules.readers != readers()
        || !rules.stale.is_empty()
        || no_files(&index.root().sections)?.is_none()
    {
        return Ok(None);
    }
    told(index, &config, &manifest, &rules).map(Some)
}

/// What a run that changes nothing says of an index.
fn standing(index: &Index) -> Result<Summary> {
    let (config, manifest, rules) = listed_by(index)?;
    told(index, &config, &manifest, &rules)
}

/// The configuration, the list of the files and what it says of them.
fn listed_by(index: &Index) -> Result<(Config, Manifest, Rules)> {
    let (config, manifest) = of_files(index)?;
    let rules = match index.root().sections.get(MANIFEST) {
        Some(m) => Rules::decode(m)?,
        None => Rules::default(),
    };
    Ok((config, manifest, rules))
}

fn told(index: &Index, config: &Config, manifest: &Manifest, rules: &Rules) -> Result<Summary> {
    Ok(Summary {
        files: manifest.files.len() as u64,
        records: index.root().live(),
        unchanged: manifest.files.len() as u64,
        // as a run counts them: the files without a record, and the
        // names of the commit that are no file
        passed_over: manifest.files.values().filter(|f| f.chunks == 0).count() as u64
            + no_files(&index.root().sections)?.unwrap_or(0),
        git: true,
        bytes: index.end() + index.tail(),
        originals: index.attachments().len() as u64,
        images_skipped: without_image(manifest, rules, config),
        speech_skipped: without_speech(manifest, rules, config),
        partial: partial_of(rules),
        skipped: skipped_of(rules),
        incomplete: incomplete_of(rules),
        ..Summary::default()
    })
}

/// The writer of a run: one that appends to the index, or the lock
/// alone until the header of a new file is known.
enum Held {
    Append(Box<Writer>),
    New(crate::store::writer::Lock),
}

/// `run` with an engine that is loaded already, if `given` is one. It
/// is used if its model is the one of the run, which is known only
/// under the lock: another run may have made the index again with
/// another model since the caller read its configuration. Otherwise,
/// and without it, the model is loaded when there is something to
/// embed.
pub fn run_with(
    dir: &Path,
    options: &Options,
    given: Option<Loaded>,
    progress: &mut dyn FnMut(Progress),
) -> Result<Summary> {
    run_at(dir, &index_path(dir), None, options, given, progress)
}

/// `run_with` for an index that is the file `path`, wherever it is,
/// and that says it is of the repository of `fetched`, if there is
/// one. An index that is of something else is not written.
fn run_at(
    dir: &Path,
    path: &Path,
    fetched: Option<&Fetched>,
    options: &Options,
    given: Option<Loaded>,
    progress: &mut dyn FnMut(Progress),
) -> Result<Summary> {
    let started = now();
    let meta = std::fs::metadata(dir)
        .map_err(|e| Error::io(format!("cannot read {}", dir.display()), e))?;
    if !meta.is_dir() {
        return Err(Error::Usage(format!("{} is no directory", dir.display())));
    }
    // the lock is taken before the index is read and held to the end
    // of the run, by the writer that appends or by the one of a new
    // file: no other run writes between what this one read and what
    // it publishes
    let lock = lock(path)?;
    // the records and the originals the index has before this run
    // publishes
    let mut had_records = 0;
    let mut had_originals = 0;
    let mut had_origin = None;
    // the file that is read, which is the one that is written or that
    // the new one is put in the place of
    let mut expected = Expected::Nothing;
    // the version of the format it has, which a file that is put in
    // its place has too
    let mut version = None;
    // the originals it names whose bytes cannot be asked for: each is
    // kept again from its file
    let mut damaged: BTreeSet<String> = BTreeSet::new();
    let old = match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => {
            let (found, index) = Found::open(path)?;
            expected = Expected::This(found);
            version = Some(index.header().version);
            damaged = index
                .attachments()
                .keys()
                .filter(|name| index.attachment(name).is_err())
                .cloned()
                .collect();
            had_records = index.root().live();
            had_originals = index.attachments().len() as u64;
            let sections = &index.root().sections;
            match (fetched, origin(sections)?) {
                (Some(fetched), _) => fetched.may_write(path)?,
                // its files are nowhere else, and are not those of
                // the directory it lies in
                (None, Some(o)) => {
                    return Err(Error::Usage(format!(
                        "{} is the index of the repository {}, which -r refreshes, and not of a directory",
                        path.display(),
                        o.url
                    )));
                }
                (None, None) => {}
            }
            had_origin = sections.get(REPOSITORY).cloned();
            let (config, manifest) = state(sections, path)?;
            // `state` found the manifest
            let rules = sections
                .get(MANIFEST)
                .map_or(Ok(Rules::default()), |m| Rules::decode(m))?;
            Some((config, manifest, rules))
        }
        Ok(_) => {
            return Err(Error::invalid(format!(
                "{} is no regular file",
                path.display()
            )));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(fetched) = fetched {
                fetched.may_make(path)?;
            }
            None
        }
        Err(e) => return Err(Error::io(format!("cannot look at {}", path.display()), e)),
    };
    let config = configure(old.as_ref().map(|(c, _, _)| c), options)?;
    let mut summary = Summary::default();
    // the root says the commit once every file of it is in the index
    let said = |done: bool, no_files: u64| {
        fetched.map(|f| {
            let o = f.origin;
            let commit = if done {
                o.commit.clone()
            } else {
                String::new()
            };
            Origin {
                commit,
                ..o.clone()
            }
            .encode(no_files)
        })
    };
    let (held, mut manifest, mut rules) = match &old {
        Some((c, m, r)) if c.same_records(&config) => {
            let writer = match &expected {
                Expected::This(found) => Writer::append_read(path, lock, found)?,
                _ => Writer::append_held(path, lock)?,
            };
            (Held::Append(Box::new(writer)), m.clone(), r.clone())
        }
        Some(_) => {
            // another model, prefix or cut: no record of the index is
            // one of this configuration
            summary.rebuilt = true;
            (Held::New(lock), Manifest::default(), Rules::default())
        }
        None => (Held::New(lock), Manifest::default(), Rules::default()),
    };
    let previous_run = manifest.run;
    manifest.run = started;
    // the PDF files of an index that says nothing of the pages that
    // were not read: each is read for them, and keeps its records if
    // its bytes are those the index has
    let mut look: BTreeSet<String> = BTreeSet::new();
    if rules.number == 0 {
        // written by an aildb that passed over a file for its length,
        // which has no sum there, and that read a PDF file otherwise:
        // what those files give now is not what the manifest says
        let stale: Vec<String> = manifest
            .files
            .iter()
            .filter(|(path, f)| f.sha256.is_empty() || chunk::names_pdf(path))
            .map(|(path, _)| path.clone())
            .collect();
        rules.stale.extend(stale);
    } else if rules.number < 2 {
        look = manifest
            .files
            .keys()
            .filter(|path| chunk::names_pdf(path))
            .cloned()
            .collect();
    }
    // a manifest of older rules is written as one of these, also when
    // no file of it is read again
    let mut touched = rules.number < RULES && old.is_some();
    // an index of older rules names no reader: its PDF files were
    // read by the reader as it is, or are read again by the rules
    // above, and no other format had one. It says of no file why
    // the index has no record of it: a file named as a PDF file that
    // has none is read again for it, since it may be one that cannot
    // be read, one that has the name alone, or one whose pages have
    // no text, which is not said
    // a list that an aildb before 0.4.0 wrote: that run kept the
    // originals the index had as they were, also of the files it
    // found changed, so none is known to be the bytes of its records
    let older = rules.number < 3;
    if older {
        let unsaid: Vec<String> = manifest
            .files
            .iter()
            .filter(|(path, f)| f.chunks == 0 && chunk::names_pdf(path))
            .map(|(path, _)| path.clone())
            .collect();
        rules.stale.extend(unsaid);
        rules.readers = [(extract::Pdf.format().to_string(), 1)].into();
    }
    rules.number = RULES;
    // the files of a format whose reader is new, or gives other
    // chunks than the one they were read by, are read again
    for reader in extract::READERS {
        let had = rules.readers.get(reader.format()).copied().unwrap_or(0);
        if had < reader.version() {
            let again: Vec<String> = manifest
                .files
                .keys()
                .filter(|path| reader.names(path))
                .cloned()
                .collect();
            rules.stale.extend(again);
        }
    }
    // a text that has the name of a PDF file was said as `pdf` by
    // the reader of texts before its number 2: every file named so
    // that has records is read, and one that the reader of texts
    // gives the chunks of is embedded again, the others keep their
    // records
    let said_pdf = rules.readers.get(extract::Text.format()).copied() < Some(2);
    let texts: BTreeSet<String> = match said_pdf {
        true => manifest
            .files
            .iter()
            .filter(|(path, f)| f.chunks > 0 && chunk::names_pdf(path))
            .map(|(path, _)| path.clone())
            .collect(),
        false => BTreeSet::new(),
    };
    // a text was cut at every blank line that found a chunk half
    // full by the reader of texts before its number 3, and is cut
    // there now only if the chunk has a least number of words: every
    // file that has records and that may be one the reader of texts
    // gave the chunks of is read, and one that is cut otherwise than
    // it was is embedded again, the others keep their records. An
    // index of the number 3 is read so too: a run of that number
    // that ended before its last batch may have left a text as it
    // was cut before with nothing that says so, and the texts it has
    // cut already are embedded once more if the two cuts differ
    let recut = rules.readers.get(extract::Text.format()).copied() < Some(4);
    // a recording or a video is read by none of them. The files
    // that are named as one are read again where the index was
    // written before they were known as what they are, and where it
    // heard them with another model of speech, or with none: those
    // of them that are a recording by their bytes too
    let mut hear_again: BTreeSet<String> = BTreeSet::new();
    let readers = readers();
    let heard = old
        .as_ref()
        .map_or("", |(c, _, _)| c.speech_sha256.as_str());
    if rules.readers.get(audio::READER).copied().unwrap_or(0) < audio::VERSION
        || heard != config.speech_sha256
    {
        hear_again = manifest
            .files
            .keys()
            .filter(|path| audio::named(path))
            .cloned()
            .collect();
    }
    let decodes = decodes();
    // an index with a model of images that was written by an
    // executable that decodes none has the scenes of no video: the
    // files that are named as one are read for them, and those of
    // them whose bytes the index has keep what is said in them
    let mut see_again: BTreeSet<String> = BTreeSet::new();
    if decodes
        && config.images()
        && rules.readers.get(audio::VISUAL).copied().unwrap_or(0) < audio::VISUAL_VERSION
    {
        see_again = manifest
            .files
            .keys()
            .filter(|path| audio::named_video(path))
            .cloned()
            .collect();
    }
    touched |= old.is_some() && rules.readers != readers;
    rules.readers = readers;
    // whether the list is written as of other rules or readers than
    // it had: the first batch of the run publishes it so, for every
    // file, also those whose turn has not come
    let upgraded = touched;
    let listed = match fetched {
        Some(_) => tree::tracked(dir)?,
        None => tree::list(dir)?,
    };
    summary.git = listed.git;
    summary.passed_over = listed.passed_over;
    touched |= old.is_some() && had_origin != said(true, listed.passed_over);
    // a file that the index has and the listing has not went away
    // only if the place where it was can be looked at, also when the
    // index is made anew
    if let Some((_, had, _)) = &old {
        let listed: BTreeSet<&str> = listed.entries.iter().map(|e| e.path.as_str()).collect();
        for path in had.files.keys().filter(|p| !listed.contains(p.as_str())) {
            tree::left_out(dir, path)?;
        }
    }
    // the files whose records the index has and whose bytes it keeps
    // not: one that an aildb before 0.4.0 indexed, and one that was
    // written while a run read it. Each is read, and its bytes are
    // kept if they are those the index has the sum of. After a run
    // of such an aildb every file is one of them
    let originals: BTreeMap<String, u64> = match &held {
        Held::Append(w) => w
            .attachments()
            .iter()
            .map(|(path, a)| (path.clone(), a.len))
            .collect(),
        Held::New(_) => BTreeMap::new(),
    };
    // the originals of files of which the list has no record: a run
    // of an aildb before 0.4.0 takes the records of a file that went
    // away, or that gives no chunk now, and leaves the bytes that the
    // index kept of it. They leave with the first root of this run,
    // which is written for them alone if for nothing else
    let orphans: Vec<String> = originals
        .keys()
        .filter(|path| manifest.files.get(*path).is_none_or(|f| f.chunks == 0))
        .cloned()
        .collect();
    touched |= !orphans.is_empty();
    let lacks = |path: &str, known: &Filed| {
        // bytes of another length are not those of its records
        config.store
            && known.chunks > 0
            && (older || damaged.contains(path) || originals.get(path) != Some(&known.bytes))
    };
    let mut missing: Vec<(String, Filed)> = Vec::new();
    let mut todo: Vec<Todo> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for entry in &listed.entries {
        seen.insert(&entry.path);
        let known = manifest.files.get(&entry.path);
        // a file with the length and the time the index has of it is
        // not read, unless it was written as the last run began or
        // after: a change within the grain of the clock would be missed
        let mut stale = rules.stale.contains(&entry.path);
        let look = look.contains(&entry.path);
        let as_text = texts.contains(&entry.path);
        let file = dir.join(&entry.path);
        // whether it is read for how the reader of texts cuts it
        // now: not one that begins as a file of another reader does,
        // which is not read whole to find that it is none. But one
        // that begins as a PDF file: what it begins with is a text
        // too, and the reader of texts gave its chunks if it could
        // not be read as a PDF file, so it is read, and embedded
        // again only if that reader gives its chunks now
        let recut = recut
            && !stale
            && known.is_some_and(|k| k.chunks > 0)
            && (!extract::named(&entry.path) || {
                let format = extract::reader(&entry.path, &extract::first(&file)).format();
                format == extract::Text.format() || format == extract::Pdf.format()
            });
        if let Some(k) = known
            && !stale
            && !look
            && !as_text
            && !hear_again.contains(&entry.path)
            && !see_again.contains(&entry.path)
            && !recut
            && !lacks(&entry.path, k)
            && k.bytes == entry.bytes
            && k.modified == entry.modified
            && entry.modified < previous_run
        {
            summary.unchanged += 1;
            summary.passed_over += u64::from(k.chunks == 0);
            continue;
        }
        let mut filed = Filed {
            bytes: entry.bytes,
            modified: entry.modified,
            sha256: String::new(),
            chunks: 0,
        };
        let mut chunks = Vec::new();
        let mut places = Vec::new();
        let mut unread = Vec::new();
        let mut format = extract::Text.format();
        // a text of more bytes than are read at once is read in
        // parts, here for its sum and the number of its chunks, and
        // once more when its turn to be embedded comes
        // one that is named as a file of another format and does not
        // begin as one is a text as any other, and is not read whole
        // for its name
        // a recording or a video, by its name and its first bytes,
        // is read by no reader of a text, whatever its length
        let recording = audio::of(&file, &entry.path);
        if recording.is_some() && hear_again.contains(&entry.path) {
            // until its records are published again, also if the
            // run is ended before
            stale = true;
            rules.stale.insert(entry.path.clone());
        }
        let first = (recording.is_none() && entry.bytes > MAX_FILE && extract::named(&entry.path))
            .then(|| extract::first(&file));
        let chosen = first
            .as_ref()
            .map(|first| extract::reader(&entry.path, first))
            .filter(|reader| reader.whole());
        let long = recording.is_none() && entry.bytes > MAX_FILE && chosen.is_none();
        // a file of a format that is read whole, and of more bytes
        // than are read of one, is not read at all
        let mut skipped = chosen
            .and_then(|reader| Some((reader, reader.most()?)))
            .filter(|(_, most)| entry.bytes > *most)
            .map(|(reader, most)| extract::over(reader, entry.bytes, most));
        let mut counted = 0;
        let mut picture = false;
        let mut media = None;
        let mut unheard = false;
        // a video is read for its scenes too, by a model of images,
        // in an executable that decodes one
        let shown = recording
            .is_some_and(|kind| decodes && config.images() && !audio::RECORDINGS.contains(&kind));
        let mut seen_only = false;
        if let Some(kind) = recording {
            format = kind;
            unheard = !config.speech();
            if config.speech() || shown {
                // its bytes are summed and not held; what is said
                // and shown in it is read when its turn comes
                match summed(&file) {
                    Ok((bytes, sum)) => {
                        filed.bytes = bytes;
                        filed.sha256 = sum;
                        media = Some(kind);
                        // the bytes the index has, of which it has
                        // not the scenes: what is said in them is
                        // not heard again
                        let again = shown
                            && !stale
                            && see_again.contains(&entry.path)
                            && known.is_some_and(|k| k.sha256 == filed.sha256);
                        // but one of which the index says that
                        // nothing could be read, in an index that
                        // hears: its sound is tried with its
                        // pictures, so that what is said of the
                        // file is what a first run would say
                        seen_only =
                            again && !(config.speech() && rules.skipped.contains_key(&entry.path));
                        if again {
                            // until its scenes are published, also
                            // if the run is ended before
                            stale |= !seen_only;
                            rules.stale.insert(entry.path.clone());
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        // it went away since it was listed
                        seen.remove(entry.path.as_str());
                        summary.passed_over += 1;
                        continue;
                    }
                    Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
                }
            }
            // otherwise it is counted, and has no sum: nothing is
            // read of it but its first bytes
        } else if skipped.is_some() {
            // it has no sum, so the next run that finds it with
            // another length or time reads its first bytes again
        } else if long {
            let from = match std::fs::File::open(&file) {
                Ok(from) => from,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // it went away since it was listed
                    seen.remove(entry.path.as_str());
                    summary.passed_over += 1;
                    continue;
                }
                Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
            };
            let read = chunk::stream(from, &file, config.limits, &mut |_| Ok(true))?;
            // what is no text is not read to its end, and has no sum
            if read.text {
                filed.bytes = read.bytes;
                filed.sha256 = read.sha256;
                counted = read.chunks;
                // read once more as it was cut before, if the first
                // reading does not say already that it is embedded
                // again: the chunks of the two are compared by their
                // lines, of which none is held
                if as_text || (recut && recut_long(&file, config.limits, &filed.sha256)?) {
                    // until its records are published again
                    stale = true;
                    rules.stale.insert(entry.path.clone());
                }
            } else if let Some(first) = &first {
                // it has the name of a format and is neither that
                // nor a text: it is said as one of fewer bytes is,
                // by what it begins with
                skipped = Some(extract::unlike(&entry.path, first));
            }
        } else {
            let bytes = match std::fs::read(&file) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // it went away since it was listed
                    seen.remove(entry.path.as_str());
                    summary.passed_over += 1;
                    continue;
                }
                // a file that is there and is not read is no file that
                // went away: the run ends, and the index keeps the
                // records it has of it
                Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
            };
            filed.bytes = bytes.len() as u64;
            filed.sha256 = sha256(&bytes);
            // a file that the reader of texts gives the chunks of:
            // the bytes alone do not say it, since a PDF file may
            // have no byte that a text has not
            // and a text that is cut otherwise than it was: the two
            // cuts are compared before the reader is asked, which
            // for a file of another format is its whole reading
            let cut_again = recut
                && chunk::text(&bytes).is_some_and(|text| {
                    chunk::cut_with(text, config.limits, 0) != chunk::cut(text, config.limits)
                });
            if (as_text || cut_again)
                && !stale
                && extract::extract(&entry.path, &bytes, config.limits)
                    .is_ok_and(|read| read.is_some_and(|r| r.format == extract::Text.format()))
            {
                // until its records are published again
                stale = true;
                rules.stale.insert(entry.path.clone());
            }
            if stale || known.is_none_or(|k| k.sha256 != filed.sha256) {
                match extract::extract(&entry.path, &bytes, config.limits) {
                    Ok(Some(read)) => {
                        format = read.format;
                        chunks = read.chunks;
                        places = read.places;
                        unread = read.unread;
                        // a picture is one chunk without a text, for
                        // a model that embeds one
                        match read.picture {
                            Some(size) if config.images() => {
                                chunks = vec![Chunk {
                                    start: 1,
                                    end: 1,
                                    text: String::new(),
                                }];
                                places = vec![Place::Picture {
                                    width: size.width,
                                    height: size.height,
                                }];
                            }
                            // one that is counted, and not by its
                            // name
                            Some(_) => picture = true,
                            None => {}
                        }
                    }
                    Ok(None) => {}
                    Err(why) => skipped = Some(why),
                }
                counted = chunks.len() as u64;
            } else if look {
                // the bytes the index has: its records stay, and the
                // file is read for the pages they are not of
                match chunk::pdf(&bytes, config.limits) {
                    Some(read) if !read.unread.is_empty() => {
                        rules.partial.insert(entry.path.clone(), read.unread);
                    }
                    _ => {
                        rules.partial.remove(&entry.path);
                    }
                }
            }
        }
        if let Some(k) = known
            && !stale
            && !seen_only
            && !filed.sha256.is_empty()
            && k.sha256 == filed.sha256
        {
            // written again with the bytes it had
            summary.unchanged += 1;
            summary.passed_over += u64::from(k.chunks == 0);
            filed.chunks = k.chunks;
            touched |= *k != filed;
            if lacks(&entry.path, k) {
                missing.push((entry.path.clone(), filed.clone()));
                touched = true;
            }
            manifest.files.insert(entry.path.clone(), filed);
            continue;
        }
        filed.chunks = counted;
        match known {
            Some(_) => summary.changed += 1,
            None => summary.added += 1,
        }
        // a recording that is heard is passed over if nothing is
        // said in it, which is known when it has been
        summary.passed_over += u64::from(counted == 0 && media.is_none());
        // a file that is another than the index has it is not
        // looked at for what the older rules and readers left of
        // it: the two cuts above are of the bytes it has now, not
        // of those its records are of. If the run ends before the
        // batch of the file is published and the file is then
        // again as the index has it, nothing else would say that
        // its records are of before, so it is read again until
        // they are published
        if upgraded && known.is_some() {
            rules.stale.insert(entry.path.clone());
        }
        todo.push(Todo {
            path: entry.path.clone(),
            filed,
            language: language_of(format, &entry.path),
            chunks,
            places,
            unread,
            skipped,
            picture,
            media,
            recording: unheard,
            #[cfg(feature = "video")]
            shown,
            seen_only,
            new: known.is_none(),
            long: long && counted > 0,
        });
    }
    let gone: Vec<String> = manifest
        .files
        .keys()
        .filter(|p| !seen.contains(p.as_str()))
        .cloned()
        .collect();
    summary.removed = gone.len() as u64;

    // where the records are that leave the index
    let leaving: BTreeSet<String> = gone
        .iter()
        .chain(todo.iter().filter(|t| !t.new).map(|t| &t.path))
        .filter(|p| manifest.files.get(*p).is_some_and(|f| f.chunks > 0))
        .cloned()
        .collect();
    let seen_only: BTreeSet<&str> = todo
        .iter()
        .filter(|t| t.seen_only)
        .map(|t| t.path.as_str())
        .collect();
    let (places, stay) = match held {
        Held::Append(_) => places(path, &leaving, &seen_only)?,
        Held::New(_) => (BTreeMap::new(), BTreeMap::new()),
    };

    let nothing = todo.is_empty() && gone.is_empty() && !touched;
    let same_config = old.as_ref().is_some_and(|(c, _, _)| *c == config);
    if let (true, true, Held::Append(w)) = (nothing, same_config, &held) {
        // the index is as the directory is: nothing is written
        summary.files = manifest.files.len() as u64;
        summary.records = w.root().live();
        summary.bytes = w.length()?;
        w.still_there()?;
        summary.originals = w.attachments().len() as u64;
        summary.images_skipped = without_image(&manifest, &rules, &config);
        summary.speech_skipped = without_speech(&manifest, &rules, &config);
        summary.partial = partial_of(&rules);
        summary.skipped = skipped_of(&rules);
        summary.incomplete = incomplete_of(&rules);
        return Ok(summary);
    }

    // the engine is loaded only if something is to be embedded, or a
    // new file needs the dimension
    let embeds = todo.iter().any(|t| t.filed.chunks > 0 || t.media.is_some());
    let mut owned: Box<dyn Embedder>;
    // an engine that makes a picture another number of tokens than
    // the index has is not one of this configuration
    let given = given.filter(|g| {
        g.model_sha256 == config.model_sha256
            && (!config.images() || g.engine.image_tokens() == config.image_tokens)
    });
    let mut engine: Option<&mut dyn Embedder> =
        match (given, embeds || matches!(held, Held::New(_))) {
            (Some(g), _) => Some(g.engine),
            (None, true) => {
                owned = embed::open(&config.model, &config.engine(&options.engine))?;
                Some(owned.as_mut())
            }
            (None, false) => None,
        };
    let mut writer = match held {
        Held::Append(w) => *w,
        Held::New(lock) => {
            let dimension = engine.as_ref().map_or(0, |e| e.dimension());
            let header = Header::new(
                u32::try_from(dimension).unwrap_or(u32::MAX),
                Measure::Cosine,
            )
            .map_err(|e| Error::Embedding(format!("the model gives no vector to keep: {e}")))?;
            // the originals of a new index are compressed; one that was
            // there stays one that the aildb that made it reads
            let header = match version {
                Some(version) => Header { version, ..header },
                None if config.store => header.compressed(),
                None => header,
            };
            Writer::create_held(path, header, lock)?.expects(expected)
        }
    };
    let dimension = writer.header().dimension as usize;
    if let Some(e) = &engine
        && e.dimension() != dimension
    {
        return Err(Error::Embedding(format!(
            "the model gives vectors of {} elements and the index has vectors of {dimension}",
            e.dimension()
        )));
    }

    // what the index has until this run publishes, which is what a
    // run that is stopped leaves: the files and the records of the
    // index that is published, as the originals and the pages that
    // were not read are, also when the run makes the index anew and
    // its writer has none
    let mut kept = match &old {
        Some((_, had, _)) if summary.rebuilt => (had.files.len() as u64, had_records),
        _ => (manifest.files.len() as u64, writer.root().live()),
    };
    let mut kept_partial = old.as_ref().map_or(Vec::new(), |(_, _, r)| partial_of(r));
    let mut kept_skipped = old.as_ref().map_or(Vec::new(), |(_, _, r)| skipped_of(r));
    let mut kept_incomplete = old
        .as_ref()
        .map_or(Vec::new(), |(_, _, r)| incomplete_of(r));
    let mut kept_originals = match summary.rebuilt {
        true => had_originals,
        false => originals.len() as u64,
    };
    let mut kept_images = old
        .as_ref()
        .map_or(0, |(c, had, r)| without_image(had, r, c));
    let mut kept_speech = old
        .as_ref()
        .map_or(0, |(c, had, r)| without_speech(had, r, c));
    let stopped = || {
        options
            .stop
            .as_ref()
            .is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
    };
    for p in &gone {
        if let Some(at) = places.get(p) {
            take_out(&mut writer, at)?;
        }
        manifest.files.remove(p);
        rules.stale.remove(p);
        rules.partial.remove(p);
        rules.skipped.remove(p);
        rules.pictures.remove(p);
        rules.recordings.remove(p);
        rules.incomplete.remove(p);
        writer.detach(p);
    }
    for p in &orphans {
        writer.detach(p);
    }
    // after a run of an aildb before 0.4.0 no original is known to
    // be the bytes of its records, and the first root of this run
    // says by its rules that the list is of this version: a run that
    // finds it so asks of an original only that it is there and as
    // long as its file. So every original leaves the index with that
    // root, and each is of it again when this run has read its file
    // and kept its bytes. A run that is ended between the two leaves
    // the others without one, which the next run sees and keeps
    if older {
        for p in originals.keys() {
            writer.detach(p);
        }
    }
    let mut published = false;
    let mut hearer: Option<Box<dyn Transcriber>> = None;
    // the originals that the index lacks, published as they come to
    // many bytes, and the last of them with the first batch
    let mut waiting = 0;
    for (p, filed) in &missing {
        if stopped() {
            // the originals that are left are the next run's
            summary.stopped = true;
            break;
        }
        keep(&mut writer, &dir.join(p), p, filed)?;
        waiting += filed.bytes;
        // a test says that the bytes are too many already, where it
        // would need files of 256 MiB to have them so
        if waiting >= ORIGINALS || crate::hook::fails("originals-held") {
            writer
                .sections()
                .insert(CONFIG.to_string(), config.encode());
            writer
                .sections()
                .insert(MANIFEST.to_string(), manifest.encode_with(&rules));
            if let Some(origin) = said(false, listed.passed_over) {
                writer.sections().insert(REPOSITORY.to_string(), origin);
            }
            writer.publish()?;
            published = true;
            waiting = 0;
            kept = (manifest.files.len() as u64, writer.root().live());
            kept_partial = partial_of(&rules);
            kept_skipped = skipped_of(&rules);
            kept_incomplete = incomplete_of(&rules);
            kept_originals = writer.attachments().len() as u64;
            kept_images = without_image(&manifest, &rules, &config);
            kept_speech = without_speech(&manifest, &rules, &config);
        }
    }
    published &= waiting == 0;
    let files = todo.len() as u64;
    let mut files_done = 0;
    let mut at = 0;
    'run: while at < todo.len() || !published {
        if stopped() {
            summary.stopped = true;
            break;
        }
        // as many files as come to a batch of chunks; a file that is
        // read in parts is alone
        let mut end = at;
        let mut count = 0;
        while end < todo.len()
            && !todo[end].long
            && todo[end].media.is_none()
            && (count == 0 || count + weight(&todo[end]) <= BATCH)
        {
            count += weight(&todo[end]);
            end += 1;
        }
        let mut part = Part {
            engine: engine.as_deref_mut(),
            writer: &mut writer,
            config: &config,
            dimension,
            stop: options.stop.as_deref(),
            files_done,
            files,
            dir,
            missed: Vec::new(),
            unread: Vec::new(),
        };
        let mut read_again = None;
        // why a recording could not be read, which is known here
        let mut unheard: Option<String> = None;
        // the tracks of one that has records which were not read
        // to their end
        let mut incomplete: Option<Vec<(String, String)>> = None;
        if end == at
            && at < todo.len()
            && let Some(format) = todo[at].media
        {
            // a recording or a video is heard a part at a time, its
            // chunks are embedded and written a batch at a time, and
            // they are of the index together, when it has ended
            end = at + 1;
            let t = &todo[at];
            let file = dir.join(&t.path);
            if !file.exists() {
                // it went away since it was read, as a long text
                // below
                files_done += 1;
                at = end;
                continue;
            }
            // the records of what is said in it that stay
            let stays = stay.get(&t.path).copied().unwrap_or(0);
            let mut written = 0u64;
            // what was not read of its sound and of its pictures,
            // each with whether the file has that track
            let mut whys: Vec<(&'static str, String, bool)> = Vec::new();
            let sound = match config.speech() && !t.seen_only {
                true => Some(audio::Sound::open(&file, format)),
                false => None,
            };
            match sound {
                None => {}
                Some(Err(why)) => {
                    let has = why != audio::NO_SOUND;
                    whys.push((SOUND, why, has));
                }
                Some(Ok(mut sound)) => {
                    // the model of speech is loaded for the first
                    // recording that is heard
                    let engine = match &mut hearer {
                        Some(engine) => engine,
                        None => hearer.insert(transcribe::open(
                            &config.speech_model,
                            &transcribe::Options {
                                threads: options.engine.threads,
                                processor: options
                                    .engine
                                    .device
                                    .as_deref()
                                    .is_some_and(|d| d.eq_ignore_ascii_case("cpu")),
                                language: None,
                            },
                        )?),
                    };
                    let before = summary.transcribed_ms;
                    let mut some: Vec<Chunk> = Vec::new();
                    let mut at_ms: Vec<Place> = Vec::new();
                    let whole = speech::hear(
                        &mut sound,
                        engine.as_mut(),
                        config.limits,
                        options.stop.as_deref(),
                        &mut |ended, heard| {
                            summary.transcribed_ms = before + heard;
                            for passage in ended {
                                some.push(Chunk {
                                    start: 0,
                                    end: 0,
                                    text: passage.text.clone(),
                                });
                                at_ms.push(Place::Interval {
                                    modality: Modality::Speech,
                                    start_ms: passage.start_ms,
                                    end_ms: passage.end_ms,
                                    frame_ms: None,
                                });
                            }
                            if some.len() < BATCH {
                                progress(Progress {
                                    files_done,
                                    files,
                                    embedded: summary.embedded,
                                    transcribed_ms: summary.transcribed_ms,
                                });
                                return Ok(true);
                            }
                            let went = part.add(
                                &[t.heard(format, &some, &at_ms)],
                                &mut summary,
                                progress,
                            )?;
                            written += some.len() as u64;
                            some.clear();
                            at_ms.clear();
                            Ok(went)
                        },
                    )?;
                    if !whole
                        || (!some.is_empty()
                            && !part.add(
                                &[t.heard(format, &some, &at_ms)],
                                &mut summary,
                                progress,
                            )?)
                    {
                        summary.stopped = true;
                        break 'run;
                    }
                    written += some.len() as u64;
                    if let Some(why) = sound.cut() {
                        whys.push((
                            SOUND,
                            format!("its sound is not read to its end: {why}"),
                            true,
                        ));
                    }
                    if sound.unread() > 0 {
                        whys.push((
                            SOUND,
                            format!(
                                "{} of the packets of its sound could not be decoded",
                                sound.unread()
                            ),
                            true,
                        ));
                    }
                }
            }
            #[cfg(feature = "video")]
            if t.shown {
                match video::Video::open(&file, format) {
                    Err(why) => {
                        let has = why != video::NO_PICTURES;
                        whys.push((PICTURES, why, has));
                    }
                    Ok(mut film) => {
                        let mut some: Vec<Chunk> = Vec::new();
                        let mut at_ms: Vec<Place> = Vec::new();
                        let mut frames: Vec<Vec<u8>> = Vec::new();
                        let policy = match options.scene_window_ms {
                            None => scene::Policy::default(),
                            Some(0) => scene::Policy {
                                window_ms: None,
                                ..scene::Policy::default()
                            },
                            Some(window) => scene::Policy {
                                window_ms: Some(window),
                                ..scene::Policy::default()
                            },
                        };
                        // a test says that the scenes are those of
                        // the second reader of the pictures
                        let policy = scene::Policy {
                            brief: policy.brief && older_visual() != Some(2),
                            ..policy
                        };
                        let stop = options.stop.as_deref();
                        let whole = scene::scenes_by(&mut film, policy, stop, &mut |scene| {
                            some.push(Chunk {
                                start: 0,
                                end: 0,
                                text: String::new(),
                            });
                            at_ms.push(Place::Interval {
                                modality: Modality::Visual,
                                start_ms: scene.start_ms,
                                end_ms: scene.end_ms,
                                frame_ms: Some(scene.frame_ms),
                            });
                            frames.push(scene.png);
                            if some.len() < SCENES {
                                return Ok(true);
                            }
                            let went = part.add(
                                &[t.seen(format, &some, &at_ms, &frames)],
                                &mut summary,
                                progress,
                            )?;
                            written += some.len() as u64;
                            some.clear();
                            at_ms.clear();
                            frames.clear();
                            Ok(went)
                        })?;
                        if !whole
                            || (!some.is_empty()
                                && !part.add(
                                    &[t.seen(format, &some, &at_ms, &frames)],
                                    &mut summary,
                                    progress,
                                )?)
                        {
                            summary.stopped = true;
                            break 'run;
                        }
                        written += some.len() as u64;
                        if let Some(why) = film.cut() {
                            whys.push((
                                PICTURES,
                                format!("its pictures are not read to their end: {why}"),
                                true,
                            ));
                        }
                        if film.unturned() {
                            whys.push((PICTURES, video::NOT_TURNED.to_string(), true));
                        }
                        if film.unread() > 0 {
                            whys.push((
                                PICTURES,
                                format!(
                                    "{} of the packets of its pictures could not be decoded",
                                    film.unread()
                                ),
                                true,
                            ));
                        }
                    }
                }
            }
            let all = written + stays;
            // one in which nothing is said or shown, or of which
            // nothing can be read, which is said with why; and one
            // that has records, of which each track that it has and
            // that was not read to its end is said
            if all == 0 && !whys.is_empty() {
                let whys: Vec<String> = whys.into_iter().map(|(_, why, _)| why).collect();
                unheard = Some(whys.join("; "));
            } else if all > 0 {
                // what was said of the sound stays where the sound
                // was not read again
                let mut said: Vec<(String, String)> = match t.seen_only {
                    true => rules.incomplete.remove(&t.path).unwrap_or_default(),
                    false => Vec::new(),
                };
                said.retain(|(track, _)| track == SOUND);
                said.extend(
                    whys.into_iter()
                        .filter(|(_, _, has)| *has)
                        .map(|(track, why, _)| (track.to_string(), why)),
                );
                incomplete = Some(said).filter(|said| !said.is_empty());
            }
            summary.passed_over += u64::from(all == 0);
            let mut filed = t.filed.clone();
            filed.chunks = all;
            read_again = Some(filed);
        } else if end == at && at < todo.len() {
            // the chunks of a long file are embedded and written a
            // batch at a time, and are of the index together, when its
            // last one is written
            end = at + 1;
            let t = &todo[at];
            let file = dir.join(&t.path);
            let from = match std::fs::File::open(&file) {
                Ok(from) => from,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // it went away since it was read: the index keeps
                    // what it has of it, for the next run to take out
                    files_done += 1;
                    at = end;
                    continue;
                }
                Err(e) => return Err(Error::io(format!("cannot read {}", file.display()), e)),
            };
            // the segments of the file and those the index has are in
            // one root: if they are too many it is said before hours
            // of embedding, and not at the publication
            let size = part_chunks(t.filed.chunks);
            let needs = t.filed.chunks.div_ceil(size as u64);
            if part.writer.root().segments.len() as u64 + needs > u64::from(MAX_SEGMENTS) {
                return Err(Error::invalid(format!(
                    "{} would make more than {MAX_SEGMENTS} segments of the index; aildb compact makes those it has one, and the next run goes on",
                    file.display()
                )));
            }
            let mark = part.writer.mark();
            let mut some: Vec<Chunk> = Vec::with_capacity(size);
            let mut written = 0;
            let read = chunk::stream(from, &file, config.limits, &mut |c| {
                some.push(c);
                if some.len() < size {
                    return Ok(true);
                }
                let went = part.add(&[t.of(&some)], &mut summary, progress)?;
                written += some.len() as u64;
                some.clear();
                Ok(went)
            })?;
            if !read.text {
                // it was written since the run read it first, and is
                // no text now: what was added of it is taken back,
                // and the index keeps what it had of the file, for
                // the next run to read it again by its time
                part.writer.back_to(&mark)?;
                match t.new {
                    true => {
                        summary.added -= 1;
                        summary.passed_over += 1;
                    }
                    false => summary.changed -= 1,
                }
                files_done += 1;
                at = end;
                continue;
            }
            if !read.whole
                || (!some.is_empty() && !part.add(&[t.of(&some)], &mut summary, progress)?)
            {
                summary.stopped = true;
                break 'run;
            }
            written += some.len() as u64;
            // the file as it was read now: if it was written since the
            // run read it first, the next run reads it again by its
            // time
            let mut filed = t.filed.clone();
            filed.bytes = read.bytes;
            filed.sha256 = read.sha256;
            filed.chunks = written;
            read_again = Some(filed);
        } else if count > 0 {
            let files: Vec<Of> = todo[at..end].iter().map(|t| t.of(&t.chunks)).collect();
            if !part.add(&files, &mut summary, progress)? {
                summary.stopped = true;
                break 'run;
            }
        }
        let lost = std::mem::take(&mut part.missed);
        let unread: BTreeMap<String, String> =
            std::mem::take(&mut part.unread).into_iter().collect();
        let batch = &todo[at..end];
        // the records these files had leave the index in the root that
        // gives it their new ones
        for t in batch {
            if let Some(at) = places.get(&t.path) {
                take_out(&mut writer, at)?;
            }
            let mut filed = read_again.take().unwrap_or_else(|| t.filed.clone());
            // a picture that was written, or went away, since the run
            // read it has no record, and the entry has the sum of the
            // bytes that were read: the next run reads the file
            // whatever its length, its time and its sum say, since it
            // may have those bytes again
            let missed = lost.contains(&t.path);
            // a picture that the engine could not read has no record
            // either, and is said with the files that a reader could
            // not read: its entry has the sum of its bytes, so it is
            // read again when it is another file
            let unread = unread.get(&t.path);
            if missed || unread.is_some() {
                filed.chunks = 0;
            }
            if unread.is_some() {
                summary.passed_over += 1;
            }
            // the bytes of a file that has records are kept with
            // them, in the place of those the index kept of it
            match config.store && filed.chunks > 0 {
                true => keep(&mut writer, &dir.join(&t.path), &t.path, &filed)?,
                false => writer.detach(&t.path),
            };
            manifest.files.insert(t.path.clone(), filed);
            match missed {
                true => rules.stale.insert(t.path.clone()),
                false => rules.stale.remove(&t.path),
            };
            match t.unread.is_empty() {
                true => rules.partial.remove(&t.path),
                false => rules.partial.insert(t.path.clone(), t.unread.clone()),
            };
            match unheard
                .take()
                .or_else(|| t.skipped.clone())
                .or_else(|| unread.cloned())
            {
                None => rules.skipped.remove(&t.path),
                Some(why) => rules.skipped.insert(t.path.clone(), why),
            };
            match incomplete.take() {
                None => rules.incomplete.remove(&t.path),
                Some(tracks) => rules.incomplete.insert(t.path.clone(), tracks),
            };
            match t.recording {
                true => rules.recordings.insert(t.path.clone()),
                false => rules.recordings.remove(&t.path),
            };
            match t.picture {
                true => rules.pictures.insert(t.path.clone()),
                false => rules.pictures.remove(&t.path),
            };
        }
        writer
            .sections()
            .insert(CONFIG.to_string(), config.encode());
        writer
            .sections()
            .insert(MANIFEST.to_string(), manifest.encode_with(&rules));
        if let Some(origin) = said(end == todo.len(), listed.passed_over) {
            writer.sections().insert(REPOSITORY.to_string(), origin);
        }
        writer.publish()?;
        published = true;
        kept = (manifest.files.len() as u64, writer.root().live());
        kept_partial = partial_of(&rules);
        kept_skipped = skipped_of(&rules);
        kept_incomplete = incomplete_of(&rules);
        kept_originals = writer.attachments().len() as u64;
        kept_images = without_image(&manifest, &rules, &config);
        kept_speech = without_speech(&manifest, &rules, &config);
        crate::hook::stop("batch-published");
        files_done += batch.len() as u64;
        at = end;
        progress(Progress {
            files_done,
            files,
            embedded: summary.embedded,
            transcribed_ms: summary.transcribed_ms,
        });
    }
    if summary.stopped {
        // the length is read while the run still has the file: after
        // it, another run may have made the file another
        summary.bytes = writer.length()?;
        writer.still_there()?;
        drop(writer);
        crate::hook::stop("run-ended");
        (summary.files, summary.records) = kept;
        summary.partial = kept_partial;
        summary.skipped = kept_skipped;
        summary.incomplete = kept_incomplete;
        summary.originals = kept_originals;
        summary.images_skipped = kept_images;
        summary.speech_skipped = kept_speech;
        return Ok(summary);
    }
    // the length of the file, as a run that writes nothing has it:
    // where the last root ends, but where bytes after it could not be
    // cut. It is read while the run still has the file
    summary.bytes = writer.length()?;
    summary.files = manifest.files.len() as u64;
    summary.records = writer.root().live();
    summary.partial = kept_partial;
    summary.skipped = kept_skipped;
    summary.incomplete = kept_incomplete;
    summary.originals = kept_originals;
    summary.images_skipped = kept_images;
    summary.speech_skipped = kept_speech;
    // the bytes of the originals that the index kept of files that
    // changed or went away since, which are in the file until it is
    // written again
    let detached = match writer.attachments().is_empty() && originals.is_empty() {
        true => 0,
        false => match Index::open(path) {
            Ok(index) => index.attachment_bytes().1,
            // it may be that the index has not the name any more
            Err(e) => {
                writer.still_there()?;
                return Err(e);
            }
        },
    };
    // what was read by the name is of the index that the run wrote
    writer.still_there()?;
    let segments = writer.root().segments.len();
    let written: u64 = writer.root().segments.iter().map(|s| s.records).sum();
    // many runs leave many small segments, each with groups of its
    // own or none, and records that were taken out: the file is then
    // written again as one segment, as it is when more than half of
    // it is originals that it keeps no longer
    if segments > SEGMENTS
        || written - summary.records > summary.records
        || detached > summary.bytes / 2
    {
        let groups = config.groups && summary.records >= GROUPED as u64;
        // under the lock the run has had all along: the index that is
        // written again is the one this run published, which no other
        // run has written or put another file in the place of
        let c = compact_held(writer, Some(groups))?;
        // the length of the file that was written here, a new one
        // that ends with its root, and not of whatever has its name
        // by now
        crate::hook::stop("run-compacted");
        summary.bytes = c.bytes_after;
        summary.compacted = true;
    }
    Ok(summary)
}

/// The index of a directory with its engine, for searches by text: the
/// model is loaded once and asked for each query.
pub struct Texts {
    pub config: Config,
    engine: Box<dyn Embedder>,
}

impl Texts {
    /// The engine of the index of `dir`, a directory or the file of
    /// an index that `run` or `run_repository` made. The model file
    /// must be the one the index was made with.
    pub fn open(dir: &Path, engine: &embed::Options) -> Result<Texts> {
        let path = file_at(dir);
        if !path.is_file() {
            return Err(Error::invalid(format!(
                "{} has no index: aildb index makes one",
                dir.display()
            )));
        }
        let config = {
            let index = Index::open(&path)?;
            state(&index.root().sections, &path)?.0
        };
        let (sum, _, _) = identify(&config.model, Some(&config))?;
        let (sum, _, _) = identify_with(sum, &config.projector, Some(&config))?;
        if sum != config.model_sha256 {
            return Err(Error::invalid(format!(
                "the model {} is not the one the index was made with: aildb index makes the index again",
                config.model
            )));
        }
        let engine = embed::open(&config.model, &config.engine(engine))?;
        Ok(Texts { config, engine })
    }

    /// The index refreshed as `run` does it, with the engine that is
    /// loaded if the index is still of its model. If the index is of
    /// another model, the run loads that one, and it is then loaded
    /// here in the place of the one that was. The index of a
    /// repository is left as it is.
    pub fn refresh(&mut self, dir: &Path, engine: &embed::Options) -> Result<Summary> {
        let path = file_at(dir);
        if of_repository(&path)? {
            self.reload(dir, engine)?;
            return standing(&Index::open(&path)?);
        }
        // a refresh asks for no other configuration than the index
        // has, whatever the options of the engine say of a picture
        let options = Options {
            engine: embed::Options {
                image_tokens: None,
                ..engine.clone()
            },
            ..Default::default()
        };
        let loaded = Loaded {
            model_sha256: &self.config.model_sha256,
            engine: self.engine.as_mut(),
        };
        let done = run_with(dir, &options, Some(loaded), &mut |_| {});
        self.reload(dir, engine)?;
        done
    }

    /// The configuration read again from the index, and the model
    /// loaded again if it is another.
    pub fn reload(&mut self, dir: &Path, engine: &embed::Options) -> Result<()> {
        let path = file_at(dir);
        let config = {
            let index = Index::open(&path)?;
            state(&index.root().sections, &path)?.0
        };
        if config.model_sha256 != self.config.model_sha256
            || (config.images() && config.image_tokens != self.config.image_tokens)
        {
            *self = Texts::open(dir, engine)?;
        } else {
            self.config = config;
        }
        Ok(())
    }

    /// The vector of a query in words.
    pub fn query(&mut self, text: &str) -> Result<Vec<f32>> {
        let text = format!("{}{text}", self.config.query_prefix);
        let mut got = self.engine.embed(&[&text], Kind::Query)?;
        match got.pop() {
            Some(v) if got.is_empty() => Ok(v),
            _ => Err(Error::Embedding(
                "the engine gave other vectors than it was asked for".into(),
            )),
        }
    }

    /// The vector of a query that is a picture of PNG or of JPEG,
    /// embedded by the model of the index with its projector and its
    /// `image_tokens`. Refuses an index whose model embeds no image
    /// (`Error::Embedding`), and bytes that are no picture of PNG or
    /// of JPEG or exceed the limits of a picture (`Error::Image`).
    pub fn query_image(&mut self, bytes: &[u8]) -> Result<Vec<f32>> {
        if !self.config.images() {
            return Err(Error::Embedding(
                "this index has no model of images: index it with --projector".into(),
            ));
        }
        if bytes.len() as u64 > extract::MAX_PICTURE {
            return Err(Error::Image(format!(
                "the picture has {} bytes, and at most {} are read",
                bytes.len(),
                extract::MAX_PICTURE
            )));
        }
        let size = picture::size(bytes).map_err(Error::Image)?;
        picture::within(size).map_err(Error::Image)?;
        let mut got = self.engine.embed_images(&[bytes])?;
        match got.pop() {
            Some(v) if got.is_empty() => Ok(v),
            _ => Err(Error::Embedding(
                "the engine gave other vectors than it was asked for".into(),
            )),
        }
    }

    /// Open the index of `dir` for scoring a text query vector that
    /// this `Texts` just embedded, verifying that the opened root's
    /// configuration still matches the model, projector, picture token
    /// settings and text prefixes used to compute the vector.
    pub fn open_matching(&self, dir: &Path) -> Result<Index> {
        self.open_matching_kind(dir, true)
    }

    /// Open the index of `dir` for scoring a picture query vector that
    /// this `Texts` just embedded, verifying that the opened root's
    /// configuration still matches the model, projector and picture
    /// token settings. Text prefixes are not checked because image
    /// queries do not use them.
    pub fn open_matching_image(&self, dir: &Path) -> Result<Index> {
        self.open_matching_kind(dir, false)
    }

    fn open_matching_kind(&self, dir: &Path, check_prefixes: bool) -> Result<Index> {
        let path = file_at(dir);
        let index = Index::open(&path)?;
        let (current, _) = state(&index.root().sections, &path)?;
        if current.model_sha256 != self.config.model_sha256
            || current.images() != self.config.images()
            || (self.config.images() && current.image_tokens != self.config.image_tokens)
        {
            return Err(Error::invalid(
                "the index was rebuilt with another model while the query was embedded: run the search again",
            ));
        }
        if check_prefixes
            && (current.query_prefix != self.config.query_prefix
                || current.document_prefix != self.config.document_prefix)
        {
            return Err(Error::invalid(
                "the index was rebuilt with another prefix while the query was embedded: run the search again",
            ));
        }
        Ok(index)
    }

    /// Embed a query in words and open the matching index snapshot of
    /// `dir` for scoring.
    pub fn query_with_index(&mut self, dir: &Path, text: &str) -> Result<(Vec<f32>, Index)> {
        let vector = self.query(text)?;
        crate::hook::stop("after-query-embed");
        let index = self.open_matching(dir)?;
        Ok((vector, index))
    }

    /// Embed a query picture and open the matching index snapshot of
    /// `dir` for scoring.
    pub fn query_image_with_index(
        &mut self,
        dir: &Path,
        bytes: &[u8],
    ) -> Result<(Vec<f32>, Index)> {
        let vector = self.query_image(bytes)?;
        crate::hook::stop("after-query-embed");
        let index = self.open_matching_image(dir)?;
        Ok((vector, index))
    }
}

/// The bytes of a picture file to pass to `Texts::query_image`, read
/// up to `extract::MAX_PICTURE`: a file that cannot be read is
/// `Error::Io` and one of more bytes than that is `Error::Image`,
/// without reading the rest of it into memory.
pub fn read_picture(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|e| Error::io(format!("cannot read {}", path.display()), e))?;
    let mut bytes = Vec::new();
    file.take(extract::MAX_PICTURE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io(format!("cannot read {}", path.display()), e))?;
    if bytes.len() as u64 > extract::MAX_PICTURE {
        return Err(Error::Image(format!(
            "{}: it has more than {} bytes, where at most so many are read of a picture",
            path.display(),
            extract::MAX_PICTURE
        )));
    }
    Ok(bytes)
}
