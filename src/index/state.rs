//! What an indexed directory keeps in the root of its index: the
//! configuration and the manifest (`docs/index.md`).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::chunk::Limits;
use crate::embed::IMAGE_TOKENS;
use crate::error::{Error, Result};

pub const CONFIG: &str = "config";
pub const MANIFEST: &str = "manifest";

/// How the index of a directory is made. Two configurations that
/// differ in what `identity` has give other vectors or other records,
/// so an index is made anew for another one.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The model as the command was given it.
    pub model: String,
    /// The SHA-256 of the model file, in hexadecimal.
    pub model_sha256: String,
    /// The length and the time of the model file when it was hashed,
    /// by which a run knows without reading it that it did not change.
    pub model_bytes: u64,
    pub model_modified: i128,
    /// The projector of a model that embeds images, as it was named,
    /// with its length and its time; empty and zeros for a model of
    /// texts. The SHA-256 of its file is in `model_sha256`, after
    /// that of the model and a `+`: the two files are one model.
    pub projector: String,
    pub projector_bytes: u64,
    pub projector_modified: i128,
    /// The model of speech, by which what is said in a recording or
    /// a video is heard, as it was named, with the SHA-256, the
    /// length and the time of its file; empty and zeros for an index
    /// that hears none. It is no part of what the records of the
    /// other files are: an index is not made anew for another one.
    pub speech_model: String,
    pub speech_sha256: String,
    pub speech_bytes: u64,
    pub speech_modified: i128,
    /// The most tokens of the model that a picture is made
    /// (`embed::Options::image_tokens`): 576 in an index that says
    /// nothing of it, as every index made before the number could be
    /// asked for. Another number with a model that embeds images is
    /// written as the version 3 of the configuration, which a build
    /// that knows no such number refuses.
    pub image_tokens: u32,
    pub document_prefix: String,
    pub query_prefix: String,
    pub limits: Limits,
    /// Whether the text of a chunk is kept as the data of its record.
    pub store: bool,
    /// Whether a segment of enough records is written in groups, and
    /// whether its vectors are written as integers of 8 bits too.
    pub groups: bool,
    pub integers: bool,
}

impl Config {
    /// The options of the engine for the model of this
    /// configuration: `base`, with its projector and the most tokens
    /// of a picture.
    pub fn engine(&self, base: &crate::embed::Options) -> crate::embed::Options {
        crate::embed::Options {
            projector: (!self.projector.is_empty()).then(|| self.projector.clone().into()),
            image_tokens: Some(self.image_tokens),
            ..base.clone()
        }
    }

    /// Whether the model of this configuration embeds an image.
    pub fn images(&self) -> bool {
        #[cfg(feature = "fake-embedder")]
        if self.model.starts_with("fake-images:") {
            return true;
        }
        !self.projector.is_empty()
    }

    /// Whether the index hears what is said in a recording: it has
    /// a model of speech.
    pub fn speech(&self) -> bool {
        !self.speech_model.is_empty()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.encode_text();
        // a number for the most tokens of a picture that is not the
        // one of every index before it, with a model that embeds
        // images: the version 3
        let limited = self.images() && self.image_tokens != IMAGE_TOKENS;
        // an aildb before 0.4.0 knows no projector, and would embed
        // the texts of the model without it into the index: the
        // version 2 is one it refuses
        if !self.projector.is_empty() || limited {
            v["version"] = json!(2);
            v["projector"] = json!(self.projector);
            v["projector_bytes"] = json!(self.projector_bytes);
            v["projector_modified"] = json!(self.projector_modified.to_string());
        }
        // an index of 576 says nothing of it, and is as one that was
        // made before the number could be asked for
        if self.image_tokens != IMAGE_TOKENS {
            v["image_tokens"] = json!(self.image_tokens);
        }
        // a build of 0.4.0 from before the number could be asked for
        // reads the version 2, embeds a picture as 576 tokens into
        // the index and writes the configuration without the number:
        // the version 3 is one it refuses, as it refuses every
        // version but 1 and 2. A model of texts keeps the version 1
        // with any number, which is of none of its records
        if limited {
            v["version"] = json!(3);
        }
        // nor does an aildb before 0.4.0, or a build from before
        // recordings were read, know a model of speech: it would read
        // a recording as a text, which it is not, and take its
        // records out. The version 4 has one, with a projector if it
        // names one and with the number of tokens if it is another
        if self.speech() {
            v["version"] = json!(4);
            v["speech_model"] = json!(self.speech_model);
            v["speech_sha256"] = json!(self.speech_sha256);
            v["speech_bytes"] = json!(self.speech_bytes);
            v["speech_modified"] = json!(self.speech_modified.to_string());
        }
        v.to_string().into_bytes()
    }

    fn encode_text(&self) -> Json {
        json!({
            "version": 1,
            "model": self.model,
            "model_sha256": self.model_sha256,
            "model_bytes": self.model_bytes,
            "model_modified": self.model_modified.to_string(),
            "document_prefix": self.document_prefix,
            "query_prefix": self.query_prefix,
            "lines": self.limits.lines,
            "bytes": self.limits.bytes,
            "store": self.store,
            "groups": self.groups,
            "int8": self.integers,
        })
    }

    pub fn decode(bytes: &[u8]) -> Result<Config> {
        let bad = || Error::invalid("the configuration of the index is not one this aildb wrote");
        let v: Json = serde_json::from_slice(bytes).map_err(|_| bad())?;
        // the versions 2 and 3 name a projector, which the engine
        // of the tests that embeds images without one leaves empty;
        // the version 4 names a model of speech, and a projector if
        // the model has one
        let speech = v["version"] == json!(4);
        let with = v["version"] == json!(2)
            || v["version"] == json!(3)
            || (speech && !v["projector"].is_null());
        if v["version"] != json!(1) && !with && !speech {
            return Err(bad());
        }
        let text = |key: &str| v[key].as_str().map(str::to_string).ok_or_else(bad);
        let number = |key: &str| v[key].as_u64().ok_or_else(bad);
        let flag = |key: &str| v[key].as_bool().ok_or_else(bad);
        Ok(Config {
            model: text("model")?,
            model_sha256: text("model_sha256")?,
            model_bytes: number("model_bytes")?,
            model_modified: text("model_modified")?.parse().map_err(|_| bad())?,
            projector: match with {
                true => text("projector")?,
                false => String::new(),
            },
            projector_bytes: match with {
                true => number("projector_bytes")?,
                false => 0,
            },
            projector_modified: match with {
                true => text("projector_modified")?.parse().map_err(|_| bad())?,
                false => 0,
            },
            speech_model: match speech {
                true => text("speech_model")?,
                false => String::new(),
            },
            speech_sha256: match speech {
                true => text("speech_sha256")?,
                false => String::new(),
            },
            speech_bytes: match speech {
                true => number("speech_bytes")?,
                false => 0,
            },
            speech_modified: match speech {
                true => text("speech_modified")?.parse().map_err(|_| bad())?,
                false => 0,
            },
            image_tokens: match &v["image_tokens"] {
                Json::Null => IMAGE_TOKENS,
                n => n
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .and_then(|n| crate::embed::image_tokens(Some(n)).ok())
                    .ok_or_else(bad)?,
            },
            document_prefix: text("document_prefix")?,
            query_prefix: text("query_prefix")?,
            limits: Limits {
                lines: number("lines")? as usize,
                bytes: number("bytes")? as usize,
            },
            store: flag("store")?,
            groups: flag("groups")?,
            integers: flag("int8")?,
        })
    }

    /// Whether an index made with `self` can be refreshed for `other`:
    /// the same model by its bytes, the same prefix of a document, the
    /// same limits and the same choice of what a record keeps, and
    /// for a model that embeds images the same number for the most
    /// tokens of a picture.
    pub fn same_records(&self, other: &Config) -> bool {
        self.model_sha256 == other.model_sha256
            && (self.image_tokens == other.image_tokens || !other.images())
            && self.document_prefix == other.document_prefix
            && self.limits == other.limits
            && self.store == other.store
    }
}

/// A file as the index has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filed {
    pub bytes: u64,
    pub modified: i128,
    /// The SHA-256 of its bytes, in hexadecimal; empty for a file that
    /// was not read to its end, one that is read in parts and is no
    /// text.
    pub sha256: String,
    /// How many records the index has of it. Its records are those
    /// whose field `path` is its path: a manifest says nothing of
    /// where they are, so it holds after a compaction.
    pub chunks: u64,
}

/// The rules by which a file gives its records, as the number that a
/// manifest names: which files are read and how a PDF file is. A
/// manifest of other rules says nothing of what the files they
/// changed give now. 0 is aildb 0.3.0, which wrote no number: it
/// passed over a text of more than 1 MiB and a PDF file of more than
/// 64 MiB, and gave a PDF file up at the first page it could not
/// read. 1 reads a file of any length and a PDF file page by page. 2
/// says which pages of a PDF file were not read. 3 names the readers
/// the files were read by, each with its number
/// (`FileExtractor::version`): a format whose reader is new or gives
/// other chunks than it did has its files read again. It also says
/// the files that a reader could not read (`skipped`), which older
/// rules did not: a PDF file of which a manifest of older rules has
/// no record is read again for it.
pub const RULES: u64 = 3;

/// What a manifest says of the rules its files were read by. It is
/// beside the manifest and not in it: `Manifest` is as a program that
/// was written for aildb 0.3.0 makes one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// The rules the files were read by, but for those of `stale`.
    pub number: u64,
    /// The files whose entry is of older rules that would give other
    /// records of them: each is read again whatever its length, its
    /// time and its sum say, and leaves this set when it is.
    pub stale: BTreeSet<String>,
    /// The PDF files of which pages were not read, each with the
    /// numbers of those pages, from 1 and in their order: the index
    /// has the records of its other pages.
    pub partial: BTreeMap<String, Vec<u64>>,
    /// The readers the files were read by, but for those of `stale`:
    /// the name of each format with the number of its reader. A
    /// format that is not named had no reader.
    pub readers: BTreeMap<String, u64>,
    /// The files of a format that has a reader of which the reader
    /// could read nothing, each with why: the index has no record of
    /// them. A picture whose head was read and that the engine could
    /// not read as one is among them.
    pub skipped: BTreeMap<String, String>,
    /// The pictures that their reader read and that have no record
    /// because the model of the index embeds no image. A file with
    /// the name of a picture that is a text without a chunk is none
    /// of them.
    pub pictures: BTreeSet<String>,
    /// The recordings and the videos that have no record because
    /// the index has no model of speech: the files that are one by
    /// their name and their first bytes.
    pub recordings: BTreeSet<String>,
    /// The recordings and the videos that have records and of which
    /// a track was not read to its end, or not at all: each with
    /// the track, `sound` or `pictures`, and why.
    pub incomplete: BTreeMap<String, Vec<(String, String)>>,
}

impl Rules {
    /// What the bytes of a manifest say of its rules: nothing, for one
    /// that aildb 0.3.0 wrote, which is the rules 0. A manifest of the
    /// rules 2 that does not name the files of which pages were not
    /// read was written last by aildb 0.3.1, which keeps the number
    /// it found and knows nothing of them: it is of the rules 1. And
    /// one of the rules 3 that does not name the readers is of the
    /// rules 2, for the same reason.
    pub fn decode(bytes: &[u8]) -> Result<Rules> {
        let bad = || Error::invalid("the manifest of the index is not one this aildb wrote");
        let v: Json = serde_json::from_slice(bytes).map_err(|_| bad())?;
        let mut number = match &v["rules"] {
            Json::Null => 0,
            n => n.as_u64().ok_or_else(bad)?,
        };
        let mut stale = BTreeSet::new();
        match &v["stale"] {
            Json::Null => {}
            paths => {
                for p in paths.as_array().ok_or_else(bad)? {
                    stale.insert(p.as_str().ok_or_else(bad)?.to_string());
                }
            }
        }
        let mut partial = BTreeMap::new();
        match &v["partial"] {
            Json::Null => number = number.min(1),
            files => {
                for f in files.as_array().ok_or_else(bad)? {
                    let a = f.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    let mut pages = Vec::new();
                    for n in a[1].as_array().ok_or_else(bad)? {
                        pages.push(n.as_u64().ok_or_else(bad)?);
                    }
                    partial.insert(a[0].as_str().ok_or_else(bad)?.to_string(), pages);
                }
            }
        }
        let mut readers = BTreeMap::new();
        match &v["readers"] {
            Json::Null => number = number.min(2),
            named => {
                for (format, n) in named.as_object().ok_or_else(bad)? {
                    readers.insert(format.clone(), n.as_u64().ok_or_else(bad)?);
                }
            }
        }
        let mut skipped = BTreeMap::new();
        match &v["skipped"] {
            Json::Null => {}
            files => {
                for f in files.as_array().ok_or_else(bad)? {
                    let a = f.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    skipped.insert(
                        a[0].as_str().ok_or_else(bad)?.to_string(),
                        a[1].as_str().ok_or_else(bad)?.to_string(),
                    );
                }
            }
        }
        let mut pictures = BTreeSet::new();
        match &v["pictures"] {
            Json::Null => {}
            paths => {
                for p in paths.as_array().ok_or_else(bad)? {
                    pictures.insert(p.as_str().ok_or_else(bad)?.to_string());
                }
            }
        }
        let mut recordings = BTreeSet::new();
        match &v["recordings"] {
            Json::Null => {}
            paths => {
                for p in paths.as_array().ok_or_else(bad)? {
                    recordings.insert(p.as_str().ok_or_else(bad)?.to_string());
                }
            }
        }
        let mut incomplete = BTreeMap::new();
        match &v["incomplete"] {
            Json::Null => {}
            files => {
                for f in files.as_array().ok_or_else(bad)? {
                    let a = f.as_array().filter(|a| a.len() == 2).ok_or_else(bad)?;
                    let mut tracks = Vec::new();
                    for t in a[1].as_array().ok_or_else(bad)? {
                        let t = t.as_array().filter(|t| t.len() == 2).ok_or_else(bad)?;
                        tracks.push((
                            t[0].as_str().ok_or_else(bad)?.to_string(),
                            t[1].as_str().ok_or_else(bad)?.to_string(),
                        ));
                    }
                    incomplete.insert(a[0].as_str().ok_or_else(bad)?.to_string(), tracks);
                }
            }
        }
        Ok(Rules {
            number,
            stale,
            partial,
            readers,
            skipped,
            pictures,
            recordings,
            incomplete,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// When the run that wrote it began, in nanoseconds since 1970.
    pub run: i128,
    pub files: BTreeMap<String, Filed>,
}

impl Manifest {
    /// The manifest as aildb 0.3.0 wrote it, which names no rules.
    pub fn encode(&self) -> Vec<u8> {
        self.json().to_string().into_bytes()
    }

    /// The manifest with what it says of the rules its files were
    /// read by. An aildb that knows nothing of them reads the rest,
    /// and writes a manifest without them, which is of the rules 0.
    pub fn encode_with(&self, rules: &Rules) -> Vec<u8> {
        let mut v = self.json();
        v["rules"] = json!(rules.number);
        if !rules.stale.is_empty() {
            v["stale"] = json!(rules.stale);
        }
        if rules.number >= 2 {
            // also when it names no file: a manifest without it was
            // written by an aildb that knows nothing of these pages
            let partial: Vec<Json> = rules
                .partial
                .iter()
                .map(|(path, pages)| json!([path, pages]))
                .collect();
            v["partial"] = json!(partial);
        }
        if rules.number >= 3 {
            // also when it names none, as the pages above
            v["readers"] = json!(rules.readers);
            if !rules.skipped.is_empty() {
                let skipped: Vec<Json> = rules
                    .skipped
                    .iter()
                    .map(|(path, why)| json!([path, why]))
                    .collect();
                v["skipped"] = json!(skipped);
            }
            if !rules.pictures.is_empty() {
                v["pictures"] = json!(rules.pictures);
            }
            if !rules.recordings.is_empty() {
                v["recordings"] = json!(rules.recordings);
            }
            if !rules.incomplete.is_empty() {
                let incomplete: Vec<Json> = rules
                    .incomplete
                    .iter()
                    .map(|(path, tracks)| json!([path, tracks]))
                    .collect();
                v["incomplete"] = json!(incomplete);
            }
        }
        v.to_string().into_bytes()
    }

    fn json(&self) -> Json {
        let files: Vec<Json> = self
            .files
            .iter()
            .map(|(path, f)| json!([path, f.bytes, f.modified.to_string(), f.sha256, f.chunks]))
            .collect();
        json!({"version": 1, "run": self.run.to_string(), "files": files})
    }

    pub fn decode(bytes: &[u8]) -> Result<Manifest> {
        let bad = || Error::invalid("the manifest of the index is not one this aildb wrote");
        let v: Json = serde_json::from_slice(bytes).map_err(|_| bad())?;
        if v["version"] != json!(1) {
            return Err(bad());
        }
        let run = v["run"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)?;
        let mut files = BTreeMap::new();
        for f in v["files"].as_array().ok_or_else(bad)? {
            let a = f.as_array().filter(|a| a.len() == 5).ok_or_else(bad)?;
            let text = |i: usize| a[i].as_str().ok_or_else(bad);
            let number = |i: usize| a[i].as_u64().ok_or_else(bad);
            files.insert(
                text(0)?.to_string(),
                Filed {
                    bytes: number(1)?,
                    modified: text(2)?.parse().map_err(|_| bad())?,
                    sha256: text(3)?.to_string(),
                    chunks: number(4)?,
                },
            );
        }
        Ok(Manifest { run, files })
    }
}
