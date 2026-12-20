//! Where the engine of speech hears a voice, and which passage of a
//! model is words: a model of speech writes words for noise, so it
//! is given what a voice is in. It needs no model file: the model of
//! the detector is a part of the executable.
#![cfg(feature = "whisper")]

use aildb::transcribe::RATE;
use aildb::transcribe::whisper::{Voice, spoken};

/// The samples of a WAV file of 16 kHz, one channel and 16 bits:
/// what follows the chunk `data`.
fn wav(bytes: &[u8]) -> Vec<f32> {
    let at = bytes
        .windows(4)
        .position(|w| w == b"data")
        .expect("a chunk of data");
    bytes[at + 8..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect()
}

/// Silence, a tone, noise and a hum that rises and falls have no
/// voice: the detector gives no interval of any, so a model of
/// speech is asked nothing of them.
#[test]
fn sound_without_a_voice_has_no_interval() {
    let seconds = 12;
    let n = RATE as usize * seconds;
    let at = |i: usize| i as f32 / RATE as f32;
    let silence = vec![0.0f32; n];
    let tone: Vec<f32> = (0..n)
        .map(|i| 0.3 * (at(i) * 440.0 * std::f32::consts::TAU).sin())
        .collect();
    // the numbers of a generator that is the same in every run
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let noise: Vec<f32> = (0..n)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.2
        })
        .collect();
    let hum: Vec<f32> = (0..n)
        .map(|i| {
            let loud = 0.2 + 0.1 * (at(i) * 0.5 * std::f32::consts::TAU).sin();
            loud * (at(i) * 60.0 * std::f32::consts::TAU).sin()
        })
        .collect();
    let mut voice = Voice::open(0).unwrap();
    for (name, samples) in [
        ("silence", &silence),
        ("a tone", &tone),
        ("noise", &noise),
        ("a hum", &hum),
    ] {
        assert_eq!(voice.heard(samples).unwrap(), [], "{name}");
    }
    assert_eq!(voice.heard(&[]).unwrap(), []);
    // and one sample alone is not refused
    assert_eq!(voice.heard(&[0.0]).unwrap(), []);
}

/// A passage that has no letter and no digit is no words, as the
/// full stops a model writes for sound in which nobody speaks, and
/// neither is a note between brackets or parentheses.
#[test]
fn a_passage_without_a_letter_is_no_words() {
    for text in [
        "",
        ".",
        ". . .",
        "...",
        "…",
        "¶¶ ¶¶",
        "?!",
        "[BLANK_AUDIO]",
        "(music)",
    ] {
        assert!(!spoken(text), "{text:?}");
    }
    for text in ["Viu?", "Dá oi pro peixe?", "42", "é", "(one) and [two]"] {
        assert!(spoken(text), "{text:?}");
    }
}

/// `AILDB_TEST_SPEECH` is a WAV file of 16 kHz, one channel and 16
/// bits in which someone speaks: the detector gives intervals of it,
/// in their order and within the recording, and the same after
/// samples that had none.
#[test]
#[ignore = "needs AILDB_TEST_SPEECH"]
fn a_voice_is_heard_in_a_recording() {
    let Ok(speech) = std::env::var("AILDB_TEST_SPEECH") else {
        return;
    };
    let samples = wav(&std::fs::read(speech).unwrap());
    let length_ms = samples.len() as u64 * 1000 / u64::from(RATE);
    let mut voice = Voice::open(0).unwrap();
    let heard = voice.heard(&samples).unwrap();
    println!("{heard:?} of {length_ms}");
    assert!(!heard.is_empty());
    let mut before = 0;
    for (start, end) in &heard {
        assert!(*start >= before && end > start, "{heard:?}");
        assert!(*end <= length_ms + 1000, "{heard:?}");
        before = *end;
    }
    assert_eq!(voice.heard(&vec![0.0; RATE as usize * 3]).unwrap(), []);
    assert_eq!(voice.heard(&samples).unwrap(), heard);
}
