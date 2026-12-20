//! The MCP server (`docs/mcp.md`): the tool `search` for an indexed
//! directory or for the file of an index, served on the lines of an
//! input and an output. The model and the mapping of the file stay
//! between two calls.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value as Json, json};

use crate::embed::{self, Embedder, Kind};
use crate::error::{Error, Result};
use crate::format::record::ValueRef;
use crate::index::{self, Texts};
use crate::search::filter::Filter;
use crate::search::{Query, at_least, search};
use crate::store::Index;

/// The versions of the protocol that are answered as they are asked;
/// a client that names another is answered with the first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// The most records of a result.
pub const MAX_LIMIT: u64 = 100;

/// What is searched.
pub enum Target {
    /// A directory that `aildb index` indexed; `stale` searches its
    /// index as it is, without a refresh before each call.
    Directory { dir: PathBuf, stale: bool },
    /// The file of an index. With a model a query is words, embedded
    /// with `query_prefix` before them; without one it is a vector.
    File {
        path: PathBuf,
        model: Option<String>,
        query_prefix: String,
    },
}

/// When a file was opened: what tells that it is another now.
#[derive(PartialEq, Eq)]
struct Stamp {
    bytes: u64,
    modified: i128,
    id: u64,
}

fn stamp(path: &Path) -> Result<Stamp> {
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::io(format!("cannot read {}", path.display()), e))?;
    #[cfg(unix)]
    let id = std::os::unix::fs::MetadataExt::ino(&meta);
    #[cfg(not(unix))]
    let id = 0;
    Ok(Stamp {
        bytes: meta.len(),
        modified: index::tree::modified(&meta),
        id,
    })
}

pub struct Server {
    target: Target,
    engine: embed::Options,
    texts: Option<Texts>,
    model: Option<Box<dyn Embedder>>,
    open: Option<(Index, Stamp)>,
}

impl Server {
    /// The server of `target`, with its model loaded: a target that
    /// cannot be searched is refused here, before a client is
    /// answered.
    pub fn new(target: Target, engine: embed::Options) -> Result<Server> {
        let mut server = Server {
            target,
            engine: engine.clone(),
            texts: None,
            model: None,
            open: None,
        };
        match &server.target {
            Target::Directory { dir, .. } => {
                if !dir.is_dir() {
                    return Err(Error::Usage(format!("{} is no directory", dir.display())));
                }
                server.texts = Some(Texts::open(dir, &engine)?);
            }
            Target::File { path, model, .. } => {
                let dimension = Index::open(path)?.header().dimension as usize;
                if let Some(m) = model {
                    let loaded = embed::open(m, &engine)?;
                    if loaded.dimension() != dimension {
                        return Err(Error::invalid(format!(
                            "the model gives vectors of {} elements and the index has the dimension {dimension}",
                            loaded.dimension()
                        )));
                    }
                    server.model = Some(loaded);
                }
            }
        }
        Ok(server)
    }

    fn by_text(&self) -> bool {
        match &self.target {
            Target::Directory { .. } => true,
            Target::File { model, .. } => model.is_some(),
        }
    }

    fn file(&self) -> PathBuf {
        match &self.target {
            Target::Directory { dir, .. } => index::index_path(dir),
            Target::File { path, .. } => path.clone(),
        }
    }

    /// The index, opened again if its file is another than the one
    /// that is open: a writer appended to it or put a new file in its
    /// place.
    fn index(&mut self) -> Result<&Index> {
        let path = self.file();
        let now = stamp(&path)?;
        if !self.open.as_ref().is_some_and(|(_, s)| *s == now) {
            // the mapping that was open is let go first
            self.open = None;
            self.open = Some((Index::open(&path)?, now));
        }
        match &self.open {
            Some((index, _)) => Ok(index),
            None => Err(Error::invalid("the index is not open")),
        }
    }

    fn tool(&self) -> Json {
        let what = match &self.target {
            Target::Directory { dir, .. } => format!(
                "Semantic search of the files of the directory {}. A result is a chunk of a file with its text, or a picture, and its source: the path from that directory, the format (text, pdf, xlsx, docx, png, jpeg) and the place, which is lines, a page, the cells of a sheet, the blocks of a document under a heading, or the size of a picture.",
                dir.display()
            ),
            Target::File { path, .. } => format!(
                "Search of the vector index {}. A result is a record: its name, its fields and, if the index keeps them, its data.",
                path.display()
            ),
        };
        let mut properties = Map::new();
        let required = if self.by_text() {
            properties.insert(
                "query".into(),
                json!({"type": "string", "description": "What to find, in words."}),
            );
            "query"
        } else {
            properties.insert(
                "vector".into(),
                json!({"type": "array", "items": {"type": "number"},
                       "description": "The query, a number for each dimension of the index."}),
            );
            "vector"
        };
        properties.insert(
            "limit".into(),
            json!({"type": "integer", "minimum": 1, "maximum": MAX_LIMIT,
                   "description": "How many results at most; 10 if it is not given."}),
        );
        properties.insert(
            "filters".into(),
            json!({"type": "array", "items": {"type": "string"},
                   "description": "Only records that pass every filter: KEY=VALUE, KEY^=PREFIX, KEY<N, KEY<=N, KEY>N, KEY>=N. For a directory the keys are path, language, start and end, and those of a format (sheet, heading, table, width, height), such as language=rust, language=xlsx or path^=src/."}),
        );
        properties.insert(
            "recall".into(),
            json!({"type": "number", "exclusiveMinimum": 0, "maximum": 1,
                   "description": "Search faster and maybe miss results: the share of the nearest records to find, such as 0.95. Without it the search is exact."}),
        );
        properties.insert(
            "min_score".into(),
            json!({"type": "number",
                   "description": "Only results of at least this score, for an index whose higher score is nearer. A score is a similarity, not a probability, and what is a good one differs from model to model and from collection to collection: without it the nearest results are given whatever their score."}),
        );
        json!({
            "name": "search",
            "description": what,
            "inputSchema": {"type": "object", "properties": properties, "required": [required]},
        })
    }

    /// The call of the tool `search` with the arguments `args`: the
    /// records found, or why there are none.
    fn call(&mut self, args: &Json) -> Result<Json> {
        let bad = |what: &str| Error::Usage(what.to_string());
        let limit = match &args["limit"] {
            Json::Null => 10,
            n => n
                .as_u64()
                .filter(|n| (1..=MAX_LIMIT).contains(n))
                .ok_or_else(|| bad("limit is a whole number from 1 to 100"))?,
        };
        let filters = match &args["filters"] {
            Json::Null => Vec::new(),
            Json::Array(items) => items
                .iter()
                .map(|f| {
                    f.as_str()
                        .ok_or_else(|| bad("a filter is a string"))
                        .and_then(Filter::parse)
                })
                .collect::<Result<Vec<Filter>>>()?,
            _ => return Err(bad("filters is an array of strings")),
        };
        let recall = match &args["recall"] {
            Json::Null => None,
            x => Some(x.as_f64().ok_or_else(|| bad("recall is a number"))? as f32),
        };
        let least = match &args["min_score"] {
            Json::Null => None,
            x => Some(x.as_f64().ok_or_else(|| bad("min_score is a number"))? as f32),
        };
        let vector: Vec<f32> = if self.by_text() {
            let text = args["query"]
                .as_str()
                .filter(|t| !t.trim().is_empty())
                .ok_or_else(|| bad("query is a string with words in it"))?
                .to_string();
            self.embed(&text)?
        } else {
            args["vector"]
                .as_array()
                .ok_or_else(|| bad("vector is an array of numbers"))?
                .iter()
                .map(|x| x.as_f64().map(|x| x as f32))
                .collect::<Option<Vec<f32>>>()
                .ok_or_else(|| bad("vector is an array of numbers"))?
        };
        let index = self.index()?;
        let hits = search(
            index,
            &Query {
                vector: &vector,
                limit: limit as usize,
                filters: &filters,
                threads: 0,
                integers: true,
                probes: None,
                recall,
            },
        )?;
        let hits = match least {
            Some(least) => at_least(index, hits, least)?,
            None => hits,
        };
        let mut results = Vec::with_capacity(hits.len());
        let mut text = String::new();
        // a record of the index of a directory says where it is in
        // its file, as the command search says it
        let sourced = index::of_directory(&index.root().sections);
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
            let data = match index.data(s)? {
                Some(d) => std::str::from_utf8(d.get(hit.record as usize)?).ok(),
                None => None,
            };
            // the score with the digits of a binary32, as the command
            // search prints it
            let score: Json = serde_json::from_str(&hit.score.to_string()).unwrap_or(Json::Null);
            text.push_str(&format!(
                "{}. {} (score {})\n",
                rank + 1,
                record.name,
                hit.score
            ));
            let source = match sourced {
                true => index::source::of(&record),
                false => None,
            };
            // the name of a chunk of a text says its lines already
            if let Some(s) = &source
                && !matches!(s.place, index::source::Place::Lines { .. })
            {
                text.push_str(&s.line());
                text.push('\n');
            }
            // the text of a chunk, and never the bytes of a file: a
            // picture has none
            let picture = source
                .as_ref()
                .is_some_and(|s| matches!(s.place, index::source::Place::Picture { .. }));
            let data = data.filter(|_| !picture);
            if let Some(d) = data {
                text.push_str(d);
                if !d.ends_with('\n') {
                    text.push('\n');
                }
            }
            text.push('\n');
            let mut result = json!({
                "rank": rank + 1,
                "score": score,
                "name": record.name,
                "fields": fields,
                "text": data,
            });
            if let Some(s) = source {
                result["source"] = s.json();
            }
            results.push(result);
        }
        if results.is_empty() {
            text.push_str("No record was found.\n");
        }
        let mut structured = Map::new();
        // a PDF file among the results of which pages were not read:
        // what it says there is in no result, and whoever answers
        // from these is told so
        let partial: Vec<Json> = index::partial(&index.root().sections)?
            .into_iter()
            .filter(|p| {
                results
                    .iter()
                    .any(|r| r["fields"]["path"].as_str() == Some(p.path.as_str()))
            })
            .map(|p| {
                let pages: Vec<String> = p.pages.iter().map(u64::to_string).collect();
                text.push_str(&format!(
                    "Of {} the index has not the page{} {}, which could not be read.\n",
                    p.path,
                    if pages.len() == 1 { "" } else { "s" },
                    pages.join(", ")
                ));
                json!({"path": p.path, "pages": p.pages})
            })
            .collect();
        // and a recording or a video among them of which a track
        // was not read to its end
        let incomplete: Vec<Json> = index::incomplete(&index.root().sections)?
            .into_iter()
            .filter(|f| {
                results
                    .iter()
                    .any(|r| r["fields"]["path"].as_str() == Some(f.path.as_str()))
            })
            .map(|f| {
                text.push_str(&format!(
                    "Of {} the index has not all of its {}: {}.\n",
                    f.path, f.track, f.reason
                ));
                json!({"path": f.path, "track": f.track, "reason": f.reason})
            })
            .collect();
        structured.insert("results".into(), json!(results));
        if !partial.is_empty() {
            structured.insert("partial".into(), json!(partial));
        }
        if !incomplete.is_empty() {
            structured.insert("incomplete".into(), json!(incomplete));
        }
        Ok(json!({
            "content": [{"type": "text", "text": text}],
            "structuredContent": structured,
            "isError": false,
        }))
    }

    /// The vector of a query in words.
    fn embed(&mut self, text: &str) -> Result<Vec<f32>> {
        let engine = self.engine.clone();
        match &self.target {
            Target::Directory { dir, stale } => {
                let texts = self
                    .texts
                    .as_mut()
                    .ok_or_else(|| Error::Embedding("the model is not loaded".into()))?;
                if *stale {
                    texts.reload(dir, &engine)?;
                } else {
                    match texts.refresh(dir, &engine) {
                        // another run is writing the index: what is
                        // published is searched
                        Ok(_) | Err(Error::Busy(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
                texts.query(text)
            }
            Target::File { query_prefix, .. } => {
                let model = self
                    .model
                    .as_mut()
                    .ok_or_else(|| Error::Embedding("the model is not loaded".into()))?;
                let mut got = model.embed(&[&format!("{query_prefix}{text}")], Kind::Query)?;
                match got.pop() {
                    Some(v) if got.is_empty() => Ok(v),
                    _ => Err(Error::Embedding(
                        "the engine gave other vectors than it was asked for".into(),
                    )),
                }
            }
        }
    }

    /// The answer to one message of a client, or nothing for a
    /// notification.
    pub fn answer(&mut self, message: &Json) -> Option<Json> {
        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Json::as_str);
        let (Some(method), true) = (method, message.is_object()) else {
            // an answer of the client to something, which nothing here
            // asked for, is let go; anything else is no request
            if message.get("result").is_some() || message.get("error").is_some() {
                return None;
            }
            return Some(failure(
                id.unwrap_or(Json::Null),
                -32600,
                "this is no request",
            ));
        };
        // a notification is not answered
        let id = id?;
        let params = message.get("params").cloned().unwrap_or(Json::Null);
        let result = match method {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or("");
                let version = VERSIONS
                    .iter()
                    .find(|v| **v == asked)
                    .unwrap_or(&VERSIONS[0]);
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "aildb", "version": crate::VERSION},
                    "instructions": "The tool search finds the records of a local vector index that are nearest a query.",
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": [self.tool()]}),
            "tools/call" => {
                if params["name"] != json!("search") {
                    return Some(failure(id, -32602, "the only tool is search"));
                }
                let args = match &params["arguments"] {
                    Json::Null => json!({}),
                    a => a.clone(),
                };
                match self.call(&args) {
                    Ok(r) => r,
                    // a search that failed is a result that says so:
                    // the model that called reads it
                    Err(e) => json!({
                        "content": [{"type": "text", "text": format!("The search failed: {e}")}],
                        "isError": true,
                    }),
                }
            }
            _ => return Some(failure(id, -32601, "no such method")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// The server on the lines of `input` and `output`, until the
    /// input ends.
    pub fn serve(&mut self, input: &mut dyn BufRead, output: &mut dyn Write) -> Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = input
                .read_line(&mut line)
                .map_err(|e| Error::io("cannot read a message", e))?;
            if n == 0 {
                return Ok(());
            }
            if line.trim().is_empty() {
                continue;
            }
            let answer = match serde_json::from_str::<Json>(&line) {
                Ok(message) => self.answer(&message),
                Err(_) => Some(failure(Json::Null, -32700, "the line is no JSON")),
            };
            if let Some(a) = answer {
                writeln!(output, "{a}")
                    .and_then(|()| output.flush())
                    .map_err(|e| Error::io("cannot write an answer", e))?;
            }
        }
    }
}

fn failure(id: Json, code: i32, message: &str) -> Json {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}
