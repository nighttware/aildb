//! What a search by `recall` finds and misses: `make bench-recall`.
//!
//! The records are those of `benches/search.rs`, written as an index
//! of one segment, as one of `SEGMENTS` segments and as that one after
//! `compact`. The files stay in `DIR` and are used again by a run of
//! the same `N`, `D`, `CENTRES`, `MEASURE`, `SEGMENTS` and `NORMS`, of
//! any revision: `NAME.made` beside each says by which it was made, and
//! another `DIR` has them made again. Runs that start together make
//! them once: one waits for the other.
//!
//! With `NORMS=S` the length of each record is made another, from 1/S to
//! S times as great and as often below one as above: with `dot` a long
//! record is then near to many queries.
//!
//! For each file the exact answers are found once, from the vectors
//! alone, and some of them are held to every record scored by hand:
//! the searches that are timed use the integers, and have no part in
//! what they are held to. Then the same queries are searched in a row,
//! exactly, for each share of `RECALLS` and for each number of
//! `PROBES`, and, for the second of `PASSES` (2), from the last of
//! those to the first, so that none has always the warmer memory: the
//! first table, with the times of every pass. An interval is of the shares of 1000 draws of the
//! queries of the class, 95 of 100 of them.
//!
//! The second table is no search of the engine: it computes from the
//! groups part which groups a rule would read and counts the exact
//! answers that lie in them. The rule is that of `search::Reach`, with
//! the groups of the table times `more` and its share times `margin`;
//! the row of 1 and of the margin of the engine (`search::width_of`) is
//! the rule of the engine, and the run ends if, for a query and a share
//! of `RECALLS`, it does not read the groups that the engine read, in
//! the same rounds and the same order, and find the answers that the engine found. A record of a
//! group that is read is always found, so the shares are what the
//! engine would find.
//!
//! The third is of the records that the engine's rule missed for the
//! first share of `RECALLS`: whether the search ended with their group
//! still to be read, the place of the group among those of its segment,
//! the groups that the table took there, and by how much the share
//! would have to be greater to read it.
//!
//! The results stay in a directory of the run in `RUNS`: `run.txt`, what
//! was run and on what, `<layout>.csv`, a line for each query of the
//! first table, and `tables.md`, what is printed.

mod common;

use std::path::{Path, PathBuf};
use std::time::Instant;

use aildb::build::{Input, build};
use aildb::format::Measure;
use aildb::format::rows::Rows;
use aildb::search::groups::{arrange, count_within};
use aildb::search::{
    Query, first_groups, first_step, least_share, place_of, quiet_of, score, search_counted,
    search_traced, width_of,
};
use aildb::store::{Index, NewSegment, Writer, compact};
use common::{Kept, Lcg, Run, Settings, ended, env, generate, given, milliseconds};
use rayon::prelude::*;

/// The revision of the tree the bench is run in, and whether a file of
/// it differs; not that of an executable that was built before.
fn tree() -> String {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").args(args).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        out.status.success().then_some(text)
    };
    match (
        git(&["rev-parse", "HEAD"]),
        git(&["status", "--porcelain", "-uno"]),
    ) {
        (Some(head), Some(changed)) if changed.is_empty() => head,
        (Some(head), _) => format!("{head}, changed"),
        _ => "unknown".to_string(),
    }
}

/// What tells the file `path` from another: its length and the SHA-256
/// of its first and its last mebibyte. The last of an index has its
/// root.
fn mark(path: &Path) -> String {
    use sha2::Digest;
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).unwrap();
    let length = file.metadata().unwrap().len();
    let mut hash = sha2::Sha256::new();
    for from in [0, length.saturating_sub(1 << 20)] {
        let mut part = Vec::new();
        file.seek(SeekFrom::Start(from)).unwrap();
        (&file).take(1 << 20).read_to_end(&mut part).unwrap();
        hash.update(&part);
    }
    let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}, {length} bytes, SHA-256 of the first and the last MiB {hash}",
        path.display()
    )
}

/// The records of the index `from`, of one segment and no groups, as
/// `segments` equal segments, each with integers and groups.
fn cut(from: &Path, to: &Path, segments: usize) {
    let source = Index::open(from).unwrap();
    let (whole, header) = (&source.segments()[0], source.header());
    let all = source.records(whole).unwrap();
    let vectors = source.vectors(whole);
    let (d, n) = (header.dimension as usize, vectors.len() / 4);
    let n = n / d;
    let rows = Rows::whole(d * 4, vectors);
    let mut writer = Writer::create(to, header).unwrap();
    for k in 0..segments {
        let (first, end) = (k * n / segments, (k + 1) * n / segments);
        let part = Rows::whole(d * 4, &vectors[first * d * 4..end * d * 4]);
        let want = count_within(end - first, end);
        let arranged = arrange(&part, d, want, header.measure, None).unwrap();
        let order = || arranged.order.iter().map(|i| first + i as usize);
        let runs: Vec<&[u8]> = order().map(|i| rows.row(i)).collect();
        let records: Vec<_> = order().map(|i| all.get(i).unwrap().to_owned()).collect();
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
    writer.publish().unwrap();
}

/// The `limit` nearest records of the index by the definition: every
/// record is scored from its vector, and no bound leaves one out.
fn by_hand(index: &Index, q: &[f32], limit: usize) -> Vec<Place> {
    let measure = index.header().measure;
    let mut q = q.to_vec();
    if measure == Measure::Cosine {
        score::normalize(&mut q).unwrap();
    }
    let mut far: Vec<(f32, Place)> = Vec::new();
    for (n, s) in index.segments().iter().enumerate() {
        let of = |(v, record): (&[u8], u64)| {
            let far = match measure {
                Measure::L2 => score::squared_distance(&q, v),
                Measure::Cosine | Measure::Dot => -score::dot(&q, v),
            };
            (far, (n, record))
        };
        let vectors = index.vectors(s);
        let rows = vectors.par_chunks_exact(q.len() * 4).enumerate();
        far.par_extend(rows.map(|(i, v)| of((v, i as u64))));
        far.par_sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        far.truncate(limit);
    }
    far.into_iter().map(|f| f.1).collect()
}

/// A segment, and a record or a group of it.
type Place = (usize, u64);
/// How far a record is, its share of the scale of its group if the
/// group has one, and its place.
type Near = (f64, Option<f64>, Place);

/// The shares found for the queries of one class, and the 2.5th and
/// the 97.5th percentile of the mean of as many drawn from them.
fn interval(shares: &[f64]) -> (f64, f64, f64) {
    let mean = |sum: f64| sum / shares.len() as f64;
    let mut rng = Lcg(0xb007);
    let mut drawn: Vec<f64> = (0..1000)
        .map(|_| {
            let one = |_| shares[rng.next() as usize % shares.len()];
            mean((0..shares.len()).map(one).sum())
        })
        .collect();
    drawn.sort_by(f64::total_cmp);
    (mean(shares.iter().sum()), drawn[25], drawn[974])
}

/// `near` and `anywhere` as columns.
fn classes(shares: &[f64]) -> String {
    let of = |k: usize| {
        let class: Vec<f64> = shares.iter().skip(k).step_by(2).copied().collect();
        let (mean, low, high) = interval(&class);
        format!("{mean:.3} ({low:.3} to {high:.3})")
    };
    format!("{} | {}", of(0), of(1))
}

/// A group as the rule of the engine sees it for one query.
struct Seen {
    segment: usize,
    /// Its number in the segment.
    group: usize,
    /// Its place among the groups of its segment, the nearest first.
    place: usize,
    range: (u64, u64),
    expected: f64,
    scale: f64,
}

/// What a rule read for one query.
struct Read {
    records: u64,
    share: f64,
    /// The distance of the last of the nearest when it chose for the
    /// last time.
    bound: f64,
    /// For each exact answer, whether its group was read.
    found: Vec<bool>,
    /// The groups of each round, in the order they are read; those it
    /// begins with in that of their segments and numbers.
    rounds: Vec<Vec<(usize, usize)>>,
    /// Whether it ended for steps that changed nothing, with groups
    /// left that may have held a record.
    early: bool,
}

/// The rule of `search::Reach`, with the first groups
/// of each segment `more` times as many the share times `margin`, and an
/// end after `end` steps that change nothing.
fn read(
    index: &Index,
    seen: &[Seen],
    take: &[usize],
    q: &[f32],
    (answers, limit): (&[Place], usize),
    (more, margins, end): (usize, &[f64], Option<usize>),
) -> Vec<Read> {
    // the groups of the table, and where those have fewer records than
    // are asked for, the most promising of the others until they have
    let by_table = |g: &Seen| g.place < take[g.segment] * more;
    let mut held: u64 = seen.iter().filter(|g| by_table(g)).map(|g| g.range.1).sum();
    let mut rest: Vec<usize> = (0..seen.len()).filter(|i| !by_table(&seen[*i])).collect();
    rest.sort_by(|a, b| seen[*a].expected.total_cmp(&seen[*b].expected));
    let mut begins: Vec<bool> = seen.iter().map(by_table).collect();
    for i in rest {
        if held >= limit as u64 {
            break;
        }
        begins[i] = true;
        held += seen[i].range.1;
    }
    let width = q.len() * 4;
    let measure = index.header().measure;
    let before = |a: &Near, b: &Near| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2));
    // the nearest records of a group, each with its share
    let nearest = |g: &Seen| -> Vec<Near> {
        let v = index.vectors(&index.segments()[g.segment]);
        let run = &v[g.range.0 as usize * width..(g.range.0 + g.range.1) as usize * width];
        let mut far: Vec<Near> = run
            .chunks_exact(width)
            .zip(g.range.0..)
            .map(|(v, record)| {
                let far = f64::from(match measure {
                    Measure::L2 => score::squared_distance(q, v),
                    Measure::Cosine | Measure::Dot => -score::dot(q, v),
                });
                let share = (g.scale > 0.0).then_some((g.expected - far) / g.scale);
                (far, share, (g.segment, record))
            })
            .collect();
        far.sort_by(before);
        far.truncate(limit);
        far
    };
    // those of each group that a margin has read, kept for the others
    let mut known: Vec<Option<Vec<Near>>> = vec![None; seen.len()];
    let mut reads = Vec::new();
    for margin in margins {
        let mut on = begins.clone();
        let mut now: Vec<usize> = (0..seen.len()).filter(|i| on[*i]).collect();
        let mut near: Vec<Near> = Vec::new();
        let records = index.segments().iter().map(|s| s.reference.records).sum();
        let (mut step, mut quiet) = (first_step(seen.len(), records), 0);
        let (mut share, mut bound, mut first) = (0.0, f64::INFINITY, true);
        let (mut rounds, mut early) = (Vec::new(), false);
        while !now.is_empty() {
            rounds.push(
                now.iter()
                    .map(|i| (seen[*i].segment, seen[*i].group))
                    .collect(),
            );
            let new: Vec<usize> = now
                .iter()
                .copied()
                .filter(|i| known[*i].is_none())
                .collect();
            let lists: Vec<_> = new.par_iter().map(|i| nearest(&seen[*i])).collect();
            for (i, list) in new.into_iter().zip(lists) {
                known[i] = Some(list);
            }
            let last = near.get(limit - 1).map(|x| x.2);
            for i in &now {
                on[*i] = true;
                near.extend(known[*i].iter().flatten());
            }
            near.sort_by(before);
            near.truncate(limit);
            let full = near.len() == limit;
            quiet = match !first && full && near.last().map(|x| x.2) == last {
                true => quiet + 1,
                false => 0,
            };
            first = false;
            if Some(quiet) == end {
                early = true;
                break;
            }
            bound = match full {
                true => near[near.len() - 1].0,
                false => f64::INFINITY,
            };
            let most = near.iter().filter_map(|x| x.1).reduce(f64::max);
            share = most.unwrap_or(0.0).max(least_share(records, q.len()));
            let wide = (share * margin).min(1.0);
            let least = |i: usize| seen[i].expected - wide * seen[i].scale;
            now = (0..seen.len())
                .filter(|i| !on[*i] && least(*i) <= bound)
                .collect();
            now.sort_by(|a, b| {
                let place = |i: usize| (seen[i].segment, seen[i].group);
                least(*a)
                    .total_cmp(&least(*b))
                    .then(place(*a).cmp(&place(*b)))
            });
            now.truncate(step);
            step *= 2;
        }
        let mut found = vec![false; answers.len()];
        let mut records = 0;
        for (g, _) in seen.iter().zip(&on).filter(|(_, on)| **on) {
            records += g.range.1;
            for (f, (segment, record)) in found.iter_mut().zip(answers) {
                *f |= *segment == g.segment && (g.range.0..g.range.0 + g.range.1).contains(record);
            }
        }
        reads.push(Read {
            records,
            share,
            bound,
            found,
            rounds,
            early,
        });
        let read: &mut Read = reads.last_mut().unwrap();
        read.rounds[0].sort_unstable();
    }
    reads
}

/// How a search of the first table is named.
fn said_of(ask: (Option<f32>, Option<usize>)) -> String {
    match ask {
        (Some(r), _) => format!("recall {r}"),
        (_, Some(p)) => format!("probes {p}"),
        _ => "exact".to_string(),
    }
}

/// A record that the rule missed.
struct Missed {
    /// The place of its group among those of its segment, from 1.
    place: f64,
    why: Why,
}

enum Why {
    /// By how much the share would have to be greater to read its group.
    Share(f64),
    /// Its group was to be read, and the search ended before.
    Ended,
    /// Its group has no scale, so that no share reads it.
    NoScale,
}

fn share_of(found: &[bool]) -> f64 {
    found.iter().filter(|f| **f).count() as f64 / found.len() as f64
}

fn percentile(sorted: &[f64], share: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * share).round() as usize]
}

fn main() {
    let Settings {
        n,
        d,
        centres,
        asked,
        seed,
        limit,
        segments,
        passes,
        recalls,
        probes,
        margins,
        more,
        norms,
    } = ended(Settings::read(given));
    let measure = env("MEASURE", "cosine".to_string());
    let measure = ended(Measure::from_name(&measure).ok_or("MEASURE is cosine, l2 or dot".into()));
    let scaled = match norms > 1.0 {
        true => format!("-lengths{norms}"),
        false => String::new(),
    };

    let dir = PathBuf::from(env("DIR", "build/bench-recall".to_string()))
        .join(format!("{n}-{d}-{centres}-{}{scaled}", measure.name()));
    let by = format!("{} on {}", tree(), std::env::consts::ARCH);
    let files = Kept::new(&dir, &by).unwrap();
    let mut rng = Lcg(0x5eed);
    let middle: Vec<Vec<f32>> = (0..centres)
        .map(|_| (0..d).map(|_| rng.noise()).collect())
        .collect();
    let (records, vectors) = (dir.join("records.jsonl"), dir.join("vectors.f32"));
    // the numbers after the records, from which `benches/search.rs`
    // makes its queries: written last, so that it says the two are whole
    let (state, _) = files.file("state", |part| {
        generate(&records, &vectors, n, &middle, norms, &mut rng).unwrap();
        std::fs::write(part, rng.0.to_string()).unwrap();
    });
    let input = |groups: bool| Input {
        records: &records,
        vectors: Some(&vectors),
        dimension: Some(d as u32),
        measure,
        integers: groups,
        groups: groups.then_some(0),
    };
    let one = files.file("one.aildb", |part| {
        build(part, &input(true)).unwrap();
    });
    let mut layouts = vec![("1 segment".to_string(), one)];
    if segments > 1 {
        let several = files.file(&format!("{segments}.aildb"), |part| {
            let plain = dir.join("plain.aildb");
            build(&plain, &input(false)).unwrap();
            cut(&plain, part, segments);
            std::fs::remove_file(&plain).unwrap();
        });
        let again = files.file(&format!("{segments}-compacted.aildb"), |part| {
            std::fs::copy(&several.0, part).unwrap();
            compact(part).unwrap();
        });
        layouts.push((format!("{segments} segments"), several));
        layouts.push((format!("{segments} compacted"), again));
    }
    // the others may have the files now, which nothing changes
    drop(files);

    let mut rng = match seed {
        0 => Lcg(std::fs::read_to_string(state).unwrap().parse().unwrap()),
        s => Lcg(s),
    };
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
        "{n} records of {d} dimensions about {centres} centres, measure {}, {asked} queries of the seed {seed}, the {limit} nearest, {} threads on {} processors",
        measure.name(),
        rayon::current_num_threads(),
        std::thread::available_parallelism().map_or(1, |t| t.get()),
    );

    let mut said = format!(
        "seed {seed}\nthreads {}\nprocessors {}\n",
        rayon::current_num_threads(),
        std::thread::available_parallelism().map_or(1, |t| t.get()),
    );
    said += &format!("tree {}\n", tree());
    said += &format!("executable {}\n", mark(&std::env::current_exe().unwrap()));
    said += &format!(
        "N={n} D={d} CENTRES={centres} QUERIES={asked} K={limit} SEGMENTS={segments} PASSES={passes} MEASURE={} NORMS={norms} RECALLS={recalls:?} PROBES={probes:?} MARGINS={margins:?} MORE={more:?}\n",
        measure.name()
    );
    let runs = PathBuf::from(env("RUNS", "build/bench-recall-runs".to_string()));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let name = format!(
        "{n}-{d}-{centres}-{}{scaled}-{}-s{seed}",
        measure.name(),
        now.as_secs()
    );
    let run = Run::new(&runs, &name, &said).unwrap();

    let mut searched = String::new();
    let mut ruled = String::new();
    let mut missed = String::new();
    for (name, (file, made)) in &layouts {
        let index = Index::open(file).unwrap();
        let ask = |vector, recall, probes| Query {
            vector,
            limit,
            filters: &[],
            threads: 0,
            integers: true,
            probes,
            recall,
        };
        let places = |q: &Query| -> (Vec<Place>, u64, u64) {
            let (hits, counts) = search_counted(&index, q).unwrap();
            let of = hits.iter().map(|h| (h.segment, h.record)).collect();
            (of, counts.passed, counts.scored)
        };
        // the answers are of the vectors: the integers, which the
        // searches that are timed use, have no part in them. And some
        // are held to every record scored, all of them in a small index
        let exact: Vec<Vec<Place>> = queries
            .iter()
            .map(|q| {
                let asked = Query {
                    integers: false,
                    ..ask(q, None, None)
                };
                places(&asked).0
            })
            .collect();
        let held = if n <= 20_000 { asked } else { asked.min(8) };
        for (i, q) in queries.iter().take(held).enumerate() {
            assert!(
                by_hand(&index, q, limit) == exact[i],
                "the exact search is not that of every record: {name}, query {i}"
            );
        }
        run.say(&format!("index {name}: {}, {made}", mark(file)))
            .unwrap();
        run.say(&format!(
            "answers {name}: from the vectors, {held} of {asked} held to every record scored"
        ))
        .unwrap();
        let mut csv =
            "seed,query,class,search,pass,place,ms,found,wanted,read,scored\n".to_string();
        let asks: Vec<(Option<f32>, Option<usize>)> = std::iter::once((None, None))
            .chain(recalls.iter().map(|r| (Some(*r), None)))
            .chain(probes.iter().map(|p| (None, Some(*p))))
            .collect();
        let mut times = vec![Vec::new(); asks.len()];
        let mut shares = vec![Vec::new(); asks.len()];
        let mut sums = vec![(0u64, 0u64); asks.len()];
        for pass in 0..passes {
            // the searches in their order, and then from the last to the
            // first, so that none has always the warmer memory
            let order: Vec<usize> = match pass % 2 {
                0 => (0..asks.len()).collect(),
                _ => (0..asks.len()).rev().collect(),
            };
            for (place, a) in order.into_iter().enumerate() {
                let (recall, probes) = asks[a];
                let text = said_of(asks[a]);
                for q in queries.iter().take(8) {
                    places(&ask(q, recall, probes));
                }
                for (i, q) in queries.iter().enumerate() {
                    let started = Instant::now();
                    let (got, passed, scored) = places(&ask(q, recall, probes));
                    let ms = started.elapsed().as_secs_f64() * 1000.0;
                    let wanted = exact[i].len();
                    let found = exact[i].iter().filter(|p| got.contains(p)).count();
                    let class = ["near", "anywhere"][i % 2];
                    csv += &format!(
                        "{seed},{i},{class},{text},{pass},{place},{ms:.4},{found},{wanted},{passed},{scored}\n"
                    );
                    assert!(
                        asks[a] != (None, None) || found == wanted,
                        "the exact search by the integers lacks a record: {name}, query {i}"
                    );
                    times[a].push(ms);
                    let share = found as f64 / wanted as f64;
                    match pass {
                        0 => {
                            shares[a].push(share);
                            sums[a] = (sums[a].0 + passed, sums[a].1 + scored);
                        }
                        _ => assert_eq!(share, shares[a][i], "{name}, {text}, query {i}"),
                    }
                }
            }
        }
        for (a, times) in times.into_iter().enumerate() {
            let (p50, p99) = milliseconds(times);
            searched += &format!(
                "| {name} | {} | {p50:.2} | {p99:.2} | {} | {} | {} |\n",
                said_of(asks[a]),
                classes(&shares[a]),
                sums[a].0 / asked as u64,
                sums[a].1 / asked as u64
            );
        }
        run.file(&format!("{}.csv", name.replace(' ', "-")), |out| {
            out.write_all(csv.as_bytes())
        })
        .unwrap();

        // the rules, computed from the groups
        let groups: Vec<_> = index
            .segments()
            .iter()
            .map(|s| index.groups(s).unwrap().unwrap())
            .collect();
        let width = width_of(measure, recalls[0]);
        let end = quiet_of(measure, recalls[0]);
        let take: Vec<usize> = groups
            .iter()
            .map(|g| first_groups(measure, recalls[0], g))
            .collect();
        let mut table = vec![vec![(Vec::new(), [0u64; 2]); margins.len()]; more.len()];
        let mut lost: Vec<Missed> = Vec::new();
        for (i, q) in queries.iter().enumerate() {
            let mut q = q.clone();
            if measure == Measure::Cosine {
                score::normalize(&mut q).unwrap();
            }
            let length = q
                .iter()
                .map(|x| f64::from(*x) * f64::from(*x))
                .sum::<f64>()
                .sqrt();
            let q = &q;
            let seen_for = |recall: f32| -> Vec<Seen> {
                groups
                    .par_iter()
                    .enumerate()
                    .flat_map_iter(|(segment, g)| {
                        let ranked = g.ranked(measure, q);
                        let of = move |(place, r): (usize, aildb::search::groups::Ranked)| {
                            let (radius, spread) = (g.radius(r.group), g.spread(r.group));
                            let (expected, scale) =
                                place_of((measure, recall), length, r.mean, (radius, spread));
                            Seen {
                                segment,
                                group: r.group,
                                place,
                                range: g.range(r.group),
                                expected: f64::from(expected),
                                scale,
                            }
                        };
                        ranked.into_iter().enumerate().map(of)
                    })
                    .collect()
            };
            let seen = seen_for(recalls[0]);
            // the rule of the engine, for each share, against what the
            // engine reads and finds
            for recall in &recalls {
                let seen = seen_for(*recall);
                let take: Vec<usize> = groups
                    .iter()
                    .map(|g| first_groups(measure, *recall, g))
                    .collect();
                let width = width_of(measure, *recall);
                let by = (1, &[width][..], quiet_of(measure, *recall));
                let rule = read(&index, &seen, &take, q, (&exact[i], limit), by);
                let asked = ask(&queries[i], Some(*recall), None);
                let (hits, counts, mut rounds) = search_traced(&index, &asked).unwrap();
                rounds[0].sort_unstable();
                let got: Vec<Place> = hits.iter().map(|h| (h.segment, h.record)).collect();
                let found: Vec<bool> = exact[i].iter().map(|p| got.contains(p)).collect();
                assert!(
                    rule[0].rounds == rounds
                        && rule[0].records == counts.passed
                        && rule[0].found == found,
                    "the rule computed is not that of the engine: {name}, query {i}, recall {recall}"
                );
            }
            for (m, times) in more.iter().enumerate() {
                let all = read(
                    &index,
                    &seen,
                    &take,
                    q,
                    (&exact[i], limit),
                    (*times, &margins, end),
                );
                if m == 0 {
                    let all = read(
                        &index,
                        &seen,
                        &take,
                        q,
                        (&exact[i], limit),
                        (1, &[width], end),
                    );
                    for (found, (segment, record)) in all[0].found.iter().zip(&exact[i]) {
                        if !found {
                            let g = seen
                                .iter()
                                .find(|g| {
                                    g.segment == *segment
                                        && (g.range.0..g.range.0 + g.range.1).contains(record)
                                })
                                .unwrap();
                            let rule = &all[0];
                            let needed = (g.expected - rule.bound) / g.scale;
                            let why = match g.scale > 0.0 {
                                false => Why::NoScale,
                                true if rule.early && needed <= (rule.share * width).min(1.0) => {
                                    Why::Ended
                                }
                                true => Why::Share(needed / rule.share),
                            };
                            let place = (g.place + 1) as f64;
                            lost.push(Missed { place, why });
                        }
                    }
                }
                for (cell, one) in table[m].iter_mut().zip(all) {
                    cell.0.push(share_of(&one.found));
                    cell.1[i % 2] += one.records;
                }
            }
        }
        for (times, row) in more.iter().zip(&table) {
            for (margin, (shares, records)) in margins.iter().zip(row) {
                ruled += &format!(
                    "| {name} | {times} | {margin} | {} | {} | {} |\n",
                    classes(shares),
                    records[0] / asked.div_ceil(2) as u64,
                    records[1] / (asked / 2) as u64
                );
            }
        }
        let count: usize = groups.iter().map(|g| g.len()).sum();
        let of = |mut all: Vec<f64>, digits: usize| {
            all.sort_by(f64::total_cmp);
            match all.is_empty() {
                true => "- | - | -".to_string(),
                false => [0.5, 0.9, 1.0]
                    .map(|p| format!("{:.digits$}", percentile(&all, p)))
                    .join(" | "),
            }
        };
        let share = |m: &Missed| match m.why {
            Why::Share(share) => Some(share),
            _ => None,
        };
        let ended = lost.iter().filter(|m| matches!(m.why, Why::Ended));
        let none = lost.iter().filter(|m| matches!(m.why, Why::NoScale));
        missed += &format!(
            "| {name} | {count} | {} to {} | {} | {} | {} | {} | {} |\n",
            take.iter().min().unwrap(),
            take.iter().max().unwrap(),
            lost.len(),
            ended.count(),
            none.count(),
            of(lost.iter().map(|m| m.place).collect(), 0),
            of(lost.iter().filter_map(share).collect(), 2),
        );
    }
    let mut tables = String::new();
    tables += &format!(
        "\n| index | search | p50 ms | p99 ms | found near | found anywhere | records read | scored |\n|---|---|---|---|---|---|---|---|\n{searched}\n"
    );
    tables += &format!(
        "The rule computed, recall {}:\n\n| index | more | margin | found near | found anywhere | records read near | read anywhere |\n|---|---|---|---|---|---|---|\n{ruled}\n",
        recalls[0]
    );
    tables += &format!(
        "The records missed, recall {}: how many were in a group that was to be read when a step that changed nothing ended the search, and in one that no share reads; the place of their group; and of the others the share needed over the one measured. Each the median, the 90th percentile and the most:\n\n| index | groups | taken by the table | missed | ended before | no scale | place 50 | 90 | most | share 50 | 90 | most |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n{missed}",
        recalls[0]
    );
    print!("{tables}");
    run.file("tables.md", |out| out.write_all(tables.as_bytes()))
        .unwrap();
    println!("\nin {}", run.dir.display());
    run.end().unwrap();
}
