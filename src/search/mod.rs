//! A search of an open index: every record that is in it scored for a
//! query and the nearest given back (`docs/format.md`, "Scores").

pub mod filter;
pub mod groups;
pub mod int8;
pub mod score;
pub mod topk;

use crate::error::{Error, Result};
use crate::format::Measure;
use crate::store::{Index, Segment};
use filter::Filter;
use rayon::prelude::*;
use topk::{Scored, TopK};

/// The most records a search gives back.
pub const MAX_LIMIT: usize = 65536;

pub struct Query<'a> {
    /// As many elements as the index has dimensions.
    pub vector: &'a [f32],
    /// How many records are wanted, 1 to `MAX_LIMIT`.
    pub limit: usize,
    /// A record is scored only if it passes every one of them.
    pub filters: &'a [Filter],
    /// Whether a segment that has integers of 8 bits is scored from
    /// them first. The result does not depend on it.
    pub integers: bool,
    /// In a segment that has groups, score only this many of them, the
    /// nearest. The result may then miss records.
    pub probes: Option<usize>,
    /// The share of the nearest records that is asked for, above 0 and
    /// at most 1. In a segment that has groups, as many are scored
    /// first as its table has for this share, and then those that may
    /// still hold one of the nearest by what was found
    /// (`docs/format.md`, "What a search may leave out"). The result may
    /// miss records, also with 1. With neither this nor `probes` the
    /// search is exact.
    pub recall: Option<f32>,
    /// On how many threads the records are scored; 0 is as many as
    /// the machine has processors. The result does not depend on it.
    pub threads: usize,
}

/// A record of a result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The segment of the root, from 0, and the record in it.
    pub segment: usize,
    pub record: u64,
    pub score: f32,
}

/// The query as the scores are computed from it: checked, and for the
/// cosine normalized.
fn prepare(index: &Index, query: &Query) -> Result<Vec<f32>> {
    let header = index.header();
    if query.limit == 0 || query.limit > MAX_LIMIT {
        return Err(Error::Usage(format!(
            "the number of results {} is not 1 to {MAX_LIMIT}",
            query.limit
        )));
    }
    if query.probes == Some(0) {
        return Err(Error::Usage("a search of 0 groups finds nothing".into()));
    }
    if query.recall.is_some_and(|r| !(r > 0.0 && r <= 1.0)) {
        return Err(Error::Usage(
            "the share of the nearest records is above 0 and at most 1".into(),
        ));
    }
    if query.vector.len() != header.dimension as usize {
        return Err(Error::invalid(format!(
            "the query has {} elements and the index the dimension {}",
            query.vector.len(),
            header.dimension
        )));
    }
    let mut q = query.vector.to_vec();
    if header.measure == Measure::Cosine {
        score::normalize(&mut q).map_err(|e| Error::invalid(format!("the query: {e}")))?;
    } else if q.iter().any(|x| !x.is_finite()) {
        return Err(Error::invalid(
            "the query: a vector has an element that is not finite",
        ));
    }
    Ok(q)
}

/// How far a record with the raw score `raw` is, less being nearer.
/// Adding +0 makes a zero of either sign the same zero, so that two
/// equal scores are told apart by the places of their records alone.
fn far(measure: Measure, raw: f32) -> f32 {
    match measure {
        Measure::L2 => raw + 0.0,
        Measure::Cosine | Measure::Dot => -raw + 0.0,
    }
}

/// The records `first` to `first + count - 1` of the segment `n`
/// scored into `top`.
fn scan(
    index: &Index,
    n: usize,
    s: &Segment,
    (first, count): (u64, u64),
    q: &[f32],
    filters: &[Filter],
    top: &mut TopK,
) -> Result<()> {
    let measure = index.header().measure;
    let records = match filters.is_empty() {
        true => None,
        false => Some(index.records(s)?),
    };
    let width = q.len() * 4;
    let vectors = index.vectors(s);
    // the head of the segment was checked: its vectors are as many as
    // its records, and a range of them is within the part
    let run = &vectors[first as usize * width..(first + count) as usize * width];
    for (i, v) in run.chunks_exact(width).enumerate() {
        if let Some(records) = &records {
            let record = records.get(first as usize + i)?;
            if !filters.iter().all(|f| f.matches(&record)) {
                continue;
            }
        }
        let raw = score::raw(measure, q, v);
        if !raw.is_finite() {
            return Err(Error::invalid(
                "a score is not finite: the query or a vector is too large",
            ));
        }
        top.push(Scored {
            far: far(measure, raw),
            segment: n as u32,
            record: first + i as u64,
        });
    }
    Ok(())
}

/// How many records one task of a scan scores.
const TASK: u64 = 4096;

/// How much of the index a search read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The records that passed the filters.
    pub passed: u64,
    /// Those of them that were scored from their vectors of binary32.
    pub scored: u64,
}

/// The groups that a search read, each its segment and its place in the
/// groups of that segment: those it began with, and then those of each
/// round, in the order it chose them. A segment without groups is its
/// group 0.
pub type Rounds = Vec<Vec<(usize, usize)>>;

type Task<'a> = (usize, &'a Segment, (u64, u64));

/// Records that are scored or left out together.
#[derive(Clone)]
struct Unit<'a> {
    n: usize,
    s: &'a Segment,
    /// The number of the group, 0 for a segment without groups.
    number: usize,
    ranges: Vec<(u64, u64)>,
    /// The least that a record of it can be far; no bound is the
    /// negative infinity.
    least: f32,
    /// For a group of a search by `recall`: how far a record of it is
    /// expected, as `TopK` orders records, and by how much its records
    /// differ in that (`place_of`).
    group: Option<(f32, f64)>,
}

/// The most groups of a segment that a search by `recall` with `dot`
/// reads by the table, below 0.99.
const FIRST_OF_DOT: usize = 64;

/// The fewest groups of a segment that a search by `recall` reads before
/// it measures. The records nearest to a query that lies between a few
/// centres are in the groups of them all, and a wide group read alone
/// says too small a share for the others. Of a segment of few groups it
/// is an eighth of them, so that little of it is read.
const FIRST_LEAST: usize = 6;

/// How many groups of a segment a search by `recall` reads before it
/// measures: those of the table, and `FIRST_LEAST` at the least. With `dot` the table is measured with
/// queries whose nearest are the longest records, which lie in every
/// group where the lengths differ, and it may say most of the groups;
/// below 0.99 they are `FIRST_OF_DOT` at most, and what is measured in
/// them says the others.
pub fn first_groups(measure: Measure, recall: f32, groups: &groups::Groups) -> usize {
    let least = FIRST_LEAST.min(groups.len() / 8);
    let table = groups.probes_for(recall).max(least);
    match measure {
        Measure::Dot if recall < 0.99 => table.min(FIRST_OF_DOT),
        _ => table,
    }
}

/// Where a search by `recall` expects the records of a group, as
/// `TopK` orders records, and the scale by which they differ in it.
///
/// For `cosine` and `dot` a record has the product of the query and
/// the mean but for what it is away from the mean, which is at most
/// the length of the query times the radius. With `dot` the radius of a
/// group is of its longest record and says little of the others where
/// the lengths differ: below 0.99 the scale has in its place the
/// geometric mean of the radius and the root of the spread. For `l2`
/// the squared distance of a record is that of the mean, and the
/// squared distance of the record and the mean, less twice the product
/// of what the query and the record are away from the mean: the second
/// is added, as `spread` of the group, without which a group whose
/// records lie far apart would seem as near as its mean, and the scale
/// is twice the distance of the mean times the root of the spread.
pub fn place_of(
    (measure, recall): (Measure, f32),
    length: f64,
    mean: f32,
    (radius, spread): (f32, f32),
) -> (f32, f64) {
    let (radius, spread) = (f64::from(radius), f64::from(spread));
    match measure {
        Measure::L2 => {
            let mean = f64::from(mean.max(0.0));
            ((mean + spread) as f32, 2.0 * (mean * spread).sqrt())
        }
        Measure::Dot if recall < 0.99 => (mean, length * (radius * spread.sqrt()).sqrt()),
        Measure::Cosine | Measure::Dot => (mean, length * radius),
    }
}

/// For a search by `recall`, which of the groups that the table did not
/// take are read too (`docs/format.md`, "A search by the groups").
///
/// Each of the nearest records that the groups of the table gave is
/// nearer to the query than the records of its own group are expected,
/// by a share of the scale of that group (`place_of`); `share` is the
/// greatest of those shares. A group is read if a record that is
/// nearer than expected by that share of its scale would be among the
/// nearest. The share is of this query: one that is like the records
/// of a group finds them no nearer than expected, and reads few other
/// groups, and one that is unlike every record reads many. It is at
/// most 1, and never less than `least_share`, since a few records may
/// say nearly nothing. It is taken greater, the more the more is asked for
/// (`width_of`), since the records that are found first say too little
/// of how near one of another group can be, and it is taken again from
/// all that was read before each step of groups.
/// The groups of the table, and those of a step, are read whole before
/// the next are chosen, so which thread scored what changes nothing of
/// the choice.
struct Reach {
    share: f64,
}

/// What the share of `Reach` is multiplied by in a search by `recall`:
/// 1.1 for 0.95, 1.25 for 0.99, on the line through the two, and never
/// less than 1; with `dot` never less than 1.25, since below 0.99 its
/// scale is less than the radius (`place_of`).
pub fn width_of(measure: Measure, recall: f32) -> f64 {
    let least = match measure {
        Measure::Dot => 1.25,
        Measure::Cosine | Measure::L2 => 1.0,
    };
    (1.1 + 3.75 * (f64::from(recall) - 0.95)).max(least)
}

/// The least that the share of `Reach` is taken to be, in an index of
/// `records` records of `dimension` elements.
///
/// A query that is unlike every record has its first groups as if at
/// random, and the few records found in them may be hardly nearer than
/// expected: the search then ended after a handful of groups. In a
/// group whose records lie about their mean in every direction alike,
/// the product of a record and a direction has the deviation of
/// 1 / sqrt(dimension) of the scale, and the greatest of `n` of them is
/// about sqrt(2 ln(n)) times that. With the square root of the records
/// as `n`, what a group of one segment of them has, that is
/// sqrt(ln(records) / dimension). A query that is like some records
/// measures more and is not changed by it.
pub fn least_share(records: u64, dimension: usize) -> f64 {
    ((records.max(1) as f64).ln() / dimension as f64)
        .sqrt()
        .min(1.0)
}

/// How many groups a search by `recall` reads on in its first step
/// where a segment has as many as `groups::default_count` gives; each
/// step after it has twice as many.
const FIRST_STEP: usize = 64;

/// How many groups the first step has in an index of `groups` groups
/// and `records` records: more, the more groups there are than one
/// segment of all the records would have. The groups of an index of
/// many segments have fewer records each, and a step of as many of them
/// would say less of what is left.
pub fn first_step(groups: usize, records: u64) -> usize {
    let one = groups::default_count(usize::try_from(records).unwrap_or(usize::MAX));
    FIRST_STEP * groups.max(one) / one
}

/// After how many steps in a row that changed nothing of the nearest
/// records a search by `recall` ends: one below 0.99. For 0.99 or more
/// it is two with `l2`, and with `cosine` and `dot` none, since what is
/// read last is then what the share asked for lacks: that search ends
/// when no group may hold one of them.
pub fn quiet_of(measure: Measure, recall: f32) -> Option<usize> {
    match measure {
        _ if recall < 0.99 => Some(1),
        Measure::L2 => Some(2),
        Measure::Cosine | Measure::Dot => None,
    }
}

impl Reach {
    fn new(taken: &[Unit], top: &TopK, (least, width): (f64, f64)) -> Reach {
        let mut most: Option<f64> = None;
        for found in top.kept() {
            let of = taken.iter().find(|u| {
                u.n == found.segment as usize
                    && u.ranges
                        .iter()
                        .any(|(first, count)| (*first..first + count).contains(&found.record))
            });
            if let Some((expected, scale)) = of.and_then(|u| u.group)
                && scale > 0.0
            {
                let share = (f64::from(expected) - f64::from(found.far)) / scale;
                most = Some(most.map_or(share, |m| m.max(share)));
            }
        }
        let share = most.unwrap_or(0.0).max(least);
        Reach {
            share: (share * width).min(1.0),
        }
    }

    /// How far the nearest record of a group is taken to be.
    fn least(&self, (expected, scale): (f32, f64)) -> f64 {
        f64::from(expected) - self.share * scale
    }

    /// Whether a group may hold a record that is not farther than
    /// `bound`.
    fn can(&self, group: (f32, f64), bound: f32) -> bool {
        self.least(group) <= f64::from(bound)
    }
}

/// The records of the units cut into tasks.
fn tasks_of<'a>(units: &[Unit<'a>]) -> Vec<Task<'a>> {
    let mut tasks = Vec::new();
    for u in units {
        for &(first, count) in &u.ranges {
            let mut at = first;
            while at < first + count {
                let len = TASK.min(first + count - at);
                tasks.push((u.n, u.s, (at, len)));
                at += len;
            }
        }
    }
    tasks
}

/// What one thread found in the first pass.
struct First {
    /// The nearest of the records that were scored from their vectors.
    exact: TopK,
    /// For every record, the most that it can be far: the nearest of
    /// those.
    most: TopK,
    /// For each task of a segment with integers, the least that each of
    /// its records can be far; a record that did not pass the filters
    /// is not a number.
    least: Vec<(usize, Vec<f32>)>,
    counts: Counts,
}

/// One task of the first pass: its records scored from their vectors,
/// or bounded from their integers if the segment has them.
fn first(
    index: &Index,
    t: usize,
    &(n, s, (first, count)): &Task,
    q: &[f32],
    query: &Query,
    mut found: First,
) -> Result<First> {
    let measure = index.header().measure;
    let integers = match query.integers {
        true => index.integers(s)?,
        false => None,
    };
    let Some((scale, steps)) = integers else {
        let mut local = TopK::new(query.limit);
        scan(index, n, s, (first, count), q, query.filters, &mut local)?;
        found.counts.passed += local.pushed();
        found.counts.scored += local.pushed();
        // what was scored is as far as its score says, and no farther.
        // Each record is counted once: those of this task alone.
        found.most.absorb(&local, |far| {
            (int8::measured(measure, far) as f32).next_up()
        });
        found.exact.merge(local);
        return Ok(found);
    };
    let bounds = int8::Bounds::new(measure, q, scale);
    let records = match query.filters.is_empty() {
        true => None,
        false => Some(index.records(s)?),
    };
    let width = q.len();
    let run = &steps[first as usize * width..(first + count) as usize * width];
    let mut least = Vec::with_capacity(count as usize);
    for (i, v) in run.chunks_exact(width).enumerate() {
        if let Some(records) = &records {
            let record = records.get(first as usize + i)?;
            if !query.filters.iter().all(|f| f.matches(&record)) {
                least.push(f32::NAN);
                continue;
            }
        }
        let (lo, hi) = bounds.of(q, v);
        // rounded away from each other, so that binary32 keeps them
        // bounds
        least.push((lo as f32).next_down());
        found.most.push(Scored {
            far: (hi as f32).next_up(),
            segment: n as u32,
            record: first + i as u64,
        });
        found.counts.passed += 1;
    }
    found.least.push((t, least));
    Ok(found)
}

/// The records of the segment `n` that are to be scored, in units: a
/// segment without groups is one, and a group is one, with the least
/// that a record of it can be far.
fn units_of<'a>(
    index: &'a Index,
    (n, s): (usize, &'a Segment),
    q: &[f32],
    query: &Query,
) -> Result<Vec<Unit<'a>>> {
    let measure = index.header().measure;
    let approximate = query.probes.is_some() || query.recall.is_some();
    let by_share = approximate && query.probes.is_none();
    let length = q
        .iter()
        .map(|x| f64::from(*x) * f64::from(*x))
        .sum::<f64>()
        .sqrt();
    let Some(groups) = index.groups(s)? else {
        return Ok(vec![Unit {
            n,
            s,
            number: 0,
            ranges: s.live_ranges(),
            least: f32::NEG_INFINITY,
            group: None,
        }]);
    };
    let ranked = groups.ranked(measure, q);
    let take = match (query.probes, query.recall) {
        (Some(p), _) => p,
        (None, Some(r)) => first_groups(measure, r, &groups),
        (None, None) => ranked.len(),
    };
    // with `recall`, the groups are taken in the order of where
    // their records are expected, and a group after those of the
    // table is read too if `Reach` says so of it, once those of
    // the table are read
    let ranked: Vec<(groups::Ranked, Option<(f32, f64)>)> = ranked
        .into_iter()
        .map(|r| {
            let recall = query.recall.filter(|_| by_share);
            let place = recall.map(|recall| {
                let wide = (groups.radius(r.group), groups.spread(r.group));
                place_of((measure, recall), length, r.mean, wide)
            });
            (r, place)
        })
        .collect();
    let all = match query.probes {
        Some(_) => take,
        None => ranked.len(),
    };
    Ok(ranked
        .iter()
        .take(all)
        .enumerate()
        .map(|(place, (r, expected))| {
            let (first, count) = groups.range(r.group);
            Unit {
                n,
                s,
                number: r.group,
                ranges: s.live_within(first, count),
                least: match (approximate, place < take) {
                    (true, true) => f32::NEG_INFINITY,
                    (true, false) => expected.map_or(r.mean, |e| e.0),
                    (false, _) => r.least,
                },
                group: *expected,
            }
        })
        .collect())
}

/// The `limit` nearest records of the index for the query, nearest
/// first.
pub fn search(index: &Index, query: &Query) -> Result<Vec<Hit>> {
    search_counted(index, query).map(|(hits, _)| hits)
}

/// Of the records a search found, those of a score of at least
/// `least`: a result may then have fewer records than were asked
/// for, or none, where the nearest records are not near. It is of
/// the measures whose higher score is nearer, the cosine and the
/// product; the scores of an index of the distance are distances,
/// which have no least. What a score of a model means is not the same
/// for every model and every collection (`docs/usage.md`).
pub fn at_least(index: &Index, mut hits: Vec<Hit>, least: f32) -> Result<Vec<Hit>> {
    if !least.is_finite() {
        return Err(Error::Usage("the least score is a finite number".into()));
    }
    if index.header().measure == Measure::L2 {
        return Err(Error::Usage(
            "the scores of this index are distances, where lower is nearer: it has no least score"
                .into(),
        ));
    }
    hits.retain(|h| h.score >= least);
    Ok(hits)
}

/// `search`, and how much of the index it read.
pub fn search_counted(index: &Index, query: &Query) -> Result<(Vec<Hit>, Counts)> {
    searched(index, query, None)
}

/// `search_counted`, and the groups it read in each round, for a
/// measurement of the choice.
pub fn search_traced(index: &Index, query: &Query) -> Result<(Vec<Hit>, Counts, Rounds)> {
    let mut rounds = Vec::new();
    let (hits, counts) = searched(index, query, Some(&mut rounds))?;
    Ok((hits, counts, rounds))
}

fn searched(
    index: &Index,
    query: &Query,
    mut rounds: Option<&mut Rounds>,
) -> Result<(Vec<Hit>, Counts)> {
    let q = prepare(index, query)?;
    let measure = index.header().measure;
    let by_share = query.recall.is_some() && query.probes.is_none();
    let empty = || First {
        exact: TopK::new(query.limit),
        most: TopK::new(query.limit),
        least: Vec::new(),
        counts: Counts::default(),
    };
    // each thread keeps the nearest of the tasks it took, and what the
    // threads kept is put together. The order of two records is that of
    // their scores and their places, so which thread scored which task
    // changes nothing of the result.
    // `known` is how far, as `TopK` orders records, the last record of
    // the result is at most, from records that were found before. With
    // `l2` that is the square of a distance, and the integers bound the
    // distance itself.
    let run = |tasks: &[Task], known: f32| -> Result<(TopK, Counts)> {
        let found = tasks
            .par_iter()
            .enumerate()
            .try_fold(empty, |found, (t, task)| {
                first(index, t, task, &q, query, found)
            })
            .try_reduce(empty, |mut a, b| {
                a.exact.merge(b.exact);
                a.most.merge(b.most);
                a.least.extend(b.least);
                a.counts.passed += b.counts.passed;
                a.counts.scored += b.counts.scored;
                Ok(a)
            })?;
        // a record that is at least farther than the last of the
        // nearest is at most cannot be in the result. With fewer
        // records than were asked for, every one is in it.
        let known = match measure {
            Measure::L2 => (int8::measured(measure, known) as f32).next_up(),
            Measure::Cosine | Measure::Dot => known,
        };
        let bound = found.most.bound().unwrap_or(f32::INFINITY).min(known);
        let (mut top, mut counts) = (found.exact, found.counts);
        let (again, scored) = found
            .least
            .par_iter()
            .try_fold(
                || (TopK::new(query.limit), 0u64),
                |(mut top, mut scored), (t, least)| {
                    let (n, s, (first, _)) = tasks[*t];
                    let can = |lo: &f32| *lo <= bound;
                    let mut at = 0;
                    while at < least.len() {
                        // a run of records that can be in the result
                        let Some(skip) = least[at..].iter().position(can) else {
                            break;
                        };
                        at += skip;
                        let len = least[at..]
                            .iter()
                            .position(|lo| !can(lo))
                            .unwrap_or(least.len() - at);
                        scan(
                            index,
                            n,
                            s,
                            (first + at as u64, len as u64),
                            &q,
                            &[],
                            &mut top,
                        )?;
                        scored += len as u64;
                        at += len;
                    }
                    Ok((top, scored))
                },
            )
            .try_reduce(
                || (TopK::new(query.limit), 0u64),
                |mut a, b| {
                    a.0.merge(b.0);
                    Ok((a.0, a.1 + b.1))
                },
            )?;
        top.merge(again);
        counts.scored += scored;
        Ok((top, counts))
    };
    // the units that may hold the nearest records first, as many as
    // have the records that were asked for; what they give bounds what
    // the others must reach, and a unit that cannot reach it is left
    // out. Nothing of the result depends on it: a record that is left
    // out is farther than every record of the result.
    let mut work = || -> Result<(TopK, Counts)> {
        let mut note = |units: &[Unit]| {
            if let Some(rounds) = &mut rounds {
                rounds.push(units.iter().map(|u| (u.n, u.number)).collect());
            }
        };
        // the groups of each segment are ranked on a thread of their
        // own, since an index of many segments has many means; the
        // units are in the order of the segments, whichever thread
        // ranked which
        let mut units: Vec<Unit> = index
            .segments()
            .par_iter()
            .enumerate()
            .map(|segment| units_of(index, segment, &q, query))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect();
        units.sort_by(|a, b| a.least.total_cmp(&b.least).then(a.n.cmp(&b.n)));
        let mut held = 0u64;
        let split = units
            .iter()
            .position(|u| {
                let enough = held >= query.limit as u64 && u.least > f32::NEG_INFINITY;
                held += u.ranges.iter().map(|r| r.1).sum::<u64>();
                enough
            })
            .unwrap_or(units.len());
        note(&units[..split]);
        let (mut top, mut counts) = run(&tasks_of(&units[..split]), f32::INFINITY)?;
        let width = query.recall.map_or(1.0, |r| width_of(measure, r));
        let mut left = units.split_off(split);
        let mut taken = units;
        let can = |reach: &Reach, u: &Unit, bound: f32| match u.group {
            Some(group) => reach.can(group, bound),
            None => u.least <= bound,
        };
        // with `recall` the groups that may hold one of
        // the nearest records are read the most promising first, in
        // steps, and are chosen again before each step from all that
        // was read. Steps that find nothing end the search (`quiet_of`):
        // the groups after them promise less.
        // A step says nothing while fewer records than were asked for
        // are found, or if no record of it passes the filters.
        if by_share {
            let records = index.segments().iter().map(|s| s.reference.records).sum();
            let (mut step, mut quiet) = (first_step(taken.len() + left.len(), records), 0);
            let least = least_share(records, q.len());
            let end = query.recall.and_then(|r| quiet_of(measure, r));
            while end.is_none_or(|most| quiet < most) {
                let bound = top.bound().unwrap_or(f32::INFINITY);
                let reach = Reach::new(&taken, &top, (least, width));
                let (mut now, later): (Vec<Unit>, Vec<Unit>) =
                    left.into_iter().partition(|u| can(&reach, u, bound));
                left = later;
                if now.is_empty() {
                    break;
                }
                let least = |u: &Unit| u.group.map_or(f64::from(u.least), |g| reach.least(g));
                now.sort_by(|a, b| {
                    least(a)
                        .total_cmp(&least(b))
                        .then((a.n, a.number).cmp(&(b.n, b.number)))
                });
                left.extend(now.split_off(step.min(now.len())));
                step *= 2;
                note(&now);
                let before = top.bound().and(top.last().copied());
                let (more, read) = run(&tasks_of(&now), bound)?;
                top.merge(more);
                counts.passed += read.passed;
                counts.scored += read.scored;
                taken.extend(now);
                if top.bound().is_some() && top.last().copied() == before {
                    quiet += usize::from(read.passed > 0);
                } else {
                    quiet = 0;
                }
            }
            return Ok((top, counts));
        }
        let bound = top.bound().unwrap_or(f32::INFINITY);
        left.retain(|u| u.least <= bound);
        note(&left);
        let (more, read) = run(&tasks_of(&left), bound)?;
        top.merge(more);
        counts.passed += read.passed;
        counts.scored += read.scored;
        Ok((top, counts))
    };
    let (top, counts) = if query.threads == 0 {
        work()?
    } else {
        rayon::ThreadPoolBuilder::new()
            .num_threads(query.threads)
            .build()
            .map_err(|e| {
                Error::io(
                    "cannot start the threads of a search",
                    std::io::Error::other(e),
                )
            })?
            .install(work)?
    };
    let hits = top
        .into_sorted()
        .into_iter()
        .map(|s| Hit {
            segment: s.segment as usize,
            record: s.record,
            // `far` is the raw score or its negative
            score: score::shown(
                measure,
                match measure {
                    Measure::L2 => s.far,
                    Measure::Cosine | Measure::Dot => -s.far + 0.0,
                },
            ),
        })
        .collect();
    Ok((hits, counts))
}
