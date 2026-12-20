//! The evaluation of the scenes of a video of `docs/evaluation.md`:
//! `make eval-media MODEL=FILE PROJECTOR=FILE`.
//!
//! `eval_media DIRECTORY QUERIES MODEL PROJECTOR WINDOW` indexes the
//! directory, a copy of `example/eval-media/files`, with a model that
//! embeds images and with the window of the scenes `WINDOW`, in
//! milliseconds, 0 for none (`aildb::index::scene::Policy`), and says
//! the time of the run, the most memory the process had, where the
//! system says it, and the records and the bytes of the index. Then
//! it asks the index each query of `QUERIES`: a line of a kind, the
//! words and the answers, with tabs between them. An answer is a
//! path, or `PATH:START-END` for the scene of a video whose frame is
//! shown in those milliseconds; several are parted by `|`, and the
//! first is the place that the query names, the others what shows
//! the same thing elsewhere; `-` is a query that nothing answers.
//!
//! Of each query it prints the place of the first record that is the
//! place named, among all records; the place of the first record
//! that is any of the answers; and the place of the one named among
//! the records of its file alone, which says whether the video has a
//! frame of what is asked and whether it is before its other frames.
//! Then how many are within 1 and 5, how many of the first five
//! results of the queries are of the file of a result before them,
//! and the first score of the queries that nothing answers beside
//! the least first score of the others.

use std::path::Path;
use std::process::ExitCode;

use aildb::embed;
use aildb::error::{Error, Result};
use aildb::index::source::{self, Place, Source};
use aildb::index::{Options, Texts, index_path, run};
use aildb::search::{MAX_LIMIT, Query, search};
use aildb::store::Index;

/// An answer of a query: a path, and the interval its frame is in.
struct Answer {
    path: String,
    interval: Option<(u64, u64)>,
}

fn answers(said: &str, line: usize) -> Result<Vec<Answer>> {
    let wrong = || {
        Error::invalid(format!(
            "line {line} of the queries has an answer that is no path and no PATH:START-END: {said}"
        ))
    };
    if said == "-" {
        return Ok(Vec::new());
    }
    said.split('|')
        .map(|one| match one.rsplit_once(':') {
            None => Ok(Answer {
                path: one.to_string(),
                interval: None,
            }),
            Some((path, times)) => {
                let (start, end) = times.split_once('-').ok_or_else(wrong)?;
                let number = |text: &str| text.parse::<u64>().map_err(|_| wrong());
                Ok(Answer {
                    path: path.to_string(),
                    interval: Some((number(start)?, number(end)?)),
                })
            }
        })
        .collect()
}

/// Whether a record is the answer: of its path, and for an interval
/// a scene whose frame is shown in it.
fn is(source: &Source, answer: &Answer) -> bool {
    if source.path != answer.path {
        return false;
    }
    match (answer.interval, &source.place) {
        (None, _) => true,
        (
            Some((start, end)),
            Place::Interval {
                frame_ms: Some(frame),
                ..
            },
        ) => (start..end).contains(frame),
        _ => false,
    }
}

/// The most memory this process had, as Linux says it.
fn most_memory() -> Option<String> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    Some(line["VmHWM:".len()..].trim().to_string())
}

fn place(found: Option<usize>) -> String {
    found.map_or("none".to_string(), |p| p.to_string())
}

fn evaluate(dir: &Path, queries: &Path, model: &str, projector: &str, window: u64) -> Result<()> {
    let text = std::fs::read_to_string(queries)
        .map_err(|e| Error::io(format!("cannot read {}", queries.display()), e))?;
    // on the device that the script names in its report
    let engine = embed::Options {
        device: std::env::var("AILDB_DEVICE").ok(),
        ..embed::Options::default()
    };
    let options = Options {
        model: Some(model.to_string()),
        projector: Some(projector.to_string()),
        speech_model: Some(String::new()),
        engine: engine.clone(),
        scene_window_ms: Some(window),
        ..Options::default()
    };
    let began = std::time::Instant::now();
    let made = run(dir, &options, &mut |_| {})?;
    let seconds = began.elapsed().as_secs_f64();
    match window {
        0 => println!("no window"),
        _ => println!("window {window} ms"),
    }
    let memory = most_memory().map_or("the most memory was not measured".to_string(), |m| {
        format!("at most {m} of memory")
    });
    println!(
        "{} files indexed in {seconds:.1} s, {memory}: {} records, {} bytes",
        made.files, made.records, made.bytes
    );
    for skipped in &made.skipped {
        println!("not read: {}: {}", skipped.path, skipped.reason);
    }
    for part in &made.incomplete {
        println!("not whole: {}, {}: {}", part.path, part.track, part.reason);
    }

    let mut texts = Texts::open(dir, &engine)?;
    let index = Index::open(&index_path(dir))?;
    // the places of each query that something answers, and the first
    // score of each
    let mut places: Vec<[Option<usize>; 3]> = Vec::new();
    let (mut answered, mut absent) = (Vec::new(), Vec::new());
    let mut repeated = 0;
    println!(" named    any  in file  kind     query  [first]");
    for (n, line) in text.lines().enumerate() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [kind, words, said] = parts[..] else {
            return Err(Error::invalid(format!(
                "line {} of the queries is not a kind, words and answers",
                n + 1
            )));
        };
        let wanted = answers(said, n + 1)?;
        let vector = texts.query(words)?;
        let hits = search(
            &index,
            &Query {
                vector: &vector,
                limit: MAX_LIMIT,
                filters: &[],
                threads: 0,
                integers: true,
                probes: None,
                recall: None,
            },
        )?;
        let (mut named, mut any, mut in_file) = (None, None, None);
        let (mut of_file, mut first) = (0, String::new());
        let mut before: Vec<String> = Vec::new();
        for (rank, hit) in hits.iter().enumerate() {
            let s = &index.segments()[hit.segment];
            let record = index.records(s)?.get(hit.record as usize)?;
            if rank == 0 {
                first = format!("{} {:.3}", record.name, hit.score);
                match wanted.is_empty() {
                    true => absent.push(hit.score),
                    false => answered.push(hit.score),
                }
            }
            let Some(source) = source::of(&record) else {
                continue;
            };
            if rank < 5 {
                repeated += usize::from(before.contains(&source.path));
                before.push(source.path.clone());
            }
            let Some(target) = wanted.first() else {
                continue;
            };
            if source.path == target.path {
                of_file += 1;
            }
            if is(&source, target) {
                named = named.or(Some(rank + 1));
                in_file = in_file.or(Some(of_file));
            }
            if wanted.iter().any(|answer| is(&source, answer)) {
                any = any.or(Some(rank + 1));
            }
        }
        match wanted.is_empty() {
            true => println!("     -      -        -  {kind:<7}  {words}  [{first}]"),
            false => {
                println!(
                    "{:>6} {:>6} {:>8}  {kind:<7}  {words}  [{first}]",
                    place(named),
                    place(any),
                    place(in_file)
                );
                places.push([named, any, in_file]);
            }
        }
    }
    println!();
    let within = |which: usize, k: usize| {
        places
            .iter()
            .filter(|p| p[which].is_some_and(|p| p <= k))
            .count()
    };
    println!(
        "{} queries that something answers: the place named within 1 for {} and within 5 for {}; any answer within 1 for {} and within 5 for {}; the place named first of its file for {}",
        places.len(),
        within(0, 1),
        within(0, 5),
        within(1, 1),
        within(1, 5),
        within(2, 1),
    );
    println!("{repeated} of the first five results are of the file of a result before them");
    let least = answered.iter().copied().fold(f32::INFINITY, f32::min);
    let most = absent.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if !absent.is_empty() && !answered.is_empty() {
        println!(
            "{} queries that nothing answers: a first score of at most {most:.3}, and of at least {least:.3} for the others",
            absent.len()
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [dir, queries, model, projector, window] => match window.parse::<u64>() {
            Ok(window) => evaluate(Path::new(dir), Path::new(queries), model, projector, window),
            Err(_) => Err(Error::invalid(format!(
                "{window} is no window in milliseconds"
            ))),
        },
        _ => {
            eprintln!("usage: eval_media DIRECTORY QUERIES MODEL PROJECTOR WINDOW");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("eval_media: {e}");
            ExitCode::from(e.status() as u8)
        }
    }
}
