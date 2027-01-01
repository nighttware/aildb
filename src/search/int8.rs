//! The vectors of a segment as integers of 8 bits, a quarter of their
//! bytes: a search scores every record from them first, and then
//! scores again, from the vectors themselves, only the records that
//! could be in the result (`docs/format.md`, "Integers").

use crate::format::Measure;
use multiversion::multiversion;

/// The bytes before the integers: the scale as a binary32 and four
/// zeros.
pub const HEAD: usize = 8;

/// The integers part for the vectors in `vectors`, four bytes an
/// element: the scale, which is the largest magnitude of an element,
/// and each element as the nearest of the 255 steps from the negative
/// of the scale to the scale.
pub fn encode(vectors: &[u8]) -> Vec<u8> {
    let scale = scale_of(&[vectors]);
    let mut out = Vec::with_capacity(HEAD + vectors.len() / 4);
    out.extend_from_slice(&head(scale));
    steps(scale, vectors, &mut out);
    out
}

/// The scale of the integers of the vectors in `runs`: the largest
/// magnitude of an element, or 1 where every element is 0.
pub fn scale_of(runs: &[&[u8]]) -> f32 {
    let mut scale = 0f32;
    for run in runs {
        let (elements, _) = run.as_chunks::<4>();
        for e in elements {
            scale = scale.max(f32::from_le_bytes(*e).abs());
        }
    }
    if scale == 0.0 { 1.0 } else { scale }
}

/// The bytes of an integers part before its integers.
pub fn head(scale: f32) -> [u8; HEAD] {
    let mut out = [0; HEAD];
    out[..4].copy_from_slice(&scale.to_le_bytes());
    out
}

/// The integers of the elements in `vectors` put after `out`.
pub fn steps(scale: f32, vectors: &[u8], out: &mut Vec<u8>) {
    let (elements, _) = vectors.as_chunks::<4>();
    out.extend(elements.iter().map(|e| {
        let step = (f32::from_le_bytes(*e) / scale * 127.0).round();
        step.clamp(-127.0, 127.0) as i8 as u8
    }));
}

/// Whether `part` is the integers part of `vectors`, with no second
/// copy of it.
pub fn is_of(part: &[u8], vectors: &[u8]) -> bool {
    let scale = scale_of(&[vectors]);
    if part.len() != HEAD + vectors.len() / 4 || part[..HEAD] != head(scale) {
        return false;
    }
    let mut some = Vec::with_capacity(PIECE / 4);
    vectors
        .chunks(PIECE)
        .zip(part[HEAD..].chunks(PIECE / 4))
        .all(|(v, p)| {
            some.clear();
            steps(scale, v, &mut some);
            some == p
        })
}

/// The bytes of vectors that are made integers at a time.
pub const PIECE: usize = 1 << 16;

/// The scale of an integers part, if its first bytes are one.
pub fn scale(part: &[u8]) -> Option<f32> {
    let head = part.get(..HEAD)?;
    let scale = f32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    (head[4..] == [0; 4] && scale.is_finite() && scale > 0.0).then_some(scale)
}

const LANES: usize = 16;

fn fold(l: [f32; LANES]) -> f32 {
    l.iter().sum()
}

/// The partial sums of the products of `q` and `v`, in a function of
/// its own for what `score.rs` says of its loops.
#[multiversion(targets("x86_64+avx2"))]
fn products(q: &[[f32; LANES]], v: &[[u8; LANES]]) -> [f32; LANES] {
    let mut l = [0f32; LANES];
    for (qs, vs) in q.iter().zip(v) {
        for j in 0..LANES {
            l[j] += qs[j] * (vs[j] as i8 as f32);
        }
    }
    l
}

/// The partial sums of the squares of the differences of `q` and `v`,
/// whose step is `step`.
#[multiversion(targets("x86_64+avx2"))]
fn squares(q: &[[f32; LANES]], v: &[[u8; LANES]], step: f32) -> [f32; LANES] {
    let mut l = [0f32; LANES];
    for (qs, vs) in q.iter().zip(v) {
        for j in 0..LANES {
            let d = qs[j] - (vs[j] as i8 as f32) * step;
            l[j] += d * d;
        }
    }
    l
}

/// The product of the query and a vector of integers, in steps: the
/// product of the vector as the integers have it is this times the
/// scale over 127.
fn dot(q: &[f32], v: &[u8]) -> f32 {
    let (qw, qr) = q.as_chunks::<LANES>();
    let (vw, vr) = v.as_chunks::<LANES>();
    let mut l = products(qw, vw);
    for (j, (x, y)) in qr.iter().zip(vr).enumerate() {
        l[j] += x * (*y as i8 as f32);
    }
    fold(l)
}

/// The square of the distance of the query and a vector of integers
/// whose step is `step`.
fn squared_distance(q: &[f32], v: &[u8], step: f32) -> f32 {
    let (qw, qr) = q.as_chunks::<LANES>();
    let (vw, vr) = v.as_chunks::<LANES>();
    let mut l = squares(qw, vw, step);
    for (j, (x, y)) in qr.iter().zip(vr).enumerate() {
        let d = x - (*y as i8 as f32) * step;
        l[j] += d * d;
    }
    fold(l)
}

/// What is known of a query against the integers of one segment: how
/// to turn the integers of a record into the least and the most that
/// its true score can be.
pub struct Bounds {
    measure: Measure,
    step: f32,
    /// For the products: how far the product of the integers can be
    /// from the true one. For the distance: how far the vector of the
    /// integers can be from the true one.
    slack: f64,
    /// The share of a sum that its rounding can change, twice: once
    /// for the sum of the integers and once for the true one.
    rounding: f64,
}

impl Bounds {
    pub fn new(measure: Measure, q: &[f32], scale: f32) -> Bounds {
        let n = q.len() as f64;
        // a sum of n terms in 16 partial sums rounds n / 16 + 4 times
        // at most, each by half a unit in the last place, 2^-24 of the
        // sum of the magnitudes; twice that is allowed
        let rounding = 2.0 * (n / 16.0 + 8.0) * 1.2e-7;
        // an element is at most half a step from its integer; the
        // thousandth more is for the rounding of the division
        let half_step = f64::from(scale) / 254.0 * 1.001;
        let slack = match measure {
            Measure::L2 => n.sqrt() * half_step,
            Measure::Cosine | Measure::Dot => {
                let l1: f64 = q.iter().map(|x| f64::from(x.abs())).sum();
                l1 * (half_step + rounding * f64::from(scale))
            }
        };
        Bounds {
            measure,
            step: scale / 127.0,
            slack,
            rounding,
        }
    }

    /// How far the record of the integers `v` is at least and at most,
    /// in the order of a search, where less is nearer: for the
    /// products their negatives, for the distance the distance itself.
    pub fn of(&self, q: &[f32], v: &[u8]) -> (f64, f64) {
        match self.measure {
            Measure::L2 => {
                let d = f64::from(squared_distance(q, v, self.step).max(0.0)).sqrt();
                (
                    d * (1.0 - self.rounding) - self.slack,
                    d * (1.0 + self.rounding) + self.slack,
                )
            }
            Measure::Cosine | Measure::Dot => {
                let far = -f64::from(dot(q, v)) * f64::from(self.step);
                (far - self.slack, far + self.slack)
            }
        }
    }
}

/// `far`, the place of a true score in the order of a search, as the
/// bounds measure it: for the distance its root.
pub fn measured(measure: Measure, far: f32) -> f64 {
    match measure {
        Measure::L2 => f64::from(far.max(0.0)).sqrt(),
        Measure::Cosine | Measure::Dot => f64::from(far),
    }
}
