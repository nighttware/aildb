//! The score of a record for a query, `docs/format.md`, "Scores". The
//! arithmetic is binary32, and the order of its sums is fixed, so a
//! score has the same bits on every machine.

use crate::error::{Error, Result};
use crate::format::Measure;
use multiversion::multiversion;

/// The number of partial sums.
pub const LANES: usize = 16;

/// The partial sums added, always in the same pairs.
fn fold(l: [f32; LANES]) -> f32 {
    let mut a = [0f32; 8];
    for j in 0..8 {
        a[j] = l[j] + l[j + 8];
    }
    let b = [a[0] + a[4], a[1] + a[5], a[2] + a[6], a[3] + a[7]];
    (b[0] + b[2]) + (b[1] + b[3])
}

// The loops over the whole runs of `LANES` elements are functions of
// their own that are never put into their callers: where the compiler
// sees a loop with what adds its partial sums together it takes the
// sums apart and puts them together again at each turn, which takes
// half as long again or twice as long.
// Each is compiled twice for x86-64, and the first call takes the one
// for what the processor has: AVX2, or what every x86-64 has. The sums
// are the same to the bit, so FMA, which rounds once where a product
// and a sum round twice, is not asked for.

/// The partial sums of the products of `q` and `v`.
#[multiversion(targets("x86_64+avx2"))]
fn products(q: &[[f32; LANES]], v: &[[[u8; 4]; LANES]]) -> [f32; LANES] {
    let mut l = [0f32; LANES];
    for (qs, vs) in q.iter().zip(v) {
        for j in 0..LANES {
            l[j] += qs[j] * f32::from_le_bytes(vs[j]);
        }
    }
    l
}

/// The partial sums of the squares of the differences of `q` and `v`.
#[multiversion(targets("x86_64+avx2"))]
fn squares(q: &[[f32; LANES]], v: &[[[u8; 4]; LANES]]) -> [f32; LANES] {
    let mut l = [0f32; LANES];
    for (qs, vs) in q.iter().zip(v) {
        for j in 0..LANES {
            let d = qs[j] - f32::from_le_bytes(vs[j]);
            l[j] += d * d;
        }
    }
    l
}

/// The product of the query `q` and the vector in the bytes `v`, four
/// for each element.
pub fn dot(q: &[f32], v: &[u8]) -> f32 {
    let (vc, _) = v.as_chunks::<4>();
    let (qw, qr) = q.as_chunks::<LANES>();
    let (vw, vr) = vc.as_chunks::<LANES>();
    let mut l = products(qw, vw);
    for (j, (x, y)) in qr.iter().zip(vr).enumerate() {
        l[j] += x * f32::from_le_bytes(*y);
    }
    fold(l)
}

/// The sum of the squares of the differences of `q` and the vector in
/// `v`: the square of their distance.
pub fn squared_distance(q: &[f32], v: &[u8]) -> f32 {
    let (vc, _) = v.as_chunks::<4>();
    let (qw, qr) = q.as_chunks::<LANES>();
    let (vw, vr) = vc.as_chunks::<LANES>();
    let mut l = squares(qw, vw);
    for (j, (x, y)) in qr.iter().zip(vr).enumerate() {
        let d = x - f32::from_le_bytes(*y);
        l[j] += d * d;
    }
    fold(l)
}

/// The vector divided by its length, which is computed in binary64 in
/// the order of the elements. A vector of the length 0, or with an
/// element or a length that is not finite, cannot be.
pub fn normalize(v: &mut [f32]) -> Result<()> {
    let mut sum = 0f64;
    for &x in v.iter() {
        if !x.is_finite() {
            return Err(Error::invalid("a vector has an element that is not finite"));
        }
        sum += x as f64 * x as f64;
    }
    let len = sum.sqrt();
    if len == 0.0 {
        return Err(Error::invalid(
            "a vector of the length 0 has no direction to compare",
        ));
    }
    for x in v.iter_mut() {
        *x = (*x as f64 / len) as f32;
    }
    Ok(())
}

/// How far the square of the length of a stored vector of the measure
/// `cosine` may be from 1.
pub const UNIT_TOLERANCE: f64 = 1e-5;

/// Whether the vector in `v` has the length 1 within the tolerance.
pub fn is_unit(v: &[u8]) -> bool {
    let (vc, _) = v.as_chunks::<4>();
    let sum: f64 = vc
        .iter()
        .map(|c| {
            let x = f32::from_le_bytes(*c) as f64;
            x * x
        })
        .sum();
    (sum - 1.0).abs() <= UNIT_TOLERANCE
}

/// What a search compares records by: for `l2` the square of the
/// distance, where less is nearer, and for the others the product,
/// where more is nearer. The query of `cosine` was normalized.
pub fn raw(measure: Measure, q: &[f32], v: &[u8]) -> f32 {
    match measure {
        Measure::L2 => squared_distance(q, v),
        Measure::Cosine | Measure::Dot => dot(q, v),
    }
}

/// The score that is printed: the distance itself for `l2`.
pub fn shown(measure: Measure, raw: f32) -> f32 {
    match measure {
        Measure::L2 => raw.sqrt(),
        Measure::Cosine | Measure::Dot => raw,
    }
}

/// Whether the raw value `a` is nearer than `b`.
pub fn nearer(measure: Measure, a: f32, b: f32) -> bool {
    match measure {
        Measure::L2 => a < b,
        Measure::Cosine | Measure::Dot => a > b,
    }
}
