//! The measurements of `docs/performance.md`: `make bench`.
//!
//! Vectors that lie about centres are generated, an index of them is
//! built three ways (plain, with integers of 8 bits, with those and
//! groups), each is checked, and searches of it are timed warm: exact,
//! on every thread and on 1, 2, 4 and 8, with `recall`, and with a
//! filter. A number of threads is timed twice: with those that each
//! search starts, as `threads` of `Query` does, and with threads that
//! are `kept` for all the queries. The ten nearest of each query are found
//! before, from the vectors: an exact search has to find them in their
//! order, and for one that may miss records the share that it found is
//! counted. The searches are timed in one order and then in the other,
//! `PASSES` (2) times together. The same records are then
//! written as an index of `SEGMENTS` segments (16), each with integers
//! and groups of its own, as many as a segment that is appended to the
//! segments before it has, and searched; and the eighth of them that a
//! filter by the language leaves, as an index of its own.
//!
//! A second table is of the executable itself, started for each line:
//! a build, and in a run of its own the most anonymous memory the
//! process was seen with (Linux says it), searches with the start of the process and its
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
use aildb::format::rows::Rows;
use aildb::search::filter::Filter;
use aildb::search::groups::{arrange, count_within};
use aildb::search::{Query, search_counted};
use aildb::store::{Index, NewSegment, Writer};
use common::{Lcg, Shape, ended, env, given, held_to, milliseconds, need, order, threads};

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

/// Where the threads of a search come from.
#[derive(Clone, Copy)]
enum Threads {
    /// Those of the process, one for each processor if nothing says
    /// another number.
    Process,
    /// As many as this, started once for all the queries.
    Kept(usize),
    /// As many as this, started by each search: `aildb search -t`.
    Started(usize),
}

/// A search that is timed.
struct Ask<'a> {
    name: String,
    filters: &'a [Filter],
    recall: Option<f32>,
    threads: Threads,
}

impl<'a> Ask<'a> {
    fn of(name: &str, filters: &'a [Filter], recall: Option<f32>) -> Ask<'a> {
        Ask {
            name: name.to_string(),
            filters,
            recall,
            threads: Threads::Process,
        }
    }
}

/// Each of `asks` timed with every query, in both orders by turns. What
/// the searches are held to is found before a time is taken, from the
/// vectors and not by the integers; one without `recall` has to find
/// it whole and in its order.
fn timed(
    index: &Index,
    queries: &[Vec<f32>],
    asks: &[Ask],
    integers: bool,
    passes: usize,
) -> Vec<Timed> {
    let wanted: Vec<Vec<Vec<String>>> = asks
        .iter()
        .map(|ask| {
            let of = |q: &Vec<f32>| {
                let exact = Query {
                    vector: q,
                    limit: 10,
                    filters: ask.filters,
                    threads: 0,
                    integers: false,
                    probes: None,
                    recall: None,
                };
                names(index, &exact).0
            };
            queries.iter().map(of).collect()
        })
        .collect();
    let mut times = vec![Vec::new(); asks.len()];
    let mut found = vec![[0u64; 2]; asks.len()];
    let mut sums = vec![(0u64, 0u64); asks.len()];
    for pass in 0..passes {
        for a in order(asks.len(), pass) {
            let ask = &asks[a];
            let query = |q| Query {
                vector: q,
                limit: 10,
                filters: ask.filters,
                threads: match ask.threads {
                    Threads::Started(n) => n,
                    Threads::Process | Threads::Kept(_) => 0,
                },
                integers,
                probes: None,
                recall: ask.recall,
            };
            let mut all = || {
                // every page of the file is read once before a time is
                // taken
                for q in queries.iter().take(8) {
                    names(index, &query(q));
                }
                for (i, q) in queries.iter().enumerate() {
                    let started = Instant::now();
                    let (got, passed, scored) = names(index, &query(q));
                    times[a].push(started.elapsed().as_secs_f64() * 1000.0);
                    let had = held_to(&wanted[a][i], &got, ask.recall.is_none())
                        .unwrap_or_else(|e| panic!("{}, query {i}: {e}", ask.name));
                    if pass == 0 {
                        found[a][i % 2] += had as u64;
                        sums[a] = (sums[a].0 + passed, sums[a].1 + scored);
                    }
                }
            };
            match ask.threads {
                Threads::Kept(n) => rayon::ThreadPoolBuilder::new()
                    .num_threads(n)
                    .build()
                    .unwrap()
                    .install(all),
                _ => all(),
            }
        }
    }
    let share = |part: u64, of: u64, none: f64| match of {
        0 => none,
        of => part as f64 / of as f64,
    };
    (0..asks.len())
        .map(|a| {
            let (p50, p99) = milliseconds(std::mem::take(&mut times[a]));
            let of = |k: usize| wanted[a].iter().skip(k).step_by(2).map(|w| w.len() as u64);
            Timed {
                p50,
                p99,
                found: [0, 1].map(|k| share(found[a][k], of(k).sum(), 1.0)),
                scored: share(sums[a].1, sums[a].0, 0.0),
            }
        })
        .collect()
}

/// The rows of `asks`: `index` is the columns before them.
fn print_rows(index: &str, asks: &[Ask], timed: &[Timed]) {
    for (ask, t) in asks.iter().zip(timed) {
        let found = match ask.recall {
            Some(_) => format!("{:.3} near, {:.3} anywhere", t.found[0], t.found[1]),
            None => "all".to_string(),
        };
        println!(
            "| {index} | {} | {:.2} | {:.2} | {found} | {:.4} |",
            ask.name, t.p50, t.p99, t.scored
        );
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

fn command(args: &[&std::ffi::OsStr]) -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"));
    command.args(args).stdout(std::process::Stdio::null());
    command
}

/// The seconds that `aildb` with `args` takes to its end, which is
/// waited for and not asked for.
fn seconds(args: &[&std::ffi::OsStr]) -> f64 {
    let started = Instant::now();
    let status = command(args).status().unwrap();
    let seconds = started.elapsed().as_secs_f64();
    assert!(status.success(), "aildb {args:?}");
    seconds
}

/// The most anonymous memory that a run of `aildb` with `args` was seen
/// with, asked every 2 milliseconds: a run of its own, whose time is
/// not taken.
fn memory(args: &[&std::ffi::OsStr]) -> Option<u64> {
    let mut child = command(args).spawn().unwrap();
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
    most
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
    let Shape {
        n,
        d,
        centres,
        asked,
        segments,
        passes,
        measure,
    } = ended(Shape::read(given));
    let recall: f32 = env("RECALL", 0.95);
    ended(need(
        recall > 0.0 && recall <= 1.0,
        "RECALL",
        "above 0 and at most 1",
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
        "{n} records of {d} dimensions about {centres} centres, measure {}, {asked} queries, {}; generated in {:.1} s",
        measure.name(),
        threads(),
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
        let language = [Filter::parse("language=l3").unwrap()];
        let prefix = [Filter::parse("path^=dir5/").unwrap()];
        let mut asks = vec![Ask::of("exact", &[], None)];
        if integers && !groups {
            for count in [1, 2, 4, 8] {
                if count >= rayon::current_num_threads() {
                    break;
                }
                let text = match count {
                    1 => "1 thread".to_string(),
                    n => format!("{n} threads"),
                };
                let mut of = |name: String, threads| {
                    asks.push(Ask {
                        threads,
                        ..Ask::of(&name, &[], None)
                    })
                };
                of(format!("exact, {text}"), Threads::Started(count));
                of(format!("exact, {text} kept"), Threads::Kept(count));
            }
        }
        if groups {
            asks.push(Ask::of(&format!("recall {recall}"), &[], Some(recall)));
        }
        if name == "plain" || groups {
            asks.push(Ask::of("exact, language=l3", &language, None));
            asks.push(Ask::of("exact, path^=dir5/", &prefix, None));
        }
        let timed = timed(&index, &queries, &asks, integers, passes);
        let index_is = format!("{name} | {build_s:.1} | {} | {check_s:.2}", built.bytes);
        print_rows(&index_is, &asks, &timed);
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
    let asks = [
        Ask::of("exact", &[], None),
        Ask::of(&format!("recall {recall}"), &[], Some(recall)),
    ];
    let of_all = timed(&index, &queries, &asks, true, passes);
    let index_is =
        format!("int8, groups, {segments} segments | {build_s:.1} | {bytes} | {check_s:.2}");
    print_rows(&index_is, &asks, &of_all);
    drop(index);
    drop(source);
    // what it was cut from is not read again, and a run of ten million
    // records has no room to spare
    let _ = std::fs::remove_file(&plain);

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
        let asks = [Ask::of("exact", &[], None)];
        let of_one = timed(&index, &queries, &asks, true, passes);
        let index_is = format!(
            "int8, groups, of language=l3 alone | {build_s:.1} | {} | {check_s:.2}",
            built.bytes
        );
        print_rows(&index_is, &asks, &of_one);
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
        let took = seconds(&args);
        let held = memory(&args);
        println!("| {name} | {took:.1} | {} | | |", mebibytes(held));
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
        seconds(&args) * 1000.0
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
    let again = dir.path().join("again.aildb");
    std::fs::copy(&several, &again).unwrap();
    let took = seconds(&["compact".as_ref(), several.as_os_str()]);
    let held = memory(&["compact".as_ref(), again.as_os_str()]);
    println!(
        "| compact, {segments} segments | {took:.1} | {} | | |",
        mebibytes(held)
    );
}
