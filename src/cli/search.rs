//! `aildb search FILE`, `aildb search DIRECTORY --text`, and
//! `aildb search DIRECTORY --image`.

use std::io::{Read, Write};
use std::path::Path;

use serde_json::{Map, Value as Json, json};

use aildb::error::{Error, Result};
use aildb::format::record::ValueRef;
use aildb::index::repository::of_repository;
use aildb::search::filter::Filter;
use aildb::search::{Query, at_least, search};
use aildb::store::Index;

pub struct Args<'a> {
    pub file: &'a Path,
    pub query: Option<&'a Path>,
    pub values: Option<&'a str>,
    pub text: Option<&'a str>,
    pub image: Option<&'a Path>,
    pub stale: bool,
    pub engine: aildb::embed::Options,
    pub limit: usize,
    pub filters: &'a [String],
    pub threads: usize,
    pub integers: bool,
    pub probes: Option<usize>,
    pub recall: Option<f32>,
    pub data: bool,
    /// Only the records of at least this score are printed.
    pub least: Option<f32>,
}

/// The vector of the query, from the file or from the numbers.
fn vector(args: &Args) -> Result<Vec<f32>> {
    match (args.query, args.values) {
        (Some(path), _) => {
            let mut bytes = Vec::new();
            if path.as_os_str() == "-" {
                std::io::stdin()
                    .lock()
                    .read_to_end(&mut bytes)
                    .map_err(|e| Error::io("cannot read the query from the standard input", e))?;
            } else {
                bytes = std::fs::read(path)
                    .map_err(|e| Error::io(format!("cannot read {}", path.display()), e))?;
            }
            let (chunks, rest) = bytes.as_chunks::<4>();
            if !rest.is_empty() {
                return Err(Error::invalid(format!(
                    "the {} bytes of the query are no multiple of 4",
                    bytes.len()
                )));
            }
            Ok(chunks.iter().map(|c| f32::from_le_bytes(*c)).collect())
        }
        (None, Some(text)) => text
            .split(',')
            .map(|t| {
                t.trim()
                    .parse::<f32>()
                    .map_err(|_| Error::Usage(format!("{t:?} in the query is not a number")))
            })
            .collect(),
        (None, None) => Err(Error::Usage(
            "a search needs a query: -q FILE, -x NUMBERS, --text WORDS or --image FILE".into(),
        )),
    }
}

/// A query in words or a picture is of an index that `aildb index`
/// made: a directory, or the file of one.
fn exists(place: &Path) -> Result<()> {
    std::fs::metadata(place)
        .map(|_| ())
        .map_err(|e| Error::io(format!("cannot read {}", place.display()), e))
}

/// Refresh an indexed directory before embedding a query, unless
/// `--stale` was given or another writer holds the lock. The file of
/// an index has no directory here to be refreshed from, and neither
/// has the index of a repository, wherever it lies.
fn refresh_directory(args: &Args) -> Result<()> {
    if !args.stale && args.file.is_dir() && !of_repository(&aildb::index::index_path(args.file))? {
        let options = aildb::index::Options {
            engine: args.engine.clone(),
            ..Default::default()
        };
        match aildb::index::run(args.file, &options, &mut |_| {}) {
            // another run is writing the index: what is published is
            // searched
            Ok(_) | Err(Error::Busy(_)) => {}
            Err(Error::Usage(_)) => {
                return Err(Error::invalid(format!(
                    "{} has no index: aildb index makes one",
                    args.file.display()
                )));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The vector of a query in words and the verified index snapshot of
/// the directory, which is refreshed first.
fn words(args: &Args, text: &str) -> Result<(Vec<f32>, Index)> {
    let dir = args.file;
    exists(dir)?;
    refresh_directory(args)?;
    aildb::index::Texts::open(dir, &args.engine)?.query_with_index(dir, text)
}

/// The vector of a query picture and the verified index snapshot of
/// the directory, which is refreshed first. The picture file is read
/// before the index is refreshed or the model is loaded.
fn picture(args: &Args, path: &Path) -> Result<(Vec<f32>, Index)> {
    let dir = args.file;
    exists(dir)?;
    let bytes = aildb::index::read_picture(path)?;
    refresh_directory(args)?;
    aildb::index::Texts::open(dir, &args.engine)?
        .query_image_with_index(dir, &bytes)
        .map_err(|e| match e {
            Error::Image(why) => Error::Image(format!("{}: {why}", path.display())),
            other => other,
        })
}

pub fn run(args: &Args, out: &mut dyn Write) -> Result<()> {
    let filters = args
        .filters
        .iter()
        .map(|f| Filter::parse(f))
        .collect::<Result<Vec<Filter>>>()?;
    if args.text.is_none()
        && args.image.is_none()
        && (args.stale || args.engine.gpu_layers.is_some())
    {
        return Err(Error::Usage(
            "--stale and --gpu-layers are of a search by text or by image, --text WORDS or --image FILE"
                .into(),
        ));
    }
    let (vector, index) = match (args.text, args.image) {
        (Some(text), None) => words(args, text)?,
        (None, Some(path)) => picture(args, path)?,
        (None, None) if args.file.is_dir() => (
            vector(args)?,
            Index::open(&aildb::index::index_path(args.file))?,
        ),
        (None, None) => (vector(args)?, Index::open(args.file)?),
        (Some(_), Some(_)) => {
            return Err(Error::Usage(
                "--text and --image cannot be given together".into(),
            ));
        }
    };
    let hits = search(
        &index,
        &Query {
            vector: &vector,
            limit: args.limit,
            filters: &filters,
            threads: args.threads,
            integers: args.integers,
            probes: args.probes,
            recall: args.recall,
        },
    )?;
    let hits = match args.least {
        Some(least) => at_least(&index, hits, least)?,
        None => hits,
    };
    // every line is made before the first is printed: a record that
    // cannot be read leaves no part of a result on the output
    let mut lines = Vec::with_capacity(hits.len());
    // a record of the index of a directory says where it is in its
    // file
    let sourced = aildb::index::of_directory(&index.root().sections);
    for (rank, hit) in hits.iter().enumerate() {
        let s = &index.segments()[hit.segment];
        let record = index.records(s)?.get(hit.record as usize)?;
        let mut fields = Map::new();
        for (key, value) in &record.fields {
            let v = match *value {
                ValueRef::Text(t) => json!(t),
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(x) => json!(x),
            };
            fields.insert(key.to_string(), v);
        }
        // the score is written as the shortest decimal that reads back
        // as the same binary32, which a number of JSON made from a
        // binary64 would not be
        let mut line = format!(
            "{{\"rank\":{},\"score\":{},\"name\":{},\"fields\":{}",
            rank + 1,
            hit.score,
            Json::from(record.name),
            Json::Object(fields)
        );
        if sourced && let Some(source) = aildb::index::source::of(&record) {
            line.push_str(&format!(",\"source\":{}", source.json()));
        }
        if args.data {
            let text = match index.data(s)? {
                Some(d) => std::str::from_utf8(d.get(hit.record as usize)?)
                    .ok()
                    .map(Json::from),
                None => None,
            };
            line.push_str(&format!(",\"data\":{}", text.unwrap_or(Json::Null)));
        }
        line.push('}');
        lines.push(line);
    }
    for line in lines {
        writeln!(out, "{line}").map_err(|e| Error::io("cannot write the output", e))?;
    }
    Ok(())
}
