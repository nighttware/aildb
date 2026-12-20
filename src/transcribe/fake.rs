//! An engine of speech for the tests, which needs no model file: a
//! tone is a word, by its pitch, and silence is a pause, so that a
//! test writes samples in which known words are said at known times.
//! It is compiled only with the feature `fake-embedder`, which the
//! executable that is distributed has not.

use super::{RATE, Segment, Transcriber};
use crate::error::Result;

/// What the name of its model begins with: `fake-speech:`.
pub const NAME: &str = "fake-speech:";

/// The words: a tone of `(i + 1) * 100` Hz is the word `i`.
pub const WORDS: [&str; 24] = [
    "river", "copper", "lantern", "harbour", "winter", "orchard", "signal", "marble", "saddle",
    "thunder", "garden", "ledger", "candle", "window", "anchor", "meadow", "pepper", "ribbon",
    "silver", "tunnel", "violet", "walnut", "yellow", "zephyr",
];

/// A tenth of a second, in which a tone is heard or not.
const WINDOW: usize = RATE as usize / 10;
/// The windows of silence that end a passage: 300 ms.
const PAUSE: usize = 3;
/// Below this a window is silence: the root of the mean square. A
/// tone of a test is ten times as loud, and what a codec leaves
/// around one is not.
const QUIET: f32 = 0.05;
/// A sample this far from zero is loud: a fifth of a tone of a test.
const LOUD: f32 = 0.1;

pub struct Fake;

/// What a window is heard as.
enum Heard {
    Silence,
    /// The tone of a word, in at least three of its quarters.
    Word(usize),
    /// A sound that is no one tone: a tone that begins or ends in
    /// the window, or two of them. It is of a passage, and adds no
    /// word to it.
    Other,
}

/// The tone of a part of a window, as the word it is, by how often
/// its samples go from loud on one side of zero to loud on the
/// other, which a tone of `f` Hz does `2 f` times a second, counted
/// from the first time to the last. What is not loud is not counted,
/// so that what a codec leaves in silence is no tone.
fn tone(part: &[f32]) -> Option<usize> {
    let mut changes = Vec::new();
    let mut side = 0i8;
    for (i, s) in part.iter().enumerate() {
        let now = match *s {
            s if s > LOUD => 1,
            s if s < -LOUD => -1,
            _ => continue,
        };
        if side != 0 && now != side {
            changes.push(i);
        }
        side = now;
    }
    let (first, last) = (*changes.first()?, *changes.last()?);
    if last == first {
        return None;
    }
    let hz = (changes.len() - 1) as f32 * RATE as f32 / (2.0 * (last - first) as f32);
    let tone = (hz / 100.0).round() as usize;
    (1..=WORDS.len()).contains(&tone).then(|| tone - 1)
}

fn heard(window: &[f32]) -> Heard {
    let power: f32 = window.iter().map(|s| s * s).sum::<f32>() / window.len() as f32;
    if power.sqrt() < QUIET {
        return Heard::Silence;
    }
    let quarters: Vec<Option<usize>> = window.chunks(WINDOW / 4).map(tone).collect();
    for word in quarters.iter().flatten() {
        if quarters.iter().filter(|q| **q == Some(*word)).count() >= 3 {
            return Heard::Word(*word);
        }
    }
    Heard::Other
}

impl Transcriber for Fake {
    /// A passage is the words of the tones that follow one another
    /// without a pause of 300 ms, each tone once however long it is,
    /// with a full stop after them. Its time is that of its windows,
    /// so it begins and ends at a tenth of a second. A sound in
    /// which no word is heard is no passage.
    fn transcribe(&mut self, samples: &[f32]) -> Result<Vec<Segment>> {
        let mut out = Vec::new();
        // the passage that is heard: its first window, the window
        // after its last sound, and its words
        let mut passage: Option<(usize, usize, Vec<usize>)> = None;
        let mut last = None;
        let mut close = |passage: &mut Option<(usize, usize, Vec<usize>)>| {
            if let Some((first, end, words)) = passage.take()
                && !words.is_empty()
            {
                let text: Vec<&str> = words.iter().map(|w| WORDS[*w]).collect();
                out.push(Segment {
                    start_ms: first as u64 * 100,
                    end_ms: end as u64 * 100,
                    text: format!("{}.", text.join(" ")),
                });
            }
        };
        for (i, window) in samples.chunks(WINDOW).enumerate() {
            // what is left after the last whole window is not heard
            let sound = match window.len() == WINDOW {
                true => heard(window),
                false => Heard::Silence,
            };
            match sound {
                Heard::Silence => {
                    last = None;
                    if passage.as_ref().is_some_and(|p| i + 1 - p.1 >= PAUSE) {
                        close(&mut passage);
                    }
                }
                Heard::Other => {
                    passage.get_or_insert_with(|| (i, i, Vec::new())).1 = i + 1;
                }
                Heard::Word(w) => {
                    let open = passage.get_or_insert_with(|| (i, i, Vec::new()));
                    if last != Some(w) {
                        open.2.push(w);
                    }
                    open.1 = i + 1;
                    last = Some(w);
                }
            }
        }
        close(&mut passage);
        Ok(out)
    }
}
