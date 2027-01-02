//! The commands. With `src/main.rs` this is all that prints and that
//! decides the exit status; `docs/usage.md` is what it follows.

mod build;
mod check;
mod compact;
mod embed;
mod index;
mod mcp;
mod original;
mod restore;
mod search;

use std::io::Write;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

use aildb::error::{Error, Result};
use aildb::format::Measure;
use aildb::status;

#[derive(Parser)]
#[command(name = "aildb", version, about = "A local vector database in one file")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a new index from records and their vectors
    Build {
        /// The file of the index, which is replaced if it is there
        file: PathBuf,
        /// The records, one object of JSON a line
        #[arg(short, long, value_name = "FILE")]
        records: PathBuf,
        /// The vectors as binary32, for records that have no "vector"
        #[arg(short, long, value_name = "FILE")]
        vectors: Option<PathBuf>,
        /// The number of elements of a vector
        #[arg(short, long, value_name = "N")]
        dimension: Option<u32>,
        /// How vectors are compared: cosine, l2 or dot
        #[arg(short, long, default_value = "cosine", value_parser = measure)]
        measure: Measure,
        /// Write the vectors as integers of 8 bits too, which a search
        /// reads first
        #[arg(long)]
        int8: bool,
        /// Put the records in groups of vectors that lie near each
        /// other, N of them or the square root of the records
        #[arg(short, long, value_name = "N", num_args = 0..=1, default_missing_value = "0")]
        groups: Option<usize>,
    },
    /// Print the embedding of each text
    Embed {
        /// The model, a file of GGUF
        #[arg(short, long, value_name = "FILE")]
        model: String,
        /// What is put before each text, as the model asks for
        #[arg(short, long, value_name = "TEXT", default_value = "")]
        prefix: String,
        /// The texts are queries, not documents
        #[arg(long)]
        query: bool,
        /// The threads of the processor; 0 is one for each processor
        #[arg(short, long, value_name = "N", default_value_t = 0)]
        threads: usize,
        /// The layers of the model that go to a graphics card
        #[arg(long, value_name = "N")]
        gpu_layers: Option<u32>,
        /// The device the model is computed on, a name of `aildb
        /// devices`, or `cpu`, `gpu` or `igpu` for the first of its kind
        #[arg(long, value_name = "NAME", env = "AILDB_DEVICE")]
        device: Option<String>,
        /// The projector of a model that embeds images, a file of GGUF
        #[arg(long, value_name = "FILE")]
        projector: Option<PathBuf>,
        /// The most tokens of the model that an image is made, 64 to
        /// 4096; 576 without it
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(64..=4096))]
        image_tokens: Option<u32>,
        /// An image to embed, a file of PNG or of JPEG; the option
        /// may be given more than once, and no text is then read
        /// from the standard input
        #[arg(long, value_name = "FILE")]
        image: Vec<PathBuf>,
        /// The texts; without one, and without an image, each line of
        /// the standard input
        texts: Vec<String>,
    },
    /// List the devices the embedding engine can compute on
    Devices,
    /// Check every byte of an index and say what it has
    Check {
        /// The file of the index
        file: PathBuf,
    },
    /// Print the records of an index that are nearest a query
    Search {
        /// The file of the index, or a directory that was indexed
        file: PathBuf,
        /// The query as a file of binary32, or - for the standard input
        #[arg(short, long, value_name = "FILE", conflicts_with = "values")]
        query: Option<PathBuf>,
        /// The query as numbers with commas between them
        #[arg(short = 'x', long, value_name = "NUMBERS", allow_hyphen_values = true)]
        values: Option<String>,
        /// The query in words, which the model of the index embeds. A
        /// directory that was indexed is refreshed first; the file of
        /// an index, and the index of a repository, are searched as
        /// they are
        #[arg(long, value_name = "WORDS", conflicts_with_all = ["query", "values", "image"])]
        text: Option<String>,
        /// The query as a picture of PNG or of JPEG, which the model of
        /// the index embeds, one of images. A directory that was
        /// indexed is refreshed first; the file of an index, and the
        /// index of a repository, are searched as they are
        #[arg(long, value_name = "FILE", conflicts_with_all = ["query", "values", "text"])]
        image: Option<PathBuf>,
        /// With --text or --image, search the index of a directory as
        /// it is, without a refresh
        #[arg(long)]
        stale: bool,
        /// With --text or --image, the layers of the model that go to
        /// a graphics card
        #[arg(long, value_name = "N")]
        gpu_layers: Option<u32>,
        /// The device the model is computed on, a name of `aildb
        /// devices`, or `cpu`, `gpu` or `igpu` for the first of its kind
        #[arg(long, value_name = "NAME", env = "AILDB_DEVICE")]
        device: Option<String>,
        /// How many records are printed
        #[arg(short = 'k', long, value_name = "N", default_value_t = 10)]
        limit: usize,
        /// Score only the records that pass: KEY=VALUE, KEY^=PREFIX,
        /// KEY<N, KEY<=N, KEY>N, KEY>=N; may be given more than once
        #[arg(short, long, value_name = "FILTER")]
        filter: Vec<String>,
        /// On how many threads the records are scored; 0 is one for
        /// each processor
        #[arg(short, long, value_name = "N", default_value_t = 0)]
        threads: usize,
        /// Score only the N groups nearest the query in each segment
        /// that has groups; the result may miss records
        #[arg(short, long, value_name = "N", conflicts_with = "recall")]
        probes: Option<usize>,
        /// Ask for this share of the nearest records, above 0 and at
        /// most 1: groups are scored until no other seems to hold one.
        /// The result may miss records, also with 1; without this and
        /// --probes it misses none
        #[arg(short, long, value_name = "SHARE")]
        recall: Option<f32>,
        /// Score every record from its vector, also in a segment that
        /// has integers of 8 bits
        #[arg(long)]
        no_int8: bool,
        /// Print the data of each record
        #[arg(long)]
        data: bool,
        /// Print only the records of at least this score, for an index
        /// of the cosine or of the product
        #[arg(long, value_name = "SCORE", allow_hyphen_values = true)]
        min_score: Option<f32>,
    },
    /// Make or refresh the index of a directory, the file .aildb in it,
    /// or of a repository of git that is not on the disk
    Index {
        /// The directory
        #[arg(required_unless_present = "repository", conflicts_with = "repository")]
        directory: Option<PathBuf>,
        /// A repository of git, an address or a path: its last commit
        /// is indexed, and no copy of it is kept
        #[arg(short, long, value_name = "REPOSITORY")]
        repository: Option<String>,
        /// With -r, the file of the index; the name of the repository
        /// and .aildb without it
        #[arg(short, long, value_name = "FILE", requires = "repository")]
        output: Option<PathBuf>,
        /// The model, a file of GGUF; needed the first time
        #[arg(short, long, value_name = "FILE")]
        model: Option<String>,
        /// The projector of a model that embeds images, a file of
        /// GGUF: the pictures of the directory are then indexed
        #[arg(long, value_name = "FILE")]
        projector: Option<String>,
        /// The model of speech, a file of whisper.cpp: what is said
        /// in the recordings and the videos of the directory is then
        /// indexed
        #[arg(long, value_name = "FILE")]
        speech_model: Option<String>,
        /// The most tokens of the model that a picture is made, 64 to
        /// 4096; 576 in a new index
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(64..=4096))]
        image_tokens: Option<u32>,
        /// What is put before the text of a chunk, as the model asks
        #[arg(long, value_name = "TEXT")]
        document_prefix: Option<String>,
        /// What is put before the words of a query
        #[arg(long, value_name = "TEXT")]
        query_prefix: Option<String>,
        /// The most lines of a chunk
        #[arg(long, value_name = "N")]
        lines: Option<usize>,
        /// The most bytes of a chunk
        #[arg(long, value_name = "N")]
        bytes: Option<usize>,
        /// Keep the text of each chunk as the data of its record
        #[arg(long, value_name = "on|off", value_parser = on_off)]
        store: Option<bool>,
        /// Write a segment of many records in groups
        #[arg(long, value_name = "on|off", value_parser = on_off)]
        groups: Option<bool>,
        /// Write the vectors as integers of 8 bits too
        #[arg(long, value_name = "on|off", value_parser = on_off)]
        int8: Option<bool>,
        /// The threads of the processor; 0 is one for each processor
        #[arg(short, long, value_name = "N", default_value_t = 0)]
        threads: usize,
        /// The layers of the model that go to a graphics card
        #[arg(long, value_name = "N")]
        gpu_layers: Option<u32>,
        /// The device the model is computed on, a name of `aildb
        /// devices`, or `cpu`, `gpu` or `igpu` for the first of its kind
        #[arg(long, value_name = "NAME", env = "AILDB_DEVICE")]
        device: Option<String>,
    },
    /// Serve the tool search to an MCP client, on the standard input
    /// and output
    Mcp {
        /// A directory that aildb index indexed
        #[arg(short, long, value_name = "DIRECTORY", conflicts_with_all = ["snapshot", "model", "query_prefix"])]
        directory: Option<PathBuf>,
        /// The file of an index
        #[arg(short, long, value_name = "FILE")]
        snapshot: Option<PathBuf>,
        /// With -s, the model that embeds a query in words; without
        /// it a query is a vector
        #[arg(short, long, value_name = "FILE")]
        model: Option<String>,
        /// With -s and -m, the projector of a model that embeds images
        #[arg(long, value_name = "FILE", requires = "model")]
        projector: Option<PathBuf>,
        /// With -s and -m, what is put before the words of a query
        #[arg(long, value_name = "TEXT")]
        query_prefix: Option<String>,
        /// With -d, search the index as it is, without a refresh
        /// before each call
        #[arg(long)]
        stale: bool,
        /// The threads of the processor; 0 is one for each processor
        #[arg(short, long, value_name = "N", default_value_t = 0)]
        threads: usize,
        /// The layers of the model that go to a graphics card
        #[arg(long, value_name = "N")]
        gpu_layers: Option<u32>,
        /// The device the model is computed on, a name of `aildb
        /// devices`, or `cpu`, `gpu` or `igpu` for the first of its kind
        #[arg(long, value_name = "NAME", env = "AILDB_DEVICE")]
        device: Option<String>,
    },
    /// Write an index again without what was taken out of it
    Compact {
        /// The file of the index
        file: PathBuf,
        /// Compress the files that the index keeps, and keep equal ones
        /// once, from now on: an aildb before 0.5.0 does not read the
        /// index then
        #[arg(long)]
        compress: bool,
    },
    /// Write the bytes that an index keeps of a file to a file
    Original {
        /// The file of the index, or a directory that was indexed
        file: PathBuf,
        /// The path of the file as its records have it, from the
        /// directory that was indexed
        path: String,
        /// The file that is written
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Write every file that an index keeps to a directory
    Restore {
        /// The file of the index, or a directory that was indexed
        file: PathBuf,
        /// The directory the files are written to, a new one or an
        /// empty one
        #[arg(short, long, value_name = "DIRECTORY")]
        output: PathBuf,
    },
}

fn on_off(word: &str) -> std::result::Result<bool, String> {
    match word {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("on or off".to_string()),
    }
}

fn measure(name: &str) -> std::result::Result<Measure, String> {
    Measure::from_name(name).ok_or_else(|| "the measures are cosine, l2 and dot".to_string())
}

/// The command that `args` are, run: what it prints goes to `out`, and
/// the line of an error to `err`. The exit status is returned.
pub fn run(args: Vec<std::ffi::OsString>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            // the help and the version are no errors, and clap says
            // which stream each text is for
            let code = if e.use_stderr() {
                let _ = write!(err, "{}", e.render());
                status::USAGE
            } else {
                match write!(out, "{}", e.render()) {
                    Ok(()) => status::OK,
                    Err(_) => status::IO,
                }
            };
            return code;
        }
    };
    let done = match cli.command {
        Command::Build {
            file,
            records,
            vectors,
            dimension,
            measure,
            int8,
            groups,
        } => build::run(
            &file,
            &aildb::build::Input {
                records: &records,
                vectors: vectors.as_deref(),
                dimension,
                measure,
                integers: int8,
                groups,
            },
            out,
        ),
        Command::Embed {
            model,
            prefix,
            query,
            threads,
            gpu_layers,
            device,
            projector,
            image_tokens,
            image,
            texts,
        } => embed::run(
            &embed::Args {
                model: &model,
                prefix: &prefix,
                query,
                options: aildb::embed::Options {
                    threads,
                    gpu_layers,
                    device,
                    projector,
                    image_tokens,
                },
                images: &image,
                texts: &texts,
            },
            out,
        ),
        Command::Devices => embed::devices(out),
        Command::Check { file } => check::run(&file, out),
        Command::Search {
            file,
            query,
            values,
            text,
            image,
            stale,
            gpu_layers,
            device,
            limit,
            filter,
            threads,
            probes,
            recall,
            no_int8,
            data,
            min_score,
        } => search::run(
            &search::Args {
                file: &file,
                query: query.as_deref(),
                values: values.as_deref(),
                text: text.as_deref(),
                image: image.as_deref(),
                stale,
                engine: aildb::embed::Options {
                    threads,
                    gpu_layers,
                    device,
                    projector: None,
                    image_tokens: None,
                },
                limit,
                filters: &filter,
                threads,
                integers: !no_int8,
                probes,
                recall,
                data,
                least: min_score,
            },
            out,
        ),
        Command::Index {
            directory,
            repository,
            output,
            model,
            projector,
            speech_model,
            image_tokens,
            document_prefix,
            query_prefix,
            lines,
            bytes,
            store,
            groups,
            int8,
            threads,
            gpu_layers,
            device,
        } => {
            let options = aildb::index::Options {
                model,
                projector,
                speech_model,
                document_prefix,
                query_prefix,
                lines,
                bytes,
                store,
                groups,
                integers: int8,
                engine: aildb::embed::Options {
                    threads,
                    gpu_layers,
                    device,
                    projector: None,
                    image_tokens,
                },
                stop: None,
                scene_window_ms: None,
            };
            match (directory, repository) {
                (_, Some(from)) => index::repository(&from, output.as_deref(), &options, out),
                // clap lets this pass, since a directory and -r exclude
                // each other
                (Some(_), None) if output.is_some() => Err(Error::Usage(
                    "-o is of -r: the index of a directory is the file .aildb in it".into(),
                )),
                (Some(directory), None) => index::run(&directory, &options, out),
                (None, None) => Err(Error::Usage(
                    "an index is of a directory or of a repository, -r REPOSITORY".into(),
                )),
            }
        }
        Command::Mcp {
            directory,
            snapshot,
            model,
            projector,
            query_prefix,
            stale,
            threads,
            gpu_layers,
            device,
        } => {
            let engine = aildb::embed::Options {
                threads,
                gpu_layers,
                device,
                projector,
                image_tokens: None,
            };
            let target = match (directory, snapshot) {
                (Some(dir), None) => Ok(aildb::mcp::Target::Directory { dir, stale }),
                (None, Some(path)) if !stale && (model.is_some() || query_prefix.is_none()) => {
                    Ok(aildb::mcp::Target::File {
                        path,
                        model,
                        query_prefix: query_prefix.unwrap_or_default(),
                    })
                }
                (None, Some(_)) => Err(Error::Usage(
                    "--stale is of -d, and --query-prefix of -s with -m".into(),
                )),
                _ => Err(Error::Usage(
                    "the server is of a directory, -d DIRECTORY, or of the file of an index, -s FILE"
                        .into(),
                )),
            };
            target.and_then(|t| mcp::run(t, engine, out))
        }
        Command::Compact { file, compress } => compact::run(&file, compress, out),
        Command::Original { file, path, output } => original::run(&file, &path, &output, out),
        Command::Restore { file, output } => restore::run(&file, &output, out),
    };
    match done.and_then(|()| flush(out)) {
        Ok(()) => status::OK,
        Err(e) => {
            let _ = writeln!(err, "aildb: {e}");
            e.status()
        }
    }
}

fn flush(out: &mut dyn Write) -> Result<()> {
    out.flush()
        .map_err(|e| Error::io("cannot write the output", e))
}

/// One line of JSON written to the output.
fn line(out: &mut dyn Write, value: &serde_json::Value) -> Result<()> {
    writeln!(out, "{value}").map_err(|e| Error::io("cannot write the output", e))
}
