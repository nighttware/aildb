//! The measurements of `docs/performance.md`: `make bench`.
//!
//! Vectors that lie about centres are generated, an index of them is
//! built three ways (plain, with integers of 8 bits, with those and
//! groups), each is checked, and searches of it are timed warm: exact,
//! on every thread and on 1, 2, 4 and 8, with `recall`, and with a
//! filter. For the searches that may miss records the share of the
//! ten nearest that they found is counted. The same records are then
//! written as an index of `SEGMENTS` segments (16), each with integers
//! and groups of its own, as many as a segment that is appended to the
//! segments before it has, and searched; and the eighth of them that a
//! filter by the language leaves, as an index of its own.
//!
//! A second table is of the executable itself, started for each line:
//! a build, with the most anonymous memory the process was seen with
//! (Linux says it), searches with the start of the process and its
//! output in their time, the same searches each after the file was
//! taken out of the memory of the system (`dd` with `iflag=nocache`,
//! where there is one), and the compaction of the index of several
//! segments.
//!
//! The environment says how much: `N` records (100000), `D` dimensions
//! (768), `CENTRES` (256), `QUERIES` (200), half of them near a centre
//! and half anywhere, `MEASURE` (cosine), `RECALL` (0.95).

mod common;

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use aildb::build::{Input, build};
use aildb::format::Measure;
use aildb::format::rows::Rows;
use aildb::search::filter::Filter;
use aildb::search::groups::{arrange, count_within};
use aildb::search::{Query, search_counted};
use aildb::store::{Index, NewSegment, Writer};
use common::{Lcg, ended, env, milliseconds, need};

/// The names of the records of a result.
fn names(index: &Index, query: &Query) -> (Vec<String>, u64, u64) {
    let (hits, counts) = search_counted(index, query).unwrap();
    let names = hits
        .iter()
        .map(|h| {
            let s = &index.segments()[h.segment];
            index
                .records(s)
                .unwrap()
                .get(h.record as usize)
                .unwrap()
                .name
                .to_string()
        })
        .collect();
    (names, counts.passed, counts.scored)
}

struct Timed {
    p50: f64,
    p99: f64,
    /// Of the ten nearest records, the share that was found, for the
    /// queries near a centre and for those anywhere.
    found: [f64; 2],
    /// Of the records that passed the filters, the share that was
    /// scored from its vector.
    scored: f64,
}

fn timed(
    index: &Index,
    queries: &[Vec<f32>],
    filters: &[Filter],
    recall: Option<f32>,
    integers: bool,
    threads: usize,
) -> Timed {
    let query = |vector, filters, recall, integers| -> Query<'_> {
        Query {
            vector,
            limit: 10,
            filters,
            threads,
            integers,
            probes: None,
            recall,
        }
    };
    let mut times = Vec::with_capacity(queries.len());
    let (mut found, mut wanted) = ([0u64; 2], [0u64; 2]);
    let (mut scored, mut passed) = (0u64, 0u64);
    // every page of the file is read once before a time is taken
    for q in queries.iter().take(8) {
        let _ = search_counted(index, &query(q, filters, recall, integers)).unwrap();
    }
    for (i, q) in queries.iter().enumerate() {
        let started = Instant::now();
        let (got, p, s) = names(index, &query(q, filters, recall, integers));
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        passed += p;
        scored += s;
        if recall.is_some() {
            // from the vectors, and not by the integers that are timed
            let (exact, _, _) = names(index, &query(q, filters, None, false));
            wanted[i % 2] += exact.len() as u64;
            found[i % 2] += exact.iter().filter(|n| got.contains(n)).count() as u64;
        }
    }
    let (p50, p99) = milliseconds(times);
    Timed {
        p50,
        p99,
        found: [0, 1].map(|k| match wanted[k] {
            0 => 1.0,
            w => found[k] as f64 / w as f64,
        }),
        scored: if passed == 0 {
            0.0
        } else {
            scored as f64 / passed as f64
        },
    }
}

/// The anonymous memory of the process `pid` as the system says it
/// now, in bytes: what it holds that is no page of a file. Linux
/// alone has the file that says it.
fn anonymous(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status.lines().find(|l| l.starts_with("RssAnon:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

/// `aildb` run with `args` to its end: its seconds, and the most
/// anonymous memory it was seen with, asked every 2 milliseconds.
fn command(args: &[&std::ffi::OsStr]) -> (f64, Option<u64>) {
    let started = Instant::now();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args(args)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut most = None;
    let status = loop {
        if let Some(now) = anonymous(child.id()) {
            most = Some(most.map_or(now, |m: u64| m.max(now)));
        }
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert!(status.success(), "aildb {args:?}");
    (started.elapsed().as_secs_f64(), most)
}

/// The pages of `file` taken out of the memory of the system, so that
/// the next read of it is from the disk: whether `dd` did it.
fn forget(file: &Path) -> bool {
    std::process::Command::new("dd")
        .arg(format!("if={}", file.display()))
        .args(["iflag=nocache", "count=0", "status=none"])
        .status()
        .is_ok_and(|s| s.success())
}

fn main() {
    // cargo gives a bench its own arguments, which are not read
    let n: usize = env("N", 100_000);
    let d: usize = env("D", 768);
    let centres: usize = env("CENTRES", 256);
    let asked: usize = env("QUERIES", 200);
    let recall: f32 = env("RECALL", 0.95);
    let measure = Measure::from_name(&env("MEASURE", "cosine".to_string())).expect("MEASURE");
    let segments: usize = env("SEGMENTS", 16.clamp(1, n.max(1)));
    ended(need(
        n >= 1 && d >= 1 && centres >= 1,
        "N, D, CENTRES",
        "1 or more each",
    ));
    ended(need(asked >= 2, "QUERIES", "2 or more"));
    ended(need(
        recall > 0.0 && recall <= 1.0,
        "RECALL",
        "above 0 and at most 1",
    ));
    ended(need(
        (1..=n).contains(&segments),
        "SEGMENTS",
        "1 or more, and no more than N",
    ));
    let dir = tempfile::tempdir().unwrap();
    let mut rng = Lcg(0x5eed);

    let started = Instant::now();
    let middle: Vec<Vec<f32>> = (0..centres)
        .map(|_| (0..d).map(|_| rng.noise()).collect())
        .collect();
    let records = dir.path().join("records.jsonl");
    let vectors = dir.path().join("vectors.f32");
    // the records of one language, an eighth of them, apart: what an
    // index of them alone costs a search, which is the least that a
    // filter by the language could cost
    let records_of_one = dir.path().join("records-l3.jsonl");
    let vectors_of_one = dir.path().join("vectors-l3.f32");
    {
        let create = |path| std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let (mut r, mut v) = (create(&records), create(&vectors));
        let (mut r1, mut v1) = (create(&records_of_one), create(&vectors_of_one));
        for i in 0..n {
            let c = &middle[rng.next() as usize % centres];
            let line = format!(
                "{{\"name\":\"r{i}\",\"fields\":{{\"language\":\"l{}\",\"path\":\"dir{}/f{i}\",\"n\":{i}}}}}",
                i % 8,
                i % 16
            );
            for x in c {
                let bytes = (x + rng.noise() * 0.35).to_le_bytes();
                v.write_all(&bytes).unwrap();
                if i % 8 == 3 {
                    v1.write_all(&bytes).unwrap();
                }
            }
            writeln!(r, "{line}").unwrap();
            if i % 8 == 3 {
                writeln!(r1, "{line}").unwrap();
            }
        }
    }
    let queries: Vec<Vec<f32>> = (0..asked)
        .map(|i| match i % 2 {
            0 => {
                let c = &middle[rng.next() as usize % centres];
                c.iter().map(|x| x + rng.noise() * 0.35).collect()
            }
            _ => (0..d).map(|_| rng.noise()).collect(),
        })
        .collect();
    println!(
        "{n} records of {d} dimensions about {centres} centres, measure {}, {asked} queries, {} threads; generated in {:.1} s",
        measure.name(),
        std::thread::available_parallelism().map_or(1, |t| t.get()),
        started.elapsed().as_secs_f64()
    );
    println!();
    println!("| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |");
    println!("|---|---|---|---|---|---|---|---|---|");

    let variants: [(&str, bool, bool); 3] = [
        ("plain", false, false),
        ("int8", true, false),
        ("int8, groups", true, true),
    ];
    for (name, integers, groups) in variants {
        let file = dir.path().join("index.aildb");
        let started = Instant::now();
        let built = build(
            &file,
            &Input {
                records: &records,
                vectors: Some(&vectors),
                dimension: Some(d as u32),
                measure,
                integers,
                groups: groups.then_some(0),
            },
        )
        .unwrap();
        let build_s = started.elapsed().as_secs_f64();
        let index = Index::open(&file).unwrap();
        let started = Instant::now();
        index.verify().unwrap();
        let check_s = started.elapsed().as_secs_f64();
        let row = |search: &str, t: &Timed, with_found: bool| {
            let found = match with_found {
                true => format!("{:.3} near, {:.3} anywhere", t.found[0], t.found[1]),
                false => "all".to_string(),
            };
            println!(
                "| {name} | {build_s:.1} | {} | {check_s:.2} | {search} | {:.2} | {:.2} | {found} | {:.4} |",
                built.bytes, t.p50, t.p99, t.scored
            );
        };
        row(
            "exact",
            &timed(&index, &queries, &[], None, integers, 0),
            false,
        );
        if integers && !groups {
            let all = std::thread::available_parallelism().map_or(1, |t| t.get());
            for threads in [1, 2, 4, 8] {
                if threads >= all {
                    break;
                }
                let text = match threads {
                    1 => "exact, 1 thread".to_string(),
                    n => format!("exact, {n} threads"),
                };
                row(
                    &text,
                    &timed(&index, &queries, &[], None, integers, threads),
                    false,
                );
            }
        }
        if groups {
            let text = format!("recall {recall}");
            row(
                &text,
                &timed(&index, &queries, &[], Some(recall), integers, 0),
                true,
            );
        }
        if name == "plain" || groups {
            let language = [Filter::parse("language=l3").unwrap()];
            row(
                "exact, language=l3",
                &timed(&index, &queries, &language, None, integers, 0),
                false,
            );
            let prefix = [Filter::parse("path^=dir5/").unwrap()];
            row(
                "exact, path^=dir5/",
                &timed(&index, &queries, &prefix, None, integers, 0),
                false,
            );
        }
        drop(index);
        let _ = std::fs::remove_file(Path::new(&file));
    }

    // the same records as an index of several segments, each with
    // integers and groups of its own, as runs of `aildb index` leave
    // one: the records in their order, cut into equal parts
    let plain = dir.path().join("plain.aildb");
    build(
        &plain,
        &Input {
            records: &records,
            vectors: Some(&vectors),
            dimension: Some(d as u32),
            measure,
            integers: false,
            groups: None,
        },
    )
    .unwrap();
    let source = Index::open(&plain).unwrap();
    let whole = &source.segments()[0];
    let all = source.records(whole).unwrap();
    let rows = Rows::whole(d * 4, source.vectors(whole));
    let file = dir.path().join("index.aildb");
    let started = Instant::now();
    let mut writer = Writer::create(&file, source.header()).unwrap();
    for k in 0..segments {
        let (first, end) = (k * n / segments, (k + 1) * n / segments);
        let part = Rows::whole(d * 4, &source.vectors(whole)[first * d * 4..end * d * 4]);
        let arranged = arrange(&part, d, count_within(end - first, end), measure, None).unwrap();
        let runs: Vec<&[u8]> = arranged
            .order
            .iter()
            .map(|i| rows.row(first + i as usize))
            .collect();
        let records: Vec<_> = arranged
            .order
            .iter()
            .map(|i| all.get(first + i as usize).unwrap().to_owned())
            .collect();
        writer
            .add(&NewSegment {
                vectors: &runs,
                records: &records,
                data: None,
                integers: true,
                groups: Some(&arranged.part),
            })
            .unwrap();
    }
    let bytes = writer.publish().unwrap();
    drop(writer);
    let build_s = started.elapsed().as_secs_f64();
    let index = Index::open(&file).unwrap();
    let started = Instant::now();
    index.verify().unwrap();
    let check_s = started.elapsed().as_secs_f64();
    for (search, recall) in [
        ("exact".to_string(), None),
        (format!("recall {recall}"), Some(recall)),
    ] {
        let t = timed(&index, &queries, &[], recall, true, 0);
        let found = match recall {
            Some(_) => format!("{:.3} near, {:.3} anywhere", t.found[0], t.found[1]),
            None => "all".to_string(),
        };
        println!(
            "| int8, groups, {segments} segments | {build_s:.1} | {bytes} | {check_s:.2} | {search} | {:.2} | {:.2} | {found} | {:.4} |",
            t.p50, t.p99, t.scored
        );
    }
    drop(index);
    drop(source);

    // the records of one language as an index of their own
    if n >= 8 {
        let file = dir.path().join("one.aildb");
        let started = Instant::now();
        let built = build(
            &file,
            &Input {
                records: &records_of_one,
                vectors: Some(&vectors_of_one),
                dimension: Some(d as u32),
                measure,
                integers: true,
                groups: Some(0),
            },
        )
        .unwrap();
        let build_s = started.elapsed().as_secs_f64();
        let index = Index::open(&file).unwrap();
        let started = Instant::now();
        index.verify().unwrap();
        let check_s = started.elapsed().as_secs_f64();
        let t = timed(&index, &queries, &[], None, true, 0);
        println!(
            "| int8, groups, of language=l3 alone | {build_s:.1} | {} | {check_s:.2} | exact | {:.2} | {:.2} | all | {:.4} |",
            built.bytes, t.p50, t.p99, t.scored
        );
    }

    // the executable itself: a build with the memory it took, and
    // searches with the start of the process and its output in their
    // time, warm and then each after the file was taken out of the
    // memory of the system
    println!();
    println!("| by the command | s | memory MiB | p50 ms | p99 ms |");
    println!("|---|---|---|---|---|");
    let dimension = d.to_string();
    let file = dir.path().join("command.aildb");
    let mebibytes = |m: Option<u64>| match m {
        Some(m) => format!("{:.1}", m as f64 / (1 << 20) as f64),
        None => "-".to_string(),
    };
    for (name, more) in [
        ("build --int8", &["--int8"][..]),
        ("build --int8 -g", &["--int8", "-g"]),
    ] {
        let mut args: Vec<&std::ffi::OsStr> = vec![
            "build".as_ref(),
            file.as_os_str(),
            "-r".as_ref(),
            records.as_os_str(),
            "-v".as_ref(),
            vectors.as_os_str(),
            "-d".as_ref(),
            dimension.as_ref(),
            "-m".as_ref(),
            measure.name().as_ref(),
        ];
        args.extend(more.iter().map(std::ffi::OsStr::new));
        let (seconds, memory) = command(&args);
        println!("| {name} | {seconds:.1} | {} | | |", mebibytes(memory));
    }
    let texts: Vec<String> = queries
        .iter()
        .map(|q| {
            let numbers: Vec<String> = q.iter().map(|x| x.to_string()).collect();
            numbers.join(",")
        })
        .collect();
    let search = |text: &String| {
        let args: [&std::ffi::OsStr; 6] = [
            "search".as_ref(),
            file.as_os_str(),
            "-x".as_ref(),
            text.as_ref(),
            "-k".as_ref(),
            "10".as_ref(),
        ];
        command(&args).0 * 1000.0
    };
    for text in texts.iter().take(4) {
        search(text);
    }
    let (p50, p99) = milliseconds(texts.iter().take(50).map(search).collect());
    println!("| search, exact | | | {p50:.2} | {p99:.2} |");
    let mut cold = Vec::new();
    for text in texts.iter().take(8) {
        if !forget(&file) {
            break;
        }
        cold.push(search(text));
    }
    if cold.len() == 8 {
        let (p50, p99) = milliseconds(cold);
        println!("| search, exact, cold | | | {p50:.2} | {p99:.2} |");
    }
    // and the index of several segments written again as one, as a
    // run of `aildb index` does when it has left too many
    let several = dir.path().join("index.aildb");
    let (seconds, memory) = command(&["compact".as_ref(), several.as_os_str()]);
    println!(
        "| compact, {segments} segments | {seconds:.1} | {} | | |",
        mebibytes(memory)
    );
}
