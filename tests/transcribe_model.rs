//! The engine of speech with a model file of whisper.cpp, and what
//! the executable that is distributed says without the engine of the
//! tests. It is compiled with the engine alone (the feature
//! `whisper`).
#![cfg(feature = "whisper")]

use aildb::error::Error;
use aildb::transcribe::{self, Options, RATE};

/// The samples of a WAV file of 16 kHz, one channel and 16 bits, as
/// `ffmpeg -ar 16000 -ac 1 -c:a pcm_s16le` writes one: what follows
/// the chunk `data`.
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

/// A model file that is not there is an error of the file, and a
/// file that is no model is one of the engine: neither ends the
/// process.
#[test]
fn a_file_that_is_no_model() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("none.bin");
    let Err(e) = transcribe::open(missing.to_str().unwrap(), &Options::default()) else {
        panic!("a model that is not there was loaded");
    };
    assert!(matches!(e, Error::Io { .. }), "{e:?}");
    let file = dir.path().join("words.bin");
    std::fs::write(&file, b"this is no model of whisper.cpp").unwrap();
    let Err(e) = transcribe::open(file.to_str().unwrap(), &Options::default()) else {
        panic!("a file that is no model was loaded");
    };
    assert!(matches!(e, Error::Embedding(_)), "{e:?}");
    assert!(e.to_string().contains("words.bin"), "{e}");
}

/// The executable that is distributed has not the engine of the
/// tests: its name is taken for a file.
#[cfg(not(feature = "fake-embedder"))]
#[test]
fn the_engine_of_the_tests_is_not_built_in() {
    assert!(transcribe::open("fake-speech:", &Options::default()).is_err());
}

/// `AILDB_TEST_SPEECH_MODEL` is a model file of whisper.cpp and
/// `AILDB_TEST_SPEECH` a WAV file of 16 kHz, one channel and 16 bits
/// in which someone speaks: the passages have words, their times are
/// in their order and within the recording, and silence gives none.
#[test]
#[ignore = "needs AILDB_TEST_SPEECH_MODEL and AILDB_TEST_SPEECH"]
fn speech_is_transcribed_with_its_times() {
    let (Ok(model), Ok(speech)) = (
        std::env::var("AILDB_TEST_SPEECH_MODEL"),
        std::env::var("AILDB_TEST_SPEECH"),
    ) else {
        return;
    };
    let samples = wav(&std::fs::read(speech).unwrap());
    let length_ms = samples.len() as u64 * 1000 / u64::from(RATE);
    let mut engine = transcribe::open(&model, &Options::default()).unwrap();
    let heard = engine.transcribe(&samples).unwrap();
    assert!(!heard.is_empty());
    let mut before = 0;
    for passage in &heard {
        println!("{} {} {}", passage.start_ms, passage.end_ms, passage.text);
        assert!(passage.text.chars().any(char::is_alphabetic), "{passage:?}");
        assert!(passage.start_ms >= before && passage.end_ms >= passage.start_ms);
        // the last passage may be said to end a little after the
        // samples do
        assert!(passage.end_ms <= length_ms + 1000, "{passage:?}");
        before = passage.start_ms;
    }
    // the same samples again give the same passages
    assert_eq!(engine.transcribe(&samples).unwrap(), heard);
    let silence = vec![0.0f32; RATE as usize * 3];
    assert_eq!(engine.transcribe(&silence).unwrap(), []);
    // a tone has no voice, and the model is asked nothing of it
    let tone: Vec<f32> = (0..RATE as usize * 5)
        .map(|i| 0.3 * (i as f32 / RATE as f32 * 440.0 * std::f32::consts::TAU).sin())
        .collect();
    assert_eq!(engine.transcribe(&tone).unwrap(), []);
    assert_eq!(engine.transcribe(&[]).unwrap(), []);
}
