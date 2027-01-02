//! The groups of a segment: a search without probes prints what a
//! search of every record prints and reads fewer records, a search
//! with probes reads the nearest groups alone, and `check` holds a
//! file to what the bounds need.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use aildb::format::record::{Record, Value};
use aildb::format::rows::Rows;
use aildb::format::{Header, Measure};
use aildb::search::filter::Filter;
use aildb::search::groups::{arrange, count_within, default_count, permute, reorder};
use aildb::search::score::{dot, normalize, squared_distance};
use aildb::search::{
    Counts, Hit, Query, Rounds, first_step, least_share, quiet_of, search_counted, search_traced,
};
use aildb::store::{Index, NewSegment, Writer, compact};
use common::{aildb, on, write};

struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }

    fn unit(&mut self) -> f32 {
        (self.next() % 2_000_001) as f32 / 1_000_000.0 - 1.0
    }
}

const DIMENSION: usize = 12;
const COUNT: usize = 6000;

/// Vectors about thirty centres, written as the records of `build`:
/// the name of each is its number.
fn records(numbers: &mut Numbers) -> (String, Vec<Vec<f32>>) {
    let centres: Vec<Vec<f32>> = (0..30)
        .map(|_| (0..DIMENSION).map(|_| numbers.unit()).collect())
        .collect();
    let mut text = String::new();
    let mut vectors = Vec::new();
    for i in 0..COUNT {
        let v: Vec<f32> = centres[i % 30]
            .iter()
            .map(|c| c + 0.08 * numbers.unit())
            .collect();
        let list: Vec<String> = v.iter().map(|x| x.to_string()).collect();
        text.push_str(&format!(
            "{{\"name\":\"{i}\",\"vector\":[{}],\"data\":\"d{i}\"}}\n",
            list.join(",")
        ));
        vectors.push(v);
    }
    (text, vectors)
}

fn build(dir: &Path, name: &str, records: &Path, measure: Measure, more: &[&str]) -> PathBuf {
    let out = dir.join(name);
    let mut args = vec![
        "build".as_ref(),
        out.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
        "-m".as_ref(),
        measure.name().as_ref(),
    ];
    args.extend(more.iter().map(std::ffi::OsStr::new));
    let r = aildb(&args);
    assert_eq!(r.code, Some(0), "{}", r.err);
    out
}

/// The names and the bits of the scores of a result.
fn named(index: &Index, hits: &[Hit]) -> Vec<(String, u32)> {
    hits.iter()
        .map(|h| {
            let s = &index.segments()[h.segment];
            let name = index
                .records(s)
                .unwrap()
                .get(h.record as usize)
                .unwrap()
                .name
                .to_string();
            (name, h.score.to_bits())
        })
        .collect()
}

/// Records of names that no two share, so that one found in place of
/// another of the same score is seen.
fn numbered(count: usize) -> Vec<Record> {
    (0..count).map(|i| Record::new(i.to_string())).collect()
}

fn run(
    index: &Index,
    q: &[f32],
    limit: usize,
    probes: Option<usize>,
    recall: Option<f32>,
) -> (Vec<(String, u32)>, Counts) {
    let query = Query {
        vector: q,
        limit,
        filters: &[],
        integers: true,
        probes,
        recall,
        threads: 0,
    };
    let (hits, counts) = search_counted(index, &query).unwrap();
    (named(index, &hits), counts)
}

#[test]
fn a_search_without_probes_is_exact_and_reads_less() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(21);
    let (text, vectors) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    for measure in [Measure::Cosine, Measure::L2, Measure::Dot] {
        let plain = Index::open(&build(dir.path(), "plain", &file, measure, &[])).unwrap();
        let path = build(dir.path(), "grouped", &file, measure, &["-g"]);
        assert_eq!(on("check", &path).code, Some(0));
        let grouped = Index::open(&path).unwrap();
        let groups = grouped.groups(&grouped.segments()[0]).unwrap().unwrap();
        // the square root of 6000 is 77; a group that got no record is
        // not kept
        assert!(
            groups.len() > 20 && groups.len() <= 77,
            "{} groups",
            groups.len()
        );
        let mut less = 0;
        for round in 0..12 {
            // near a record, between records, and far from all of them
            let q: Vec<f32> = match round % 3 {
                0 => vectors[round * 97]
                    .iter()
                    .map(|x| x + 0.01 * numbers.unit())
                    .collect(),
                1 => (0..DIMENSION).map(|_| numbers.unit()).collect(),
                _ => (0..DIMENSION).map(|_| 5.0 * numbers.unit()).collect(),
            };
            for limit in [1, 10, 100] {
                let (want, all) = run(&plain, &q, limit, None, None);
                let (found, read) = run(&grouped, &q, limit, None, None);
                assert_eq!(found, want, "{}, round {round}, {limit}", measure.name());
                assert_eq!(all.passed, COUNT as u64);
                assert!(read.passed <= COUNT as u64);
                if round % 3 == 0 && limit == 10 && read.passed < COUNT as u64 / 4 {
                    less += 1;
                }
            }
        }
        // a query at a record leaves most groups out. Not for the
        // product: there a far, long vector can win, and the bound of
        // a group seldom leaves one out
        if measure != Measure::Dot {
            assert_eq!(less, 4, "{}", measure.name());
        }
    }
}

#[test]
fn probes_and_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(22);
    let (text, vectors) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    for measure in [Measure::Cosine, Measure::L2] {
        let path = build(dir.path(), "g", &file, measure, &["-g", "40"]);
        let index = Index::open(&path).unwrap();
        let groups = index.groups(&index.segments()[0]).unwrap().unwrap();
        let count = groups.len();
        let table = groups.table();
        // the shares rise with the probes, and every group finds all
        assert_eq!(table.last().unwrap(), &(count as u32, 1.0));
        assert_eq!(table[0].0, 1);
        assert!(
            table
                .windows(2)
                .all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1),
            "{table:?}"
        );
        assert!(table[0].1 > 0.5, "one probe finds {}", table[0].1);
        assert_eq!(
            groups.probes_for(1.0),
            table.iter().find(|e| e.1 >= 1.0).unwrap().0 as usize
        );
        assert_eq!(groups.probes_for(0.01), 1);

        let q: Vec<f32> = vectors[5]
            .iter()
            .map(|x| x + 0.01 * numbers.unit())
            .collect();
        let (exact, _) = run(&index, &q, 10, None, None);
        let (one, read) = run(&index, &q, 10, Some(1), None);
        // one group: its records alone were read, and what was found
        // of the exact result has the same scores
        let largest = (0..count).map(|g| groups.range(g).1).max().unwrap();
        assert!(read.passed <= largest);
        let exact_set: BTreeSet<_> = exact.iter().cloned().collect();
        assert!(one.iter().filter(|h| exact_set.contains(*h)).count() >= 5);
        // every group, or more than there are: the exact result
        for probes in [count, count + 100] {
            assert_eq!(run(&index, &q, 10, Some(probes), None).0, exact);
        }
        // the share 1 takes the probes of the table for it
        let (full, read) = run(&index, &q, 10, None, Some(1.0));
        assert_eq!(full, exact);
        assert!(read.passed <= COUNT as u64);
        let (half, fewer) = run(&index, &q, 10, None, Some(0.5));
        assert!(fewer.passed <= read.passed);
        assert_eq!(half.len(), 10);
    }
}

/// How many of `exact` are in `found`.
fn among(found: &[(String, u32)], exact: &[(String, u32)]) -> usize {
    let exact: BTreeSet<_> = exact.iter().collect();
    found.iter().filter(|h| exact.contains(h)).count()
}

#[test]
fn recall_reads_on_where_the_table_is_not_enough() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(24);
    let (text, vectors) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    for measure in [Measure::Cosine, Measure::L2, Measure::Dot] {
        let path = build(dir.path(), "g", &file, measure, &["-g", "40"]);
        let index = Index::open(&path).unwrap();
        let groups = index.groups(&index.segments()[0]).unwrap().unwrap();
        let probes = groups.probes_for(0.5);
        let (mut by_table, mut by_recall, mut read_more) = (0, 0, 0);
        for round in 0..20 {
            // a query that is like no record
            let q: Vec<f32> = (0..DIMENSION).map(|_| numbers.unit()).collect();
            let (exact, _) = run(&index, &q, 10, None, None);
            let (table, t) = run(&index, &q, 10, Some(probes), None);
            let (recall, r) = run(&index, &q, 10, None, Some(0.5));
            // the groups of the table and then others: no record that
            // the table gives is lost
            assert!(r.passed >= t.passed, "{}, {round}", measure.name());
            assert!(
                among(&recall, &exact) >= among(&table, &exact),
                "{}, {round}",
                measure.name()
            );
            by_table += among(&table, &exact);
            by_recall += among(&recall, &exact);
            read_more += usize::from(r.passed > t.passed);
            // and the threads change nothing of it
            let one = Query {
                vector: &q,
                limit: 10,
                filters: &[],
                integers: true,
                probes: None,
                recall: Some(0.5),
                threads: 1,
            };
            let (hits, counts) = search_counted(&index, &one).unwrap();
            assert_eq!(named(&index, &hits), recall);
            assert_eq!(counts.passed, r.passed);
        }
        assert!(read_more > 0, "{}", measure.name());
        assert!(
            by_recall > by_table,
            "{}: {by_recall} of 400 by recall, {by_table} by the table",
            measure.name()
        );
        println!(
            "{}: {by_recall} of 400 by recall, {by_table} by the probes of the table",
            measure.name()
        );
        // a query at a record still leaves most of the index unread
        if measure != Measure::Dot {
            let (_, r) = run(&index, &vectors[7], 10, None, Some(0.5));
            assert!(r.passed < COUNT as u64 / 4, "{}", measure.name());
        }
        // a number of probes is that number of groups and no other
        let (_, one) = run(&index, &vectors[7], 10, Some(1), None);
        let largest = (0..groups.len()).map(|g| groups.range(g).1).max().unwrap();
        assert!(one.passed <= largest);
    }
}

/// How far the vector `v` is from `q`: the less, the nearer.
fn far(measure: Measure, q: &[f32], v: &[u8]) -> f64 {
    f64::from(match measure {
        Measure::L2 => aildb::search::score::squared_distance(q, v),
        _ => -aildb::search::score::dot(q, v),
    })
}

/// How many records a search by `recall` for `q` is to read, as
/// `docs/format.md` says it, with the share times `width`; `fars` is how
/// far each record of each segment is. And the groups of each round.
fn read_by_the_rule(
    index: &Index,
    (q, fars): (&[f32], &[Vec<f64>]),
    limit: usize,
    recall: f32,
    (width, first_step, quiet): (f64, usize, usize),
) -> (u64, Rounds) {
    let measure = index.header().measure;
    let by_distance = measure == Measure::L2;
    let far = |v: &[u8]| far(measure, q, v);
    let length = q.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
    // each group with its place, how far its records are expected and
    // its scale: those of the table, and the others
    type Group = ((usize, usize), f64, f64, (u64, u64));
    let (mut now, mut others): (Vec<Group>, Vec<Group>) = Default::default();
    for (n, s) in index.segments().iter().enumerate() {
        let groups = index.groups(s).unwrap().unwrap();
        let table = groups.probes_for(recall).max(6.min(groups.len() / 8));
        let table = match measure {
            Measure::Dot if recall < 0.99 => table.min(64),
            _ => table,
        };
        let mut order: Vec<(f64, usize)> = (0..groups.len())
            .map(|g| (far(groups.mean(g)), g))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (place, (mean, g)) in order.into_iter().enumerate() {
            let spread = f64::from(groups.spread(g));
            let (expected, scale) = match by_distance {
                true => (
                    f64::from((mean + spread) as f32),
                    2.0 * (mean * spread).sqrt(),
                ),
                false if recall < 0.99 && measure == Measure::Dot => {
                    let radius = f64::from(groups.radius(g));
                    (mean, length * (radius * spread.sqrt()).sqrt())
                }
                false => (mean, length * f64::from(groups.radius(g))),
            };
            let group = ((n, g), expected, scale, groups.range(g));
            match place < table {
                true => now.push(group),
                false => others.push(group),
            }
        }
    }
    // while the first have fewer records than are asked for, the next in
    // the order of what is expected of them
    others.sort_by(|a, b| a.1.total_cmp(&b.1));
    while now.iter().map(|g| g.3.1).sum::<u64>() < limit as u64 {
        now.push(others.remove(0));
    }
    let records: u64 = index.segments().iter().map(|s| s.reference.records).sum();
    let least_share = ((records as f64).ln() / q.len() as f64).sqrt();
    let (mut found, mut read) = (Vec::new(), 0);
    let (mut step, mut same) = (first_step, 0);
    let mut last = None;
    let mut rounds: Rounds = Vec::new();
    while !now.is_empty() {
        rounds.push(now.iter().map(|g| g.0).collect());
        for ((n, _), expected, scale, (first, count)) in now {
            read += count;
            let own = &fars[n][first as usize..(first + count) as usize];
            for (far, i) in own.iter().zip(first..) {
                found.push((*far, (n, i), (expected - far) / scale));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        found.truncate(limit);
        let of: (usize, u64) = found[limit - 1].1;
        same = if last == Some(of) { same + 1 } else { 0 };
        if same == quiet {
            break;
        }
        last = Some(of);
        let share = found.iter().map(|f| f.2).fold(least_share, f64::max);
        let share = (share * width).min(1.0);
        let bound = found[limit - 1].0;
        let least = |g: &Group| g.1 - share * g.2;
        (now, others) = others.into_iter().partition(|g| least(g) <= bound);
        now.sort_by(|a, b| least(a).total_cmp(&least(b)).then(a.0.cmp(&b.0)));
        others.extend(now.split_off(step.min(now.len())));
        step = step.saturating_mul(2);
    }
    rounds[0].sort_unstable();
    (read, rounds)
}

#[test]
fn recall_reads_wider_and_in_steps() {
    wider_and_in_steps(Measure::Dot);
}

#[test]
fn recall_with_l2_reads_wider_and_in_steps() {
    wider_and_in_steps(Measure::L2);
}

/// That a search by `recall` with `measure` reads what
/// `read_by_the_rule` says.
fn wider_and_in_steps(measure: Measure) {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(26);
    // about no centre, so that a query has its nearest records in many
    // groups, and as many records as have groups for three steps
    const WIDE: usize = 16;
    const MANY: usize = 62_500;
    let mut bytes = Vec::new();
    for _ in 0..MANY * WIDE {
        bytes.extend(numbers.unit().to_le_bytes());
    }
    let rows = Rows::whole(WIDE * 4, &bytes);
    let arranged = arrange(&rows, WIDE, 250, measure, None).unwrap();
    let runs: Vec<&[u8]> = arranged
        .order
        .iter()
        .map(|i| rows.row(i as usize))
        .collect();
    let named = numbered(MANY);
    // one segment, and the same twice
    let of = |segments: usize| {
        let path = dir.path().join(segments.to_string());
        let header = Header::new(WIDE as u32, measure).unwrap();
        let mut writer = Writer::create(&path, header).unwrap();
        for _ in 0..segments {
            writer
                .add(&NewSegment {
                    vectors: &runs,
                    records: &named,
                    data: None,
                    integers: true,
                    groups: Some(&arranged.part),
                })
                .unwrap();
        }
        writer.publish().unwrap();
        drop(writer);
        Index::open(&path).unwrap()
    };
    let (one, two) = (of(1), of(2));
    // the first step of an index of as many groups as one segment of its
    // records has, and of one that has more
    let default = default_count(2 * MANY);
    assert_eq!(first_step(250, MANY as u64), 64);
    assert_eq!(first_step(10, MANY as u64), 64);
    assert_eq!(first_step(500, 2 * MANY as u64), 64 * 500 / default);
    assert_eq!(64 * 500 / default, 90);
    // the width that each share is given, and that queries are found
    // that read less for a narrower share, and that would read more if
    // the groups were read in one step, or more or less with another end
    // at the steps that change nothing
    const ALL: usize = usize::MAX;
    let nearly_all = if measure == Measure::L2 { 2 } else { ALL };
    assert_eq!(quiet_of(measure, 0.985), Some(1));
    assert_eq!(quiet_of(measure, 0.99).unwrap_or(ALL), nearly_all);
    // for how many queries below 0.99, and of the others, another end
    // would read more or less
    let (mut stepped, mut ended) = (0, [0, 0]);
    for (recall, width, end) in [
        (0.5, 1.0, 1),
        (0.95, 1.1, 1),
        (0.97, 1.175, 1),
        (0.985, 1.23125, 1),
        (0.99, 1.25, nearly_all),
        (1.0, 1.2875, nearly_all),
    ] {
        let width: f64 = match measure {
            Measure::Dot => f64::max(width, 1.25),
            _ => width,
        };
        let mut wider = 0;
        for round in 0..3 {
            let q: Vec<f32> = (0..WIDE).map(|_| numbers.unit()).collect();
            let vectors = one.vectors(&one.segments()[0]);
            let (rows, _) = vectors.as_chunks::<{ WIDE * 4 }>();
            let fars: Vec<f64> = rows.iter().map(|v| far(measure, &q, v)).collect();
            let fars = [fars.clone(), fars];
            for (index, limit, first) in
                [(&one, 50, 64), (&two, 50, 90), (&one, 1, 64), (&two, 1, 90)]
            {
                let rule = |of| read_by_the_rule(index, (&q, &fars), limit, recall, of);
                let query = Query {
                    vector: &q,
                    limit,
                    filters: &[],
                    integers: true,
                    threads: 0,
                    probes: None,
                    recall: Some(recall),
                };
                let (_, r, mut read) = search_traced(index, &query).unwrap();
                // the groups it begins with are read at once, and those
                // of each step in the order of what they promise
                read[0].sort_unstable();
                let (said, rounds) = rule((width, first, end));
                let segments = index.segments().len();
                assert_eq!(r.passed, said, "{segments} segments, {recall}, {round}");
                assert_eq!(read, rounds, "{segments} segments, {recall}, {round}");
                wider += usize::from(said > rule((1.0, first, end)).0);
                stepped += usize::from(said < rule((width, ALL, end)).0);
                let other = if recall < 0.99 { ALL } else { 1 };
                ended[usize::from(recall >= 0.99)] +=
                    usize::from(said != rule((width, first, other)).0);
            }
        }
        assert_eq!(
            wider > 0,
            width > 1.0,
            "{recall}: {wider} queries read more"
        );
    }
    assert!(
        stepped > 0 && ended[0] > 0 && ended[1] > 0,
        "{stepped} and {ended:?} queries"
    );
}

#[test]
fn recall_with_dot_where_the_lengths_differ() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(27);
    // about more centres than a query is near, each record from a
    // quarter to four times as long: the nearest of a record are the
    // long ones, of any centre, and the table of the segment says so
    const WIDE: usize = 64;
    const MANY: usize = 6000;
    let centres: Vec<Vec<f32>> = (0..1000)
        .map(|_| (0..WIDE).map(|_| numbers.unit()).collect())
        .collect();
    let mut bytes = Vec::new();
    for i in 0..MANY {
        let times = 4f32.powf(numbers.unit());
        for c in &centres[i % 1000] {
            bytes.extend(((c + 0.35 * numbers.unit()) * times).to_le_bytes());
        }
    }
    let rows = Rows::whole(WIDE * 4, &bytes);
    let arranged = arrange(&rows, WIDE, 316, Measure::Dot, None).unwrap();
    let runs: Vec<&[u8]> = arranged
        .order
        .iter()
        .map(|i| rows.row(i as usize))
        .collect();
    let named = numbered(MANY);
    let path = dir.path().join("dot");
    let mut writer =
        Writer::create(&path, Header::new(WIDE as u32, Measure::Dot).unwrap()).unwrap();
    writer
        .add(&NewSegment {
            vectors: &runs,
            records: &named,
            data: None,
            integers: true,
            groups: Some(&arranged.part),
        })
        .unwrap();
    writer.publish().unwrap();
    drop(writer);
    let index = Index::open(&path).unwrap();
    let groups = index.groups(&index.segments()[0]).unwrap().unwrap();
    let table = groups.probes_for(0.95);
    let (mut found, mut read) = (0, 0);
    for _ in 0..40 {
        let q: Vec<f32> = (0..WIDE).map(|_| numbers.unit()).collect();
        let (exact, _) = run(&index, &q, 10, None, None);
        let (recall, r) = run(&index, &q, 10, None, Some(0.95));
        found += among(&recall, &exact);
        read += r.passed;
    }
    println!(
        "{found} of 400, {read} of {} read, the table says {table} of 316",
        40 * MANY
    );
    assert!(table > 64, "the table says {table} groups");
    assert!(found >= 380, "{found} of 400");
    assert!(read < 40 * MANY as u64 / 2, "{read} records read");
}

#[test]
fn recall_of_queries_unlike_the_records_and_between_centres() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(28);
    // more centres than groups, so that some groups are of several
    const WIDE: usize = 256;
    const MANY: usize = 20_000;
    let centres: Vec<Vec<f32>> = (0..200)
        .map(|_| (0..WIDE).map(|_| numbers.unit()).collect())
        .collect();
    let mut bytes = Vec::new();
    for i in 0..MANY {
        let near = |c: &f32| c + 0.35 * numbers.unit();
        let mut v: Vec<f32> = centres[i % 200].iter().map(near).collect();
        normalize(&mut v).unwrap();
        bytes.extend(v.iter().flat_map(|x| x.to_le_bytes()));
    }
    let rows = Rows::whole(WIDE * 4, &bytes);
    let arranged = arrange(&rows, WIDE, 141, Measure::Cosine, None).unwrap();
    let runs: Vec<&[u8]> = arranged
        .order
        .iter()
        .map(|i| rows.row(i as usize))
        .collect();
    let named = numbered(MANY);
    let path = dir.path().join("between");
    let header = Header::new(WIDE as u32, Measure::Cosine).unwrap();
    let mut writer = Writer::create(&path, header).unwrap();
    writer
        .add(&NewSegment {
            vectors: &runs,
            records: &named,
            data: None,
            integers: true,
            groups: Some(&arranged.part),
        })
        .unwrap();
    writer.publish().unwrap();
    drop(writer);
    let index = Index::open(&path).unwrap();
    index.verify().unwrap();
    let share = least_share(MANY as u64, WIDE);
    assert!((share - 0.196_688).abs() < 1e-5, "{share}");
    assert_eq!(least_share(0, WIDE), 0.0);
    assert_eq!(least_share(MANY as u64, 2), 1.0);
    // of no centre, and the middle of two and of three
    for of in [0, 2, 3] {
        let (mut found, mut read) = (0, 0);
        for round in 0..40 {
            let mut q: Vec<f32> = (0..WIDE).map(|_| numbers.unit()).collect();
            if of > 0 {
                for (i, x) in q.iter_mut().enumerate() {
                    let sum: f32 = (0..of).map(|c| centres[round * 5 + c][i]).sum();
                    *x = sum / of as f32 + 0.35 * *x;
                }
            }
            let (exact, _) = run(&index, &q, 10, None, None);
            let (recall, r) = run(&index, &q, 10, None, Some(0.95));
            found += among(&recall, &exact);
            read += r.passed;
        }
        println!("{of} centres: {found} of 400, {read} of {} read", 40 * MANY);
        assert!(found >= 380, "{of} centres: {found} of 400");
        assert!(read < 40 * MANY as u64 / 2, "{of} centres: {read} read");
    }
}

#[test]
fn recall_with_l2_where_a_group_is_spread_wide() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(25);
    // of many dimensions, where a vector is about as far from every
    // centre, and about fewer centres than the index has groups for:
    // a group has the records of several, its mean lies between them
    // and is nearer to a query than any of its records
    const WIDE: usize = 64;
    let centres: Vec<Vec<f32>> = (0..40)
        .map(|_| (0..WIDE).map(|_| numbers.unit()).collect())
        .collect();
    let mut text = String::new();
    let mut vectors = Vec::new();
    for i in 0..COUNT {
        let v: Vec<f32> = centres[i % 40]
            .iter()
            .map(|c| c + 0.3 * numbers.unit())
            .collect();
        let list: Vec<String> = v.iter().map(|x| x.to_string()).collect();
        text.push_str(&format!(
            "{{\"name\":\"{i}\",\"vector\":[{}]}}\n",
            list.join(",")
        ));
        vectors.push(v);
    }
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    let path = build(dir.path(), "g", &file, Measure::L2, &["-g", "25"]);
    let index = Index::open(&path).unwrap();
    let groups = index.groups(&index.segments()[0]).unwrap().unwrap();
    let probes = groups.probes_for(0.9);
    let (mut by_table, mut by_recall, mut read) = (0, 0, 0);
    for _ in 0..40 {
        let q: Vec<f32> = (0..WIDE).map(|_| numbers.unit()).collect();
        let (exact, _) = run(&index, &q, 10, None, None);
        let (table, _) = run(&index, &q, 10, Some(probes), None);
        let (recall, r) = run(&index, &q, 10, None, Some(0.9));
        by_table += among(&table, &exact);
        by_recall += among(&recall, &exact);
        read += r.passed;
    }
    println!(
        "{by_recall} of 400 by recall, {by_table} by the {probes} probes of the table, {read} of {} records read",
        40 * COUNT
    );
    // by the distances of the means alone it found 260 of the 400
    assert!(by_recall >= 320, "{by_recall} of 400 by recall");
    assert!(by_recall > by_table);
    assert!(read < 40 * COUNT as u64 / 2, "{read} records read");
    // a query at a record still leaves most of the index unread
    let (found, r) = run(&index, &vectors[7], 10, None, Some(0.9));
    let (exact, _) = run(&index, &vectors[7], 10, None, None);
    assert_eq!(found, exact);
    assert!(r.passed < COUNT as u64 / 4);
}

#[test]
fn the_groups_of_a_segment_that_joins_an_index() {
    // alone, the square root of its records
    assert_eq!(count_within(6250, 6250), default_count(6250));
    assert_eq!(count_within(6250, 0), 79);
    // in an index, the square root of the records of the index
    assert_eq!(count_within(6250, 100_000), 316);
    assert_eq!(count_within(6250, 25_000), 158);
    // but groups of 16 records at the least
    assert_eq!(count_within(2048, 1_000_000), 128);
    // and never fewer than alone
    assert_eq!(count_within(100, 1_000_000), 10);
    assert_eq!(count_within(1, 1), 1);
}

#[test]
fn the_same_input_gives_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(23);
    let (text, _) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    let a = build(dir.path(), "a", &file, Measure::L2, &["-g", "--int8"]);
    let b = build(dir.path(), "b", &file, Measure::L2, &["-g", "--int8"]);
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
    let r = on("check", &a);
    assert!(r.out.contains("\"int8\":1,"), "{}", r.out);
    assert!(!r.out.contains("\"groups\":0,"), "{}", r.out);
    // each record kept its data through the new order
    let index = Index::open(&a).unwrap();
    let s = &index.segments()[0];
    let (recs, data) = (index.records(s).unwrap(), index.data(s).unwrap().unwrap());
    let mut seen = BTreeSet::new();
    for i in 0..COUNT {
        let name = recs.get(i).unwrap().name;
        assert_eq!(data.get(i).unwrap(), format!("d{name}").as_bytes());
        seen.insert(name.to_string());
    }
    assert_eq!(seen.len(), COUNT);
}

#[test]
fn a_compaction_makes_the_groups_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(24);
    let (text, vectors) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    let plain = Index::open(&build(dir.path(), "plain", &file, Measure::L2, &[])).unwrap();
    let path = build(dir.path(), "g", &file, Measure::L2, &["-g", "9"]);
    assert!(on("check", &path).out.contains("\"groups\":9,"));
    compact(&path).unwrap();
    let r = on("check", &path);
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert!(
        !r.out.contains("\"groups\":0,") && !r.out.contains("\"groups\":9,"),
        "{}",
        r.out
    );
    let index = Index::open(&path).unwrap();
    let q = &vectors[11];
    assert_eq!(
        run(&index, q, 20, None, None).0,
        run(&plain, q, 20, None, None).0
    );
}

#[test]
fn the_spread_of_a_group_is_that_of_its_records() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(26);
    let (text, _) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    for measure in [Measure::L2, Measure::Cosine] {
        let path = build(dir.path(), "g", &file, measure, &["-g", "7"]);
        let index = Index::open(&path).unwrap();
        let s = &index.segments()[0];
        let groups = index.groups(s).unwrap().unwrap();
        let floats = |bytes: &[u8]| -> Vec<f64> {
            let (elements, _) = bytes.as_chunks::<4>();
            elements
                .iter()
                .map(|e| f64::from(f32::from_le_bytes(*e)))
                .collect()
        };
        let vectors = index.vectors(s);
        for g in 0..groups.len() {
            let mean = floats(groups.mean(g));
            let (first, count) = groups.range(g);
            // the mean of the squared distances, and the greatest
            let (mut sum, mut far) = (0.0, 0f64);
            for r in first..first + count {
                let at = r as usize * DIMENSION * 4;
                let v = floats(&vectors[at..at + DIMENSION * 4]);
                let d: f64 = mean.iter().zip(&v).map(|(m, x)| (m - x) * (m - x)).sum();
                sum += d;
                far = far.max(d);
            }
            let spread = f64::from(groups.spread(g));
            let want = sum / count as f64;
            assert!((spread - want).abs() <= 1e-6 * want, "{spread} and {want}");
            assert!(spread > 0.0 && spread <= far);
            assert!(far.sqrt() <= f64::from(groups.radius(g)));
        }
    }
}

#[test]
fn check_holds_the_groups_to_their_radius_and_spread() {
    let dir = tempfile::tempdir().unwrap();
    let mut numbers = Numbers(25);
    let (text, _) = records(&mut numbers);
    let file = write(dir.path(), "r.jsonl", text.as_bytes());
    let path = build(dir.path(), "g", &file, Measure::L2, &["-g", "5"]);
    let good = std::fs::read(&path).unwrap();
    // the body of the segment starts at 64; its head is 16 and 24 for
    // each of its four parts, the groups the last of them
    let u64_at =
        |b: &[u8], at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize;
    let entry = 64 + 16 + 3 * 24;
    let (at, len) = (64 + u64_at(&good, entry + 8), u64_at(&good, entry + 16));
    let crc = aildb::format::bytes::crc;
    let resum = |b: &mut Vec<u8>| {
        let sum = crc(&b[at..at + len]);
        b[entry + 4..entry + 8].copy_from_slice(&sum.to_le_bytes());
        let head = crc(&b[64..64 + 16 + 4 * 24]);
        b[32 + 24..32 + 28].copy_from_slice(&head.to_le_bytes());
        let block = crc(&b[32..32 + 28]);
        b[32 + 28..64].copy_from_slice(&block.to_le_bytes());
    };
    // the radii follow two counts of 4 bytes and six firsts of 8, and
    // the spreads the five radii
    let radius = at + 8 + 6 * 8;
    let spread = radius + 5 * 4;
    let twice = 2.0 * f32::from_le_bytes(good[spread..spread + 4].try_into().unwrap());
    let cases: [(usize, &[u8], &str); 6] = [
        (
            spread,
            &twice.to_le_bytes(),
            "the spread of the group 0 is not that of its records",
        ),
        (
            spread,
            &(-1f32).to_le_bytes(),
            "a group has a spread that is not a number of 0 or more",
        ),
        (
            radius,
            &0.001f32.to_le_bytes(),
            "a record of the group 0 is farther from its mean than the radius",
        ),
        (
            radius,
            &f32::NAN.to_le_bytes(),
            "a group has a radius that is not a number of 0 or more",
        ),
        (
            at + 8 + 8,
            &0u64.to_le_bytes(),
            "a group of a segment has no record",
        ),
        (
            at,
            &0u32.to_le_bytes(),
            "a segment has a number of groups that is not 1 to its records",
        ),
    ];
    for (place, bytes, want) in cases {
        let mut b = good.clone();
        b[place..place + bytes.len()].copy_from_slice(bytes);
        resum(&mut b);
        let r = on("check", &write(dir.path(), "bad", &b));
        assert_eq!(r.err, format!("aildb: {want}\n"));
        assert_eq!(r.code, Some(3));
    }
}

#[test]
fn rows_put_in_another_order() {
    let mut rows: Vec<u8> = (0..7u8).flat_map(|i| [i, i + 100]).collect();
    let order = [3u32, 0, 1, 2, 4, 6, 5];
    permute(&mut rows, 2, &order);
    let want: Vec<u8> = order
        .iter()
        .flat_map(|&i| [i as u8, i as u8 + 100])
        .collect();
    assert_eq!(rows, want);
    assert_eq!(
        reorder(vec!['a', 'b', 'c', 'd', 'e', 'f', 'g'], &order),
        ['d', 'a', 'b', 'c', 'e', 'g', 'f']
    );
    // one group for everything: the order stays, the table is one probe
    let mut bytes = Vec::new();
    aildb::format::bytes::put_f32s(&mut bytes, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let arranged = arrange(
        &aildb::format::rows::Rows::whole(8, &bytes),
        2,
        1,
        Measure::L2,
        None,
    )
    .unwrap();
    assert_eq!(arranged.order.to_vec(), [0, 1, 2]);
}

/// The `limit` nearest of `all`, each its place and its vector, by the
/// definition: every one is scored and none is left out by a bound.
fn by_hand(
    measure: Measure,
    q: &[f32],
    all: &[((usize, u64), &[u8])],
    limit: usize,
) -> Vec<(usize, u64, u32)> {
    let mut far: Vec<(f32, (usize, u64))> = all
        .iter()
        .map(|(place, v)| match measure {
            Measure::L2 => (squared_distance(q, v), *place),
            Measure::Cosine | Measure::Dot => (-dot(q, v), *place),
        })
        .collect();
    far.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    far.truncate(limit);
    let score = |far: f32| match measure {
        Measure::L2 => far.sqrt(),
        Measure::Cosine | Measure::Dot => -far + 0.0,
    };
    far.iter()
        .map(|(f, (segment, record))| (*segment, *record, score(*f).to_bits()))
        .collect()
}

/// What a first pass found bounds the second. With `l2` the one is the
/// square of a distance and the integers bound the distance: below 1
/// the square is the lesser, and the nearest record was left out.
#[test]
fn groups_with_integers_find_the_nearest_at_every_distance() {
    let dir = tempfile::tempdir().unwrap();
    const WIDE: usize = 4;
    const EACH: usize = 300;
    let filters = [Filter::parse("n>1").unwrap()];
    // the distances are less than 1, about 1 and more
    for (scale, measure) in [0.05f32, 0.25, 1.0, 4.0, 30.0]
        .into_iter()
        .flat_map(|s| [Measure::L2, Measure::Dot, Measure::Cosine].map(|m| (s, m)))
    {
        let mut numbers = Numbers(76);
        let path = dir.path().join(format!("{scale}-{}", measure.name()));
        let header = Header::new(WIDE as u32, measure).unwrap();
        let mut writer = Writer::create(&path, header).unwrap();
        for segment in 0..3 {
            let mut bytes = Vec::new();
            for i in 0..EACH {
                let mut v: Vec<f32> = (0..WIDE).map(|_| scale * numbers.unit()).collect();
                if measure == Measure::Cosine {
                    normalize(&mut v).unwrap();
                }
                // each fifth vector is there twice: records equally far
                for _ in 0..1 + usize::from(i % 5 == 0) {
                    bytes.extend(v.iter().flat_map(|x| x.to_le_bytes()));
                }
            }
            let rows = Rows::whole(WIDE * 4, &bytes);
            let arranged = arrange(&rows, WIDE, 12, measure, None).unwrap();
            let order: Vec<usize> = arranged.order.iter().map(|i| i as usize).collect();
            let runs: Vec<&[u8]> = order.iter().map(|i| rows.row(*i)).collect();
            let of = |i: &usize| {
                Record::new(format!("{segment}-{i}")).with("n", Value::Integer(*i as i64 % 4))
            };
            let records: Vec<Record> = order.iter().map(of).collect();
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
        writer.remove(1, 40, 50).unwrap();
        writer.publish().unwrap();
        drop(writer);
        let index = Index::open(&path).unwrap();
        index.verify().unwrap();
        for round in 0..24 {
            let mut q: Vec<f32> = (0..WIDE).map(|_| scale * numbers.unit()).collect();
            let filters: &[Filter] = if round % 2 == 0 { &[] } else { &filters };
            let limit = [1, 5, 40][round % 3];
            let asked = q.clone();
            if measure == Measure::Cosine {
                normalize(&mut q).unwrap();
            }
            let mut all = Vec::new();
            for (n, s) in index.segments().iter().enumerate() {
                let records = index.records(s).unwrap();
                let (rows, _) = index.vectors(s).as_chunks::<{ WIDE * 4 }>();
                for (r, v) in rows.iter().enumerate() {
                    let removed = n == 1 && (40..90).contains(&r);
                    let passes = filters.iter().all(|f| f.matches(&records.get(r).unwrap()));
                    if !removed && passes {
                        all.push(((n, r as u64), &v[..]));
                    }
                }
            }
            let nearest = by_hand(measure, &q, &all, limit);
            for (integers, threads) in [(false, 0), (true, 0), (true, 1)] {
                let query = Query {
                    vector: &asked,
                    limit,
                    filters,
                    integers,
                    threads,
                    probes: None,
                    recall: None,
                };
                let (hits, _) = search_counted(&index, &query).unwrap();
                let found: Vec<_> = hits
                    .iter()
                    .map(|h| (h.segment, h.record, h.score.to_bits()))
                    .collect();
                assert_eq!(
                    found,
                    nearest,
                    "{}, scale {scale}, query {round}, {limit}, integers {integers}",
                    measure.name()
                );
            }
        }
    }
}
