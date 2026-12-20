//! The points of a picture that was read: three bytes each, red,
//! green and blue, row by row from the top. What the engine does to
//! them before a model has them is here, apart from llama.cpp, so
//! that a test computes it without a model (`docs/embedding.md`,
//! "The most tokens of an image").

/// The values of a line of `count` points made `to` points: each
/// point of the result is the mean of the points it covers, by the
/// part of each that it covers. `at` gives the three values of a
/// point of the line and `put` takes those of a point of the result.
/// The sums are of integers, so the result is the same on every
/// machine.
fn fewer(
    count: usize,
    to: usize,
    at: impl Fn(usize) -> [u8; 3],
    mut put: impl FnMut(usize, [u8; 3]),
) {
    let (count, to) = (count as u64, to as u64);
    for x in 0..to {
        // in parts of a point of which a point of the line has `to`
        // and a point of the result `count`
        let (first, end) = (x * count, (x + 1) * count);
        let mut sums = [0u64; 3];
        let mut i = first / to;
        while i * to < end {
            let part = end.min((i + 1) * to) - first.max(i * to);
            let values = at(i as usize);
            for (sum, value) in sums.iter_mut().zip(values) {
                *sum += u64::from(value) * part;
            }
            i += 1;
        }
        // the parts of a point of the result are `count`, so the
        // mean is at most 255
        put(
            x as usize,
            sums.map(|sum| ((sum + count / 2) / count) as u8),
        );
    }
}

/// The points of a picture of `width` by `height` made a picture of
/// `to_width` by `to_height`, neither of which is more than it was
/// nor 0: each point of the result is the mean of the points of the
/// picture that it covers. `points` has three bytes for each point,
/// and so has the result. Nothing is given for numbers that are not
/// those of such a picture. The engine makes a picture narrower with
/// it when a model would make it more tokens than were asked for; it
/// is public for the test of it.
pub fn shrink(
    points: &[u8],
    width: usize,
    height: usize,
    to_width: usize,
    to_height: usize,
) -> Option<Vec<u8>> {
    let bytes = width.checked_mul(height)?.checked_mul(3)?;
    if points.len() != bytes
        || to_width == 0
        || to_height == 0
        || to_width > width
        || to_height > height
    {
        return None;
    }
    // the rows made narrower, then the columns made lower
    let mut rows = vec![0u8; to_width * height * 3];
    for y in 0..height {
        let from = &points[y * width * 3..(y + 1) * width * 3];
        let row = &mut rows[y * to_width * 3..(y + 1) * to_width * 3];
        fewer(
            width,
            to_width,
            |x| [from[x * 3], from[x * 3 + 1], from[x * 3 + 2]],
            |x, values| row[x * 3..x * 3 + 3].copy_from_slice(&values),
        );
    }
    if to_height == height {
        return Some(rows);
    }
    let mut out = vec![0u8; to_width * to_height * 3];
    for x in 0..to_width {
        let at = |y: usize| {
            let i = (y * to_width + x) * 3;
            [rows[i], rows[i + 1], rows[i + 2]]
        };
        let mut column = vec![[0u8; 3]; to_height];
        fewer(height, to_height, at, |y, values| column[y] = values);
        for (y, values) in column.iter().enumerate() {
            let i = (y * to_width + x) * 3;
            out[i..i + 3].copy_from_slice(values);
        }
    }
    Some(out)
}

/// The side of a picture that a model made `tokens` tokens where at
/// most `most` were asked for, made shorter for it: `side` is the
/// longer one, in points. A model makes a picture of too many points
/// smaller by the square root of what is too much, and keeps the
/// shorter side at one row of its patches at least, so the tokens of
/// a picture that is one row go with the square root of its longer
/// side: the side is made shorter by the square of `most / tokens`,
/// and by a point at least. Nothing is given for a side that cannot
/// be made shorter. It is public for the test of it.
pub fn shorter(side: u32, tokens: usize, most: u32) -> Option<u32> {
    if side <= 1 || tokens == 0 {
        return None;
    }
    let (tokens, most) = (tokens as u128, u128::from(most));
    let to = u128::from(side) * most * most / (tokens * tokens);
    // within `side - 1`, which a `u32` holds
    Some(to.clamp(1, u128::from(side) - 1) as u32)
}
