//! The products and the distances of a search are the sums that
//! `docs/format.md` says, to the bit, whatever instructions the
//! processor has.

use aildb::format::Measure;
use aildb::search::int8::{Bounds, HEAD, encode, scale};
use aildb::search::score::{dot, squared_distance};

/// Numbers that look drawn at random, the same in each run.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        // of many magnitudes, so that the order of a sum is seen in it
        let unit = (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
        unit * [1.0, 1e-3, 37.0, 1e4][(self.0 >> 33) as usize % 4]
    }
}

/// Sixteen partial sums, added in the pairs of `docs/format.md`.
fn sum(terms: impl Iterator<Item = f32>) -> f32 {
    let mut l = [0f32; 16];
    for (i, x) in terms.enumerate() {
        l[i % 16] += x;
    }
    let mut n = 16;
    while n > 1 {
        n /= 2;
        for j in 0..n {
            l[j] += l[j + n];
        }
    }
    l[0]
}

/// Dimensions of whole runs of 16, of less than one, and of both.
fn dimensions() -> impl Iterator<Item = usize> {
    (1..=67).chain([384, 767, 768, 1000, 1024])
}

#[test]
fn a_score_is_its_sum_to_the_bit() {
    let mut numbers = Numbers(1);
    for d in dimensions() {
        for _ in 0..20 {
            let q: Vec<f32> = (0..d).map(|_| numbers.next()).collect();
            let v: Vec<f32> = (0..d).map(|_| numbers.next()).collect();
            let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
            let product = sum(q.iter().zip(&v).map(|(x, y)| x * y));
            let square = sum(q.iter().zip(&v).map(|(x, y)| (x - y) * (x - y)));
            assert_eq!(dot(&q, &bytes).to_bits(), product.to_bits(), "{d}");
            let found = squared_distance(&q, &bytes);
            assert_eq!(found.to_bits(), square.to_bits(), "{d}");
        }
    }
}

#[test]
fn the_bounds_of_the_integers_hold_the_true_score() {
    let mut numbers = Numbers(2);
    for d in dimensions() {
        for _ in 0..20 {
            let q: Vec<f32> = (0..d).map(|_| numbers.next()).collect();
            let v: Vec<f32> = (0..d).map(|_| numbers.next()).collect();
            let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
            let part = encode(&bytes);
            let step = f64::from(scale(&part).unwrap()) / 127.0;
            let of = |i: usize| f64::from(part[HEAD + i] as i8) * step;
            let pairs = || q.iter().map(|x| f64::from(*x)).zip(0..d);
            let product: f64 = pairs().map(|(x, i)| x * of(i)).sum();
            let distance: f64 = pairs().map(|(x, i)| (x - of(i)).powi(2)).sum();
            for (measure, score, integers) in [
                (Measure::Dot, -f64::from(dot(&q, &bytes)), -product),
                (
                    Measure::L2,
                    f64::from(squared_distance(&q, &bytes)).sqrt(),
                    distance.sqrt(),
                ),
            ] {
                let (lo, hi) =
                    Bounds::new(measure, &q, scale(&part).unwrap()).of(&q, &part[HEAD..]);
                assert!(lo <= score && score <= hi, "{d}: {lo} {score} {hi}");
                // and they are about what the integers give
                let middle = (lo + hi) / 2.0;
                let near = (hi - lo) / 100.0 + middle.abs() * 1e-6;
                assert!(
                    (middle - integers).abs() <= near,
                    "{d}: {middle} {integers}"
                );
            }
        }
    }
}
