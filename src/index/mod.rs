//! The index of a directory: the file `.aildb` in it, made and
//! refreshed from the files of the directory (`docs/index.md`).

pub mod chunk;
pub mod docx;
pub mod extract;
pub mod picture;
pub mod state;
pub mod tree;
pub mod xlsx;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::embed::{self, Embedder, Kind};
use crate::error::{Error, Result};
use crate::format::bytes::put_f32s;
use crate::format::record::{Record, Value, ValueRef};
use crate::format::rows::Rows;
use crate::format::{Header, MAX_SEGMENTS, Measure};
use crate::search::groups::{arrange, count_within, permute, reorder};
use crate::search::score::normalize;
use crate::store::writer::lock;
use crate::store::{Index, NewSegment, Writer, compact_held};
use chunk::{Chunk, Limits, MAX_FILE};
use extract::{FileExtractor, Place};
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
    pub document_prefix: Option<String>,
    pub query_prefix: Option<String>,
    pub lines: Option<usize>,
    pub bytes: Option<usize>,
    pub store: Option<bool>,
    pub groups: Option<bool>,
    pub integers: Option<bool>,
    pub engine: embed::Options,
    /// Set by whoever wants the run to end: it then ends before its
    /// next part, with what it published kept.
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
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
    /// The PDF files of the index of which pages were not read, by
    /// their path, whichever run read them.
    pub partial: Vec<Partial>,
    /// The files of the index of a format that has a reader of which
    /// the reader could read nothing, by their path, whichever run
    /// read them: the index has no record of them, and they are
    /// counted in `passed_over` by the run that reads them.
    pub skipped: Vec<Skipped>,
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
}

pub fn index_path(dir: &Path) -> PathBuf {
    dir.join(tree::INDEX)
}

/// The length of the file of an index, which the line of a run has
/// as `bytes`.
fn length(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn now() -> i128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i128)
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
    if model.starts_with("fake:") {
        return Ok((model.to_string(), 0, 0));
    }
    let path = Path::new(model);
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::Embedding(format!("cannot read the model {model}: {e}")))?;
    let (bytes, modified) = (meta.len(), tree::modified(&meta));
    if let Some(k) = known
        && k.model == model
        && k.model_bytes == bytes
        && k.model_modified == modified
    {
        return Ok((k.model_sha256.clone(), bytes, modified));
    }
    let sum = embed::file_sha256(path)
        .map_err(|e| Error::Embedding(format!("cannot read the model {model}: {e}")))?;
    Ok((sum, bytes, modified))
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
    Ok(Config {
        model,
        model_sha256,
        model_bytes,
        model_modified,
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
        }
    }
}

/// Where the records of each path in `paths` are: the block of their
/// segment and their place in it.
fn places(path: &Path, paths: &BTreeSet<String>) -> Result<BTreeMap<String, Vec<(u64, u64)>>> {
    let mut out: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    if paths.is_empty() {
        return Ok(out);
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
                out.entry(p.to_string())
                    .or_default()
                    .push((s.reference.offset, i as u64));
            }
        }
    }
    Ok(out)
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
}

/// What a text is said to be in: what the end of its path names.
fn language_of(format: &'static str, path: &str) -> &'static str {
    match format == extract::Text.format() {
        true => chunk::language(path),
        false => format,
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
        for f in files {
            let path = f.path;
            for (i, c) in f.chunks.iter().enumerate() {
                let place = f.places.get(i);
                let name = match place {
                    None => format!("{}:{}-{}", path, c.start, c.end),
                    Some(Place::Cells { sheet, cells }) => format!("{path}:{sheet}!{cells}"),
                    Some(Place::Blocks { table: None, .. }) => {
                        format!("{}:{}-{}", path, c.start, c.end)
                    }
                    Some(Place::Blocks {
                        table: Some((_, first, last)),
                        ..
                    }) => format!("{}:{}-{}:{first}-{last}", path, c.start, c.end),
                };
                let mut record = Record::new(name)
                    .with("path", Value::Text(path.to_string()))
                    .with("start", Value::Integer(c.start as i64))
                    .with("end", Value::Integer(c.end as i64))
                    .with("language", Value::Text(f.language.to_string()));
                match place {
                    None => {}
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
        for some in texts.chunks(TEXTS) {
            let prefixed: Vec<String> = some
                .iter()
                .map(|t| format!("{}{t}", config.document_prefix))
                .collect();
            let refs: Vec<&str> = prefixed.iter().map(String::as_str).collect();
            if self
                .stop
                .is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
            {
                return Ok(false);
            }
            let got = engine.embed(&refs, Kind::Document)?;
            if got.len() != refs.len() || got.iter().any(|v| v.len() != dimension) {
                return Err(Error::Embedding(
                    "the engine gave other vectors than it was asked for".into(),
                ));
            }
            for mut v in got {
                normalize(&mut v).map_err(|e| Error::Embedding(e.to_string()))?;
                vectors.extend_from_slice(&v);
            }
            summary.embedded += refs.len() as u64;
            progress(Progress {
                files_done: self.files_done,
                files: self.files,
                embedded: summary.embedded,
            });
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

/// The writer of a run: one that appends to the index, or the lock
/// alone until the header of a new file is known.
enum Held {
    Append(Writer),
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
    let started = now();
    let meta = std::fs::metadata(dir)
        .map_err(|e| Error::io(format!("cannot read {}", dir.display()), e))?;
    if !meta.is_dir() {
        return Err(Error::Usage(format!("{} is no directory", dir.display())));
    }
    let path = index_path(dir);
    // the lock is taken before the index is read and held to the end
    // of the run, by the writer that appends or by the one of a new
    // file: no other run writes between what this one read and what
    // it publishes
    let lock = lock(&path)?;
    // the records the index has before this run publishes
    let mut had_records = 0;
    let old = match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() => {
            let index = Index::open(&path)?;
            had_records = index.root().live();
            let sections = &index.root().sections;
            let (config, manifest) = state(sections, &path)?;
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
        Err(_) => None,
    };
    let config = configure(old.as_ref().map(|(c, _, _)| c), options)?;
    let mut summary = Summary::default();
    let (held, mut manifest, mut rules) = match &old {
        Some((c, m, r)) if c.same_records(&config) => (
            Held::Append(Writer::append_held(&path, lock)?),
            m.clone(),
            r.clone(),
        ),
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
    if rules.number < 3 {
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
    let readers = extract::versions();
    touched |= old.is_some() && rules.readers != readers;
    rules.readers = readers;

    let listed = tree::list(dir)?;
    summary.git = listed.git;
    summary.passed_over = listed.passed_over;
    // a file that the index has and the listing has not went away
    // only if the place where it was can be looked at, also when the
    // index is made anew
    if let Some((_, had, _)) = &old {
        let listed: BTreeSet<&str> = listed.entries.iter().map(|e| e.path.as_str()).collect();
        for path in had.files.keys().filter(|p| !listed.contains(p.as_str())) {
            tree::left_out(dir, path)?;
        }
    }
    let mut todo: Vec<Todo> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for entry in &listed.entries {
        seen.insert(&entry.path);
        let known = manifest.files.get(&entry.path);
        // a file with the length and the time the index has of it is
        // not read, unless it was written as the last run began or
        // after: a change within the grain of the clock would be missed
        let stale = rules.stale.contains(&entry.path);
        let look = look.contains(&entry.path);
        if let Some(k) = known
            && !stale
            && !look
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
        let file = dir.join(&entry.path);
        // a text of more bytes than are read at once is read in
        // parts, here for its sum and the number of its chunks, and
        // once more when its turn to be embedded comes
        // one that is named as a file of another format and does not
        // begin as one is a text as any other, and is not read whole
        // for its name
        let first =
            (entry.bytes > MAX_FILE && extract::named(&entry.path)).then(|| extract::first(&file));
        let chosen = first
            .as_ref()
            .map(|first| extract::reader(&entry.path, first))
            .filter(|reader| reader.whole());
        let long = entry.bytes > MAX_FILE && chosen.is_none();
        // a file of a format that is read whole, and of more bytes
        // than are read of one, is not read at all
        let mut skipped = chosen
            .and_then(|reader| Some((reader, reader.most()?)))
            .filter(|(_, most)| entry.bytes > *most)
            .map(|(reader, most)| extract::over(reader, entry.bytes, most));
        let mut counted = 0;
        if skipped.is_some() {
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
            if stale || known.is_none_or(|k| k.sha256 != filed.sha256) {
                match extract::extract(&entry.path, &bytes, config.limits) {
                    Ok(Some(read)) => {
                        format = read.format;
                        chunks = read.chunks;
                        places = read.places;
                        unread = read.unread;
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
            && !filed.sha256.is_empty()
            && k.sha256 == filed.sha256
        {
            // written again with the bytes it had
            summary.unchanged += 1;
            summary.passed_over += u64::from(k.chunks == 0);
            filed.chunks = k.chunks;
            touched |= *k != filed;
            manifest.files.insert(entry.path.clone(), filed);
            continue;
        }
        filed.chunks = counted;
        match known {
            Some(_) => summary.changed += 1,
            None => summary.added += 1,
        }
        summary.passed_over += u64::from(counted == 0);
        todo.push(Todo {
            path: entry.path.clone(),
            filed,
            language: language_of(format, &entry.path),
            chunks,
            places,
            unread,
            skipped,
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
    let places = match held {
        Held::Append(_) => places(&path, &leaving)?,
        Held::New(_) => BTreeMap::new(),
    };

    let nothing = todo.is_empty() && gone.is_empty() && !touched;
    let same_config = old.as_ref().is_some_and(|(c, _, _)| *c == config);
    if let (true, true, Held::Append(w)) = (nothing, same_config, &held) {
        // the index is as the directory is: nothing is written
        summary.files = manifest.files.len() as u64;
        summary.records = w.root().live();
        summary.bytes = length(&path);
        summary.partial = partial_of(&rules);
        summary.skipped = skipped_of(&rules);
        return Ok(summary);
    }

    // the engine is loaded only if something is to be embedded, or a
    // new file needs the dimension
    let embeds = todo.iter().any(|t| t.filed.chunks > 0);
    let mut owned: Box<dyn Embedder>;
    let given = given.filter(|g| g.model_sha256 == config.model_sha256);
    let mut engine: Option<&mut dyn Embedder> =
        match (given, embeds || matches!(held, Held::New(_))) {
            (Some(g), _) => Some(g.engine),
            (None, true) => {
                owned = embed::open(&config.model, &options.engine)?;
                Some(owned.as_mut())
            }
            (None, false) => None,
        };
    let mut writer = match held {
        Held::Append(w) => w,
        Held::New(lock) => {
            let dimension = engine.as_ref().map_or(0, |e| e.dimension());
            let header = Header::new(
                u32::try_from(dimension).unwrap_or(u32::MAX),
                Measure::Cosine,
            )
            .map_err(|e| Error::Embedding(format!("the model gives no vector to keep: {e}")))?;
            Writer::create_held(&path, header, lock)?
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
    // index that is published, as the pages that were not read are,
    // also when the run makes the index anew and its writer has none
    let mut kept = match &old {
        Some((_, had, _)) if summary.rebuilt => (had.files.len() as u64, had_records),
        _ => (manifest.files.len() as u64, writer.root().live()),
    };
    let mut kept_partial = old.as_ref().map_or(Vec::new(), |(_, _, r)| partial_of(r));
    let mut kept_skipped = old.as_ref().map_or(Vec::new(), |(_, _, r)| skipped_of(r));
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
    }
    let files = todo.len() as u64;
    let mut files_done = 0;
    let mut at = 0;
    let mut published = false;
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
            && (count == 0 || count + todo[end].chunks.len() <= BATCH)
        {
            count += todo[end].chunks.len();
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
        };
        let mut read_again = None;
        if end == at && at < todo.len() {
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
        let batch = &todo[at..end];
        // the records these files had leave the index in the root that
        // gives it their new ones
        for t in batch {
            if let Some(at) = places.get(&t.path) {
                take_out(&mut writer, at)?;
            }
            let filed = read_again.take().unwrap_or_else(|| t.filed.clone());
            manifest.files.insert(t.path.clone(), filed);
            rules.stale.remove(&t.path);
            match t.unread.is_empty() {
                true => rules.partial.remove(&t.path),
                false => rules.partial.insert(t.path.clone(), t.unread.clone()),
            };
            match &t.skipped {
                None => rules.skipped.remove(&t.path),
                Some(why) => rules.skipped.insert(t.path.clone(), why.clone()),
            };
        }
        writer
            .sections()
            .insert(CONFIG.to_string(), config.encode());
        writer
            .sections()
            .insert(MANIFEST.to_string(), manifest.encode_with(&rules));
        writer.publish()?;
        published = true;
        kept = (manifest.files.len() as u64, writer.root().live());
        kept_partial = partial_of(&rules);
        kept_skipped = skipped_of(&rules);
        crate::hook::stop("batch-published");
        files_done += batch.len() as u64;
        at = end;
        progress(Progress {
            files_done,
            files,
            embedded: summary.embedded,
        });
    }
    if summary.stopped {
        // the length is read while the run still has the file: after
        // it, another run may have made the file another
        summary.bytes = length(&path);
        drop(writer);
        crate::hook::stop("run-ended");
        (summary.files, summary.records) = kept;
        summary.partial = kept_partial;
        summary.skipped = kept_skipped;
        return Ok(summary);
    }
    // the length of the file, as a run that writes nothing has it:
    // where the last root ends, but where bytes after it could not be
    // cut. It is read while the run still has the file
    summary.bytes = length(&path);
    summary.files = manifest.files.len() as u64;
    summary.records = writer.root().live();
    summary.partial = kept_partial;
    summary.skipped = kept_skipped;
    let segments = writer.root().segments.len();
    let written: u64 = writer.root().segments.iter().map(|s| s.records).sum();
    // many runs leave many small segments, each with groups of its
    // own or none, and records that were taken out: the file is then
    // written again as one segment
    if segments > SEGMENTS || written - summary.records > summary.records {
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
    /// The engine of the index of `dir`. The model file must be the
    /// one the index was made with.
    pub fn open(dir: &Path, engine: &embed::Options) -> Result<Texts> {
        let path = index_path(dir);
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
        if sum != config.model_sha256 {
            return Err(Error::invalid(format!(
                "the model {} is not the one the index was made with: aildb index makes the index again",
                config.model
            )));
        }
        let engine = embed::open(&config.model, engine)?;
        Ok(Texts { config, engine })
    }

    /// The index refreshed as `run` does it, with the engine that is
    /// loaded if the index is still of its model. If the index is of
    /// another model, the run loads that one, and it is then loaded
    /// here in the place of the one that was.
    pub fn refresh(&mut self, dir: &Path, engine: &embed::Options) -> Result<Summary> {
        let options = Options {
            engine: engine.clone(),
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
        let path = index_path(dir);
        let config = {
            let index = Index::open(&path)?;
            state(&index.root().sections, &path)?.0
        };
        if config.model_sha256 != self.config.model_sha256 {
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
}
