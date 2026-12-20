//! The engine of speech of the tests: tones are words and silence is
//! a pause, so the passages and their times are known.
#![cfg(feature = "fake-embedder")]

use aildb::transcribe::fake::WORDS;
use aildb::transcribe::{self, Options, RATE, Segment};

/// Samples: for each part its length in milliseconds and the word
/// whose tone is heard in it, or nothing for silence.
fn samples(parts: &[(u64, Option<usize>)]) -> Vec<f32> {
    let mut out = Vec::new();
    for (ms, word) in parts {
        let n = (*ms * u64::from(RATE) / 1000) as usize;
        let hz = word.map_or(0.0, |w| (w + 1) as f32 * 100.0);
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            out.push(match word {
                Some(_) => 0.5 * (std::f32::consts::TAU * hz * t).sin(),
                None => 0.0,
            });
        }
    }
    out
}

fn passage(start_ms: u64, end_ms: u64, text: &str) -> Segment {
    Segment {
        start_ms,
        end_ms,
        text: text.to_string(),
    }
}

/// Tones that follow one another are the words of one passage, and a
/// pause of 300 ms ends it: speech that begins in the middle of a
/// recording has the time it begins at. A shorter pause is within a
/// passage, a tone that lasts is one word, and one that comes again
/// after another is said again.
#[test]
fn tones_are_words_and_a_pause_ends_a_passage() {
    let mut engine = transcribe::open("fake-speech:", &Options::default()).unwrap();
    let heard = samples(&[
        (2000, None),
        (300, Some(0)),
        (300, Some(1)),
        (100, None),
        (200, Some(0)),
        (500, None),
        (400, Some(23)),
        (1000, None),
    ]);
    assert_eq!(
        engine.transcribe(&heard).unwrap(),
        [
            passage(2000, 2900, "river copper river."),
            passage(3400, 3800, "zephyr."),
        ]
    );
    assert_eq!(WORDS[0], "river");
    assert_eq!(WORDS[23], "zephyr");
}

/// Silence, no sample at all and a noise that is no tone of a word
/// give no passage; a passage that the samples end in ends with them.
#[test]
fn what_gives_no_passage() {
    let mut engine = transcribe::open("fake-speech:", &Options::default()).unwrap();
    assert_eq!(engine.transcribe(&[]).unwrap(), []);
    assert_eq!(engine.transcribe(&samples(&[(3000, None)])).unwrap(), []);
    // 5 kHz is above the last word
    let high: Vec<f32> = (0..RATE)
        .map(|i| 0.5 * (std::f32::consts::TAU * 5000.0 * i as f32 / RATE as f32).sin())
        .collect();
    assert_eq!(engine.transcribe(&high).unwrap(), []);
    assert_eq!(
        engine
            .transcribe(&samples(&[(500, None), (500, Some(4))]))
            .unwrap(),
        [passage(500, 1000, "winter.")]
    );
}

/// Each of the words is heard as itself, from the lowest tone to the
/// highest.
#[test]
fn every_word_is_heard_as_itself() {
    let mut engine = transcribe::open("fake-speech:", &Options::default()).unwrap();
    for (i, word) in WORDS.iter().enumerate() {
        let heard = engine.transcribe(&samples(&[(200, Some(i))])).unwrap();
        assert_eq!(heard, [passage(0, 200, &format!("{word}."))], "{i}");
    }
}
