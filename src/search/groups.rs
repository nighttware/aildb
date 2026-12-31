//! The groups of a segment: its records put in an order in which those
//! that lie near each other are together, with the mean, the radius
//! and the spread of each group (`docs/format.md`, "Groups"). A search uses them to
//! leave out groups that cannot hold a result, or with a number of
//! probes to score the nearest groups alone.

use std::collections::HashMap;
use std::path::Path;

use rayon::prelude::*;

use super::score::{dot, squared_distance};
use crate::error::{Error, Result};
use crate::format::Measure;
use crate::format::bytes::{Rd, pad8, put_f32s, put_u32, put_u64, u32_at, u64_at};
use crate::format::rows::Rows;
use crate::store::scratch::Numbers;

/// The most groups a segment has.
pub const MAX_GROUPS: usize = 65536;

/// How many of the nearest records the table of a segment is measured
/// for.
pub const TABLE_NEAREST: usize = 10;

/// By what share of itself the spread of a group may differ from the
/// one `check` computes.
pub const SPREAD_WITHIN: f64 = 0.001;

/// How many records of a group have their distances summed together
/// for its spread: the sums of such runs are added in their order, so
/// that the same input gives the same file on any number of threads.
const SPREAD_RUN: usize = 4096;

/// The fewest groups that a thread ranks of those of a segment.
const RANKED_AT_ONCE: usize = 64;

/// The groups part of a segment, read in place.
pub struct Groups<'a> {
    count: usize,
    dimension: usize,
    firsts: &'a [u8],
    radii: &'a [u8],
    spreads: &'a [u8],
    table: &'a [u8],
    means: &'a [u8],
}

impl<'a> Groups<'a> {
    /// The part `bytes` of a segment of `records` records of the
    /// dimension `dimension`.
    pub fn open(bytes: &'a [u8], records: u64, dimension: usize) -> Result<Groups<'a>> {
        let mut rd = Rd::new(bytes, "the groups part");
        let count = rd.u32()? as usize;
        let entries = rd.u32()? as usize;
        if count == 0 || count > MAX_GROUPS || count as u64 > records || entries > count {
            return Err(Error::invalid(
                "a segment has a number of groups that is not 1 to its records",
            ));
        }
        let firsts = rd.take((count + 1) * 8)?;
        let radii = rd.take(count * 4)?;
        let spreads = rd.take(count * 4)?;
        let table = rd.take(entries * 8)?;
        let means = rd.take(count * dimension * 4)?;
        if rd.left() != 0 {
            return Err(Error::invalid("the groups part has bytes after its means"));
        }
        let groups = Groups {
            count,
            dimension,
            firsts,
            radii,
            spreads,
            table,
            means,
        };
        if u64_at(firsts, 0) != 0 || u64_at(firsts, count * 8) != records {
            return Err(Error::invalid(
                "the groups of a segment do not start at its first record and end at its last",
            ));
        }
        for i in 0..count {
            if u64_at(firsts, i * 8) >= u64_at(firsts, i * 8 + 8) {
                return Err(Error::invalid("a group of a segment has no record"));
            }
            let r = groups.radius(i);
            if !r.is_finite() || r < 0.0 {
                return Err(Error::invalid(
                    "a group has a radius that is not a number of 0 or more",
                ));
            }
            let s = groups.spread(i);
            if !s.is_finite() || s < 0.0 {
                return Err(Error::invalid(
                    "a group has a spread that is not a number of 0 or more",
                ));
            }
        }
        let mut last = (0u32, 0f32);
        for i in 0..entries {
            let (probes, share) = groups.entry(i);
            if probes <= last.0 || probes as usize > count || !(last.1..=1.0).contains(&share) {
                return Err(Error::invalid(
                    "the table of the groups of a segment is not in order",
                ));
            }
            last = (probes, share);
        }
        Ok(groups)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The first record of the group `i` and how many it has.
    pub fn range(&self, i: usize) -> (u64, u64) {
        let first = u64_at(self.firsts, i * 8);
        (first, u64_at(self.firsts, i * 8 + 8) - first)
    }

    pub fn radius(&self, i: usize) -> f32 {
        f32::from_bits(u32_at(self.radii, i * 4))
    }

    /// The mean of the group `i`, four bytes an element.
    pub fn mean(&self, i: usize) -> &'a [u8] {
        let width = self.dimension * 4;
        &self.means[i * width..(i + 1) * width]
    }

    /// How far apart the records of the group `i` lie: the mean of
    /// the squared distances of its records from its mean.
    pub fn spread(&self, i: usize) -> f32 {
        f32::from_bits(u32_at(self.spreads, i * 4))
    }

    fn entry(&self, i: usize) -> (u32, f32) {
        (
            u32_at(self.table, i * 8),
            f32::from_bits(u32_at(self.table, i * 8 + 4)),
        )
    }

    /// The table: for a number of probes, the share of the nearest
    /// records that `build` found with it.
    pub fn table(&self) -> Vec<(u32, f32)> {
        (0..self.table.len() / 8).map(|i| self.entry(i)).collect()
    }

    /// The fewest probes with which `build` found the share `recall`
    /// of the nearest records; every group if no entry of the table
    /// reaches it.
    pub fn probes_for(&self, recall: f32) -> usize {
        self.table()
            .iter()
            .find(|(_, share)| *share >= recall)
            .map_or(self.count, |(probes, _)| *probes as usize)
    }

    /// What `check` asks of the part beyond what `open` did: means
    /// that are finite, every record within the radius of its group,
    /// without which a search would leave out a group that holds a
    /// result, and the spread that the records have.
    pub fn validate(&self, vectors: &[u8]) -> Result<()> {
        let width = self.dimension * 4;
        let mut mean = vec![0f32; self.dimension];
        for g in 0..self.count {
            for (m, x) in mean
                .iter_mut()
                .zip(crate::format::bytes::f32s(self.mean(g)))
            {
                if !x.is_finite() {
                    return Err(Error::invalid(
                        "a group has a mean with an element that is not finite",
                    ));
                }
                *m = x;
            }
            let (first, count) = self.range(g);
            let radius = f64::from(self.radius(g));
            let run = &vectors[first as usize * width..(first + count) as usize * width];
            let mut sums = Vec::with_capacity(run.len() / width / SPREAD_RUN + 1);
            for some in run.chunks(SPREAD_RUN * width) {
                let mut sum = 0.0;
                for v in some.chunks_exact(width) {
                    let d = distance(&mean, v);
                    if d > radius {
                        return Err(Error::invalid(format!(
                            "a record of the group {g} is farther from its mean than the radius"
                        )));
                    }
                    sum += d * d;
                }
                sums.push(sum);
            }
            let spread = sums.iter().sum::<f64>() / count as f64;
            if (f64::from(self.spread(g)) - spread).abs() > SPREAD_WITHIN * spread {
                return Err(Error::invalid(format!(
                    "the spread of the group {g} is not that of its records"
                )));
            }
        }
        Ok(())
    }

    /// The groups in the order a search with probes takes them, the
    /// nearest mean first, each with the least that a record of it can
    /// be far from the query, in the order of a search.
    pub fn ranked(&self, measure: Measure, q: &[f32]) -> Vec<Ranked> {
        let rounding = 2.0 * (q.len() as f64 / 16.0 + 8.0) * 1.2e-7;
        let q_len = q
            .iter()
            .map(|x| f64::from(*x) * f64::from(*x))
            .sum::<f64>()
            .sqrt();
        let zeros = vec![0.0; q.len()];
        // in runs of some groups, since a thread that is woken for one
        // costs more than the group
        let mut out: Vec<Ranked> = (0..self.count)
            .into_par_iter()
            .with_min_len(RANKED_AT_ONCE)
            .map(|group| {
                let mean = self.mean(group);
                let radius = f64::from(self.radius(group));
                match measure {
                    Measure::L2 => {
                        let d = f64::from(squared_distance(q, mean)).sqrt();
                        let least = d * (1.0 - rounding) - radius * (1.0 + rounding);
                        let least = match least > 0.0 {
                            true => ((least * least * (1.0 - rounding)) as f32).next_down(),
                            false => f32::NEG_INFINITY,
                        };
                        Ranked {
                            group,
                            near: d,
                            least,
                            mean: (d * d) as f32,
                        }
                    }
                    Measure::Cosine | Measure::Dot => {
                        let p = f64::from(dot(q, mean));
                        let mean_len = f64::from(squared_distance(&zeros, mean)).sqrt();
                        // no record of the group has a greater product
                        // than the mean and the radius allow, and the
                        // sums that give a score round by a share of
                        // the two lengths
                        let most =
                            p + q_len * radius + 2.0 * rounding * q_len * (mean_len + radius);
                        Ranked {
                            group,
                            near: -p,
                            least: ((-most) as f32).next_down(),
                            mean: (-p) as f32,
                        }
                    }
                }
            })
            .collect();
        out.sort_by(|a, b| a.near.total_cmp(&b.near).then(a.group.cmp(&b.group)));
        out
    }
}

/// A group as a query sees it.
#[derive(Clone, Copy, Debug)]
pub struct Ranked {
    pub group: usize,
    /// How far the mean is: the distance, or the negative product.
    near: f64,
    /// The least that a record of the group can be far, as `TopK`
    /// orders records.
    pub least: f32,
    /// How far the mean itself is, as `TopK` orders records: what a
    /// record at the mean would have.
    pub mean: f32,
}

/// The distance of a mean and a vector, in binary64.
fn distance(mean: &[f32], v: &[u8]) -> f64 {
    let (elements, _) = v.as_chunks::<4>();
    mean.iter()
        .zip(elements)
        .map(|(m, e)| {
            let d = f64::from(*m) - f64::from(f32::from_le_bytes(*e));
            d * d
        })
        .sum::<f64>()
        .sqrt()
}

/// The number of groups for `records` records when none is asked for:
/// their square root.
pub fn default_count(records: usize) -> usize {
    ((records as f64).sqrt().round() as usize).clamp(1, MAX_GROUPS)
}

/// The number of groups for a segment of `records` records that is
/// appended to an index which has `index` records with it: as many as
/// the whole index would have, so that a group of the segment is about
/// as wide as a group of one segment of them all, but for a group of
/// 16 records at the least, and never fewer than the segment alone
/// would have. With its own square root a segment of few records has
/// fewer groups than its records have clusters, and a search by
/// `recall` finds less in it (`docs/performance.md`).
pub fn count_within(records: usize, index: usize) -> usize {
    default_count(index.max(records))
        .min(records / 16)
        .max(default_count(records))
}

/// Draws that are the same on every run, so that a build gives the
/// same file for the same input.
struct Draws(u64);

impl Draws {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// The index of the mean nearest the vector `v`; of two equally near
/// the first.
fn nearest(means: &[f32], dimension: usize, v: &[u8]) -> usize {
    let mut best = (f32::INFINITY, 0);
    for (g, mean) in means.chunks_exact(dimension).enumerate() {
        let d = squared_distance(mean, v);
        if d < best.0 {
            best = (d, g);
        }
    }
    best.1
}

/// The means of `count` groups: `members` gives each row with its
/// group. They are summed in binary64 and rounded, and a group that
/// has no row keeps the mean it has in `old`.
fn means_of(
    vectors: &Rows,
    dimension: usize,
    members: impl Iterator<Item = (u32, u32)>,
    count: usize,
    old: &[f32],
) -> Vec<f32> {
    let mut sums = vec![0f64; count * dimension];
    let mut sizes = vec![0u64; count];
    for (row, g) in members {
        let (elements, _) = vectors.row(row as usize).as_chunks::<4>();
        let sum = &mut sums[g as usize * dimension..(g as usize + 1) * dimension];
        for (s, e) in sum.iter_mut().zip(elements) {
            *s += f64::from(f32::from_le_bytes(*e));
        }
        sizes[g as usize] += 1;
    }
    let mut means = old.to_vec();
    for g in 0..count {
        if sizes[g] > 0 {
            for j in 0..dimension {
                means[g * dimension + j] = (sums[g * dimension + j] / sizes[g] as f64) as f32;
            }
        }
    }
    means
}

/// The records of a segment arranged in groups.
pub struct Arranged {
    /// The place `i` of the new order has the record `order[i]` of the
    /// old one.
    pub order: Numbers,
    /// The groups part, for the vectors in the new order.
    pub part: Vec<u8>,
}

/// The vectors in `vectors`, rows of four bytes an element, cut into
/// about `want` groups. It holds no vector: the means, which are found
/// on a sample of the records, and two numbers for each record, the
/// group it is put in and its place in the new order. With `beside`
/// those numbers are in files `<beside>.of` and `<beside>.order`,
/// which are mapped and removed when they are let go, and no memory
/// of the process grows with the records.
pub fn arrange(
    vectors: &Rows,
    dimension: usize,
    want: usize,
    measure: Measure,
    beside: Option<&Path>,
) -> Result<Arranged> {
    let n = vectors.len();
    if vectors.width() != dimension * 4 {
        return Err(Error::invalid(
            "the rows of the vectors are not of the dimension",
        ));
    }
    if n == 0 || n > u32::MAX as usize {
        return Err(Error::invalid(
            "a segment of no records, or of more than 2^32, has no groups",
        ));
    }
    let want = want.clamp(1, MAX_GROUPS.min(n));
    let row = |i: usize| vectors.row(i);
    // a sample of the records, drawn without one twice: the first
    // `want` of it are the means the groups start from. It is the
    // start of a shuffle of all the rows, of which only the rows that
    // a draw moved are kept.
    let mut draws = Draws(0x61696C6462);
    let size = n.min(want * 64);
    let mut moved: HashMap<usize, u32> = HashMap::with_capacity(size * 2);
    let mut rows: Vec<u32> = Vec::with_capacity(size);
    for i in 0..size {
        let j = i + draws.below(n - i);
        let here = moved.get(&i).copied().unwrap_or(i as u32);
        let there = moved.get(&j).copied().unwrap_or(j as u32);
        rows.push(there);
        moved.insert(j, here);
    }
    drop(moved);
    let mut means: Vec<f32> = rows[..want]
        .iter()
        .flat_map(|&r| crate::format::bytes::f32s(row(r as usize)))
        .collect();
    for _ in 0..8 {
        let of: Vec<u32> = rows
            .par_iter()
            .map(|&r| nearest(&means, dimension, row(r as usize)) as u32)
            .collect();
        let members = rows.iter().copied().zip(of.iter().copied());
        means = means_of(vectors, dimension, members, want, &means);
    }
    drop(rows);
    // every record to the group of the nearest mean
    let mut of = Numbers::new(n, beside, "of")?;
    of.fill(|i| nearest(&means, dimension, row(i)) as u32);
    let mut sizes = vec![0u64; want];
    for g in of.iter() {
        sizes[g as usize] += 1;
    }
    // the groups that have a record, in their order, and the records
    // of each in the order they had
    let kept: Vec<usize> = (0..want).filter(|&g| sizes[g] > 0).collect();
    let mut firsts = Vec::with_capacity(kept.len() + 1);
    let mut at = vec![0u64; want];
    let mut total = 0u64;
    for &g in &kept {
        firsts.push(total);
        at[g] = total;
        total += sizes[g];
    }
    firsts.push(total);
    let mut order = Numbers::new(n, beside, "order")?;
    for (i, g) in of.iter().enumerate() {
        order.set(at[g as usize] as usize, i as u32);
        at[g as usize] += 1;
    }
    // the mean of each group as it came out, the radius about it and
    // the spread of its records
    let members = (0..n as u32).zip(of.iter());
    let means = means_of(vectors, dimension, members, want, &means);
    let mut radii = Vec::with_capacity(kept.len());
    let mut spreads = Vec::with_capacity(kept.len());
    let mut kept_means = Vec::with_capacity(kept.len() * dimension);
    for (k, &g) in kept.iter().enumerate() {
        let mean = &means[g * dimension..(g + 1) * dimension];
        let (first, end) = (firsts[k] as usize, firsts[k + 1] as usize);
        // the farthest record and the sum of the squares, of each run
        // of records, the runs in their order
        let runs: Vec<(f64, f64)> = (0..(end - first).div_ceil(SPREAD_RUN))
            .into_par_iter()
            .map(|r| {
                let from = first + r * SPREAD_RUN;
                (from..end.min(from + SPREAD_RUN)).fold((0.0, 0.0), |(far, sum): (f64, f64), p| {
                    let d = distance(mean, row(order.get(p) as usize));
                    (far.max(d), sum + d * d)
                })
            })
            .collect();
        let far = runs.iter().map(|r| r.0).fold(0.0, f64::max);
        // rounded up, and a little more for the rounding of what a
        // check and a search compute from it
        radii.push(((far * (1.0 + 1e-6)) as f32).next_up());
        spreads.push((runs.iter().map(|r| r.1).sum::<f64>() / (end - first) as f64) as f32);
        kept_means.extend_from_slice(mean);
    }
    // the place of each group among those that have a record
    let mut place = vec![0u32; want];
    for (k, &g) in kept.iter().enumerate() {
        place[g] = k as u32;
    }
    let group_of = |i: usize| place[of.get(i) as usize] as usize;
    let table = table(
        vectors,
        dimension,
        measure,
        &group_of,
        kept.len(),
        &kept_means,
    );
    let mut part = Vec::new();
    put_u32(&mut part, kept.len() as u32);
    put_u32(&mut part, table.len() as u32);
    for f in &firsts {
        put_u64(&mut part, *f);
    }
    put_f32s(&mut part, &radii);
    put_f32s(&mut part, &spreads);
    for (probes, share) in &table {
        put_u32(&mut part, *probes);
        put_f32s(&mut part, &[*share]);
    }
    debug_assert_eq!(part.len(), pad8(part.len()));
    put_f32s(&mut part, &kept_means);
    Ok(Arranged { order, part })
}

/// The numbers of probes the table is measured for, up to `groups`:
/// 1, 2, 3, 4, 6, 8, 12, 16 and so on.
fn ladder(groups: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut p = 1;
    while p < groups {
        out.push(p);
        if p >= 2 && p.is_power_of_two() && p + p / 2 < groups {
            out.push(p + p / 2);
        }
        p *= 2;
    }
    out.push(groups);
    out.sort_unstable();
    out.dedup();
    out
}

/// For each number of probes of the ladder, the share of the
/// `TABLE_NEAREST` nearest records of a query that are in the groups a
/// search with that number takes, as a mean over queries that are
/// records of the segment, at most 64 of them. `group_of` gives the
/// group of a record of the old order.
fn table(
    vectors: &Rows,
    dimension: usize,
    measure: Measure,
    group_of: &(dyn Fn(usize) -> usize + Sync),
    groups: usize,
    means: &[f32],
) -> Vec<(u32, f32)> {
    let width = dimension * 4;
    let n = vectors.len();
    if groups == 1 {
        return vec![(1, 1.0)];
    }
    let row = |i: usize| vectors.row(i);
    let far = |q: &[f32], v: &[u8]| match measure {
        Measure::L2 => squared_distance(q, v),
        Measure::Cosine | Measure::Dot => -dot(q, v),
    };
    let queries = n.min(64);
    let nearest = TABLE_NEAREST.min(n);
    // for each query, the place among the groups of the group of each
    // of its nearest records
    let places: Vec<Vec<usize>> = (0..queries)
        .into_par_iter()
        .map(|k| {
            let q: Vec<f32> = crate::format::bytes::f32s(row(k * (n / queries))).collect();
            // the nearest so far, the farthest of them last
            let mut best: Vec<(f32, usize)> = Vec::with_capacity(nearest + 1);
            let before =
                |a: &(f32, usize), b: &(f32, usize)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
            for i in 0..n {
                let one = (far(&q, row(i)), i);
                if best.len() == nearest && before(&one, &best[nearest - 1]).is_ge() {
                    continue;
                }
                let at = best.partition_point(|b| before(b, &one).is_lt());
                best.insert(at, one);
                best.truncate(nearest);
            }
            let mut ranked: Vec<(f32, usize)> = means
                .chunks_exact(dimension)
                .enumerate()
                .map(|(g, mean)| {
                    let mut bytes = Vec::with_capacity(width);
                    put_f32s(&mut bytes, mean);
                    (far(&q, &bytes), g)
                })
                .collect();
            ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut place = vec![0usize; groups];
            for (p, (_, g)) in ranked.iter().enumerate() {
                place[*g] = p;
            }
            best.iter().map(|(_, i)| place[group_of(*i)]).collect()
        })
        .collect();
    let total = (queries * nearest) as f64;
    ladder(groups)
        .into_iter()
        .map(|probes| {
            let found = places.iter().flatten().filter(|&&p| p < probes).count();
            (probes as u32, (found as f64 / total) as f32)
        })
        .collect()
}

/// The rows of `width` bytes in `rows` put in the order `order`, the
/// new row `i` being the old row `order[i]`, with no second copy of
/// them.
pub fn permute(rows: &mut [u8], width: usize, order: &[u32]) {
    let mut moved = vec![false; order.len()];
    let mut held = vec![0u8; width];
    for start in 0..order.len() {
        if moved[start] || order[start] as usize == start {
            moved[start] = true;
            continue;
        }
        // the row at `start` is held while the rows of its cycle each
        // move to their place
        held.copy_from_slice(&rows[start * width..(start + 1) * width]);
        let mut to = start;
        loop {
            let from = order[to] as usize;
            moved[to] = true;
            if from == start {
                rows[to * width..(to + 1) * width].copy_from_slice(&held);
                break;
            }
            rows.copy_within(from * width..(from + 1) * width, to * width);
            to = from;
        }
    }
}

/// The items of `items` in the order `order`.
pub fn reorder<T>(items: Vec<T>, order: &[u32]) -> Vec<T> {
    let mut slots: Vec<Option<T>> = items.into_iter().map(Some).collect();
    order
        .iter()
        .filter_map(|&i| slots.get_mut(i as usize).and_then(Option::take))
        .collect()
}
