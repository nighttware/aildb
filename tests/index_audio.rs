//! The sound of a recording: its format by its name and its first
//! bytes, its samples at 16 kHz and one channel in parts, on the
//! time of its playing, and what a file that is cut or is of a codec
//! that is not read gives.

use std::path::{Path, PathBuf};

use aildb::index::audio::{self, Sound, Track};
use aildb::transcribe::RATE;

/// A recording of `tests/media`, which `tools/media-fixtures.sh`
/// wrote.
fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

/// A WAV file of 16 bits: `rate` samples a second and `channels`
/// channels, each sample what `at` gives for its time in seconds and
/// its channel.
fn wav(rate: u32, channels: u16, seconds: f32, at: impl Fn(f32, u16) -> f32) -> Vec<u8> {
    let frames = (seconds * rate as f32) as u32;
    let bytes = frames * u32::from(channels) * 2;
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(channels) * 2).to_le_bytes());
    out.extend((channels * 2).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for i in 0..frames {
        for c in 0..channels {
            let v = at(i as f32 / rate as f32, c).clamp(-1.0, 1.0);
            out.extend(((v * 32767.0) as i16).to_le_bytes());
        }
    }
    out
}

fn tone(hz: f32, t: f32) -> f32 {
    0.5 * (std::f32::consts::TAU * hz * t).sin()
}

/// Every sample of a file, read in parts of `part` samples at
/// least, and the sound it was read from.
fn all(file: &Path, format: &str, part: usize) -> (Vec<f32>, Sound) {
    let mut sound = Sound::open(file, format).unwrap();
    let mut out = Vec::new();
    loop {
        let before = out.len();
        let more = sound.read(part, &mut out);
        if !more {
            break;
        }
        assert!(out.len() >= before + part, "a part of fewer samples");
    }
    // nothing more comes once it has ended
    let length = out.len();
    assert!(!sound.read(part, &mut out));
    assert_eq!(out.len(), length);
    (out, sound)
}

/// The root of the mean square of samples.
fn loud(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// How often a second the samples change their sign, halved: the
/// pitch of a tone.
fn pitch(samples: &[f32]) -> f32 {
    let changes = samples
        .windows(2)
        .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
        .count();
    changes as f32 * RATE as f32 / (2.0 * samples.len() as f32)
}

/// The format of a file is what its name ends as, where its bytes
/// begin as that container: a name alone, or bytes alone, say none.
#[test]
fn the_format_by_the_name_and_the_first_bytes() {
    let riff = b"RIFF\x24\x00\x00\x00WAVE";
    let boxed = b"\x00\x00\x00\x20ftypisom";
    let matroska = b"\x1a\x45\xdf\xa3\x01\x00\x00\x00\x00\x00\x00\x1f";
    let said = [
        ("a.wav", &riff[..], Some("wav")),
        ("A.WAV", riff, Some("wav")),
        ("a.wav", b"RIFF\x24\x00\x00\x00AVI ", None),
        (
            "a.mp3",
            b"ID3\x04\x00\x00\x00\x00\x00\x00\x00\x00",
            Some("mp3"),
        ),
        (
            "a.mp3",
            b"\xff\xfb\x90\x64\x00\x00\x00\x00\x00\x00\x00\x00",
            Some("mp3"),
        ),
        ("a.mp3", b"\xff\x1b\x90\x64", None),
        ("a.flac", b"fLaC\x00\x00\x00\x22", Some("flac")),
        ("a.m4a", boxed, Some("m4a")),
        ("a.mp4", boxed, Some("mp4")),
        ("a.m4v", boxed, Some("mp4")),
        (
            "a.mov",
            b"\x00\x00\x00\x08wide\x00\x00\x00\x00",
            Some("mov"),
        ),
        ("a.ogg", b"OggS\x00\x02\x00\x00", Some("ogg")),
        ("a.oga", b"OggS\x00\x02\x00\x00", Some("ogg")),
        ("a.mkv", matroska, Some("mkv")),
        ("a.webm", matroska, Some("webm")),
        ("a.webm", boxed, None),
        ("a.txt", riff, None),
        ("a.wav", b"words", None),
        ("a.wav", b"", None),
    ];
    for (path, first, format) in said {
        assert_eq!(audio::format(path, first), format, "{path}");
        assert_eq!(audio::named(path), path != "a.txt", "{path}");
    }
    for format in audio::RECORDINGS {
        assert!(aildb::index::extract::MEDIA.contains(&format));
    }
}

/// A WAV file of two channels at 44.1 kHz is given as one channel at
/// 16 kHz, in parts: as many samples as its length, a tone at its
/// pitch and its loudness where it is, and silence where it is not.
#[test]
fn a_recording_as_samples_of_one_channel_at_16_khz() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.wav");
    // silence, then 440 Hz on both channels from 1 s to 2 s
    let bytes = wav(44_100, 2, 3.0, |t, _| match (1.0..2.0).contains(&t) {
        true => tone(440.0, t),
        false => 0.0,
    });
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(audio::format("a.wav", &bytes[..12]), Some("wav"));
    let (samples, sound) = all(&file, "wav", 4000);
    assert_eq!(samples.len(), 3 * RATE as usize);
    assert_eq!(
        sound.tracks(),
        [Track {
            kind: "audio",
            codec: "pcm_s16le".to_string(),
            read: true,
        }]
    );
    assert_eq!((sound.unread(), sound.cut()), (0, None));
    let second = |n: usize| &samples[n * RATE as usize..(n + 1) * RATE as usize];
    assert!(loud(&second(0)[..15_000]) < 0.001);
    assert!(loud(&second(2)[1000..]) < 0.001);
    // a sine of the amplitude 0.5 has the root of the mean square
    // 0.354
    let heard = &second(1)[1000..15_000];
    assert!((loud(heard) - 0.3536).abs() < 0.005, "{}", loud(heard));
    assert!((pitch(heard) - 440.0).abs() < 2.0, "{}", pitch(heard));
    // the parts are the same samples whatever their length
    assert_eq!(all(&file, "wav", 1).0, samples);
    assert_eq!(all(&file, "wav", 1 << 20).0, samples);
}

/// What 16 kHz cannot carry is taken out before it is sampled: a
/// tone of 12 kHz at 48 kHz is silence, where it would be heard as
/// one of 4 kHz. Two channels that are each other's opposite are
/// silence too, as their mean is, and a file at 16 kHz already and
/// one at 8 kHz keep their tone.
#[test]
fn the_rate_and_the_channels_are_changed_soundly() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, bytes: Vec<u8>| {
        let file = dir.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        file
    };
    let high = write("high.wav", wav(48_000, 1, 1.0, |t, _| tone(12_000.0, t)));
    let (samples, _) = all(&high, "wav", 4000);
    assert_eq!(samples.len(), RATE as usize);
    assert!(loud(&samples) < 0.005, "{}", loud(&samples));

    let low = write("low.wav", wav(48_000, 1, 1.0, |t, _| tone(1000.0, t)));
    let (samples, _) = all(&low, "wav", 4000);
    let middle = &samples[2000..14_000];
    assert!((loud(middle) - 0.3536).abs() < 0.005, "{}", loud(middle));
    assert!((pitch(middle) - 1000.0).abs() < 2.0);

    let opposite = write(
        "opposite.wav",
        wav(44_100, 2, 1.0, |t, c| match c {
            0 => tone(440.0, t),
            _ => -tone(440.0, t),
        }),
    );
    assert!(loud(&all(&opposite, "wav", 4000).0) < 0.001);

    for rate in [16_000, 8000] {
        let same = write("same.wav", wav(rate, 1, 1.0, |t, _| tone(500.0, t)));
        let (samples, _) = all(&same, "wav", 4000);
        assert_eq!(samples.len(), RATE as usize, "{rate}");
        let middle = &samples[2000..14_000];
        assert!((loud(middle) - 0.3536).abs() < 0.005, "{rate}");
        assert!((pitch(middle) - 500.0).abs() < 2.0, "{rate}");
    }
}

/// The recordings of `tests/media` in each container and codec: four
/// seconds, in which the tone of 300 Hz is heard from 1 s and the
/// one of 700 Hz from 1.5 s to 2 s, at the time they have in the
/// file to within a twentieth of a second.
#[test]
fn each_container_and_codec_on_its_time() {
    for (name, format, codec) in [
        ("words.mp3", "mp3", "mp3"),
        ("words.flac", "flac", "flac"),
        ("words.m4a", "m4a", "aac"),
        ("words.ogg", "ogg", "vorbis"),
    ] {
        let file = kept(name);
        let first = std::fs::read(&file).unwrap();
        assert_eq!(audio::format(name, &first[..12]), Some(format), "{name}");
        let (samples, sound) = all(&file, format, 8000);
        assert_eq!(sound.tracks()[0].codec, codec, "{name}");
        assert_eq!((sound.unread(), sound.cut()), (0, None), "{name}");
        let seconds = samples.len() as f32 / RATE as f32;
        assert!((seconds - 4.0).abs() < 0.12, "{name}: {seconds} s");
        let span = |from_ms: usize, to_ms: usize| &samples[from_ms * 16..to_ms * 16];
        assert!(loud(span(0, 900)) < 0.02, "{name}");
        assert!(loud(span(2100, 3900)) < 0.02, "{name}");
        let (first, second) = (span(1060, 1440), span(1560, 1940));
        assert!(loud(first) > 0.3 && loud(second) > 0.3, "{name}");
        assert!(
            (pitch(first) - 300.0).abs() < 5.0,
            "{name}: {}",
            pitch(first)
        );
        assert!(
            (pitch(second) - 700.0).abs() < 5.0,
            "{name}: {}",
            pitch(second)
        );
    }
}

/// With the engine of speech of the tests, the words of those
/// recordings are heard at their time.
#[cfg(feature = "fake-embedder")]
#[test]
fn the_words_of_each_recording() {
    use aildb::transcribe::{self, Options};
    let mut engine = transcribe::open("fake-speech:", &Options::default()).unwrap();
    for (name, format) in [
        ("words.mp3", "mp3"),
        ("words.flac", "flac"),
        ("words.m4a", "m4a"),
        ("words.ogg", "ogg"),
    ] {
        let (samples, _) = all(&kept(name), format, 8000);
        let heard = engine.transcribe(&samples).unwrap();
        assert_eq!(heard.len(), 1, "{name}: {heard:?}");
        assert_eq!(heard[0].text, "lantern signal.", "{name}");
        // a tenth of a second is what that engine hears in
        assert!(heard[0].start_ms.abs_diff(1000) <= 100, "{name}: {heard:?}");
        assert!(heard[0].end_ms.abs_diff(2000) <= 100, "{name}: {heard:?}");
    }
}

/// A track of Opus is listed and not read, and the file is said to
/// have no sound that is: nothing of it is given. A file that is
/// not there, one of no container and one with no byte are said so.
#[test]
fn what_has_no_sound_that_is_read() {
    let why = |file: &Path, format: &str| match Sound::open(file, format) {
        Ok(_) => panic!("{} was opened", file.display()),
        Err(why) => why,
    };
    assert_eq!(
        why(&kept("opus.ogg"), "ogg"),
        "its sound is of a codec that is not read: opus"
    );
    let dir = tempfile::tempdir().unwrap();
    let missing = why(&dir.path().join("none.wav"), "wav");
    assert!(missing.starts_with("it cannot be opened: "), "{missing}");
    for (name, bytes) in [
        ("empty.wav", &b""[..]),
        (
            "words.mp3",
            b"ID3 and then words that are no recording at all, of any kind",
        ),
        (
            "words.flac",
            b"fLaC and then words that are no recording at all",
        ),
    ] {
        let file = dir.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        let format = name.rsplit('.').next().unwrap();
        let said = why(&file, format);
        assert!(
            said.starts_with(&format!("it cannot be read as a file of {format}: ")),
            "{name}: {said}"
        );
    }
}

/// A recording that is cut gives what it has: the samples up to
/// where it ends, on their time, and no failure.
#[test]
fn a_recording_that_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    for (name, format) in [("words.mp3", "mp3"), ("words.flac", "flac")] {
        let whole = std::fs::read(kept(name)).unwrap();
        let file = dir.path().join(name);
        std::fs::write(&file, &whole[..whole.len() * 3 / 5]).unwrap();
        let mut sound = Sound::open(&file, format).unwrap();
        let mut samples = Vec::new();
        while sound.read(8000, &mut samples) {}
        let seconds = samples.len() as f32 / RATE as f32;
        assert!(seconds > 1.0 && seconds < 3.9, "{name}: {seconds} s");
        // what is before the cut is as it was
        let first = &samples[1060 * 16..1440 * 16];
        assert!((pitch(first) - 300.0).abs() < 5.0, "{name}");
    }
    // the recording of Ogg is three pages, and one that is cut
    // within them cannot be opened: it is said so
    let whole = std::fs::read(kept("words.ogg")).unwrap();
    let file = dir.path().join("words.ogg");
    std::fs::write(&file, &whole[..whole.len() * 3 / 5]).unwrap();
    match Sound::open(&file, "ogg") {
        Ok(_) => panic!("an Ogg file that is cut in its head was opened"),
        Err(why) => assert_eq!(
            why,
            "it cannot be read as a file of ogg: unexpected end of file"
        ),
    }
    // a WAV file whose head says more samples than it has
    let bytes = wav(16_000, 1, 2.0, |t, _| tone(400.0, t));
    let file = dir.path().join("cut.wav");
    std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    let mut sound = Sound::open(&file, "wav").unwrap();
    let mut samples = Vec::new();
    while sound.read(8000, &mut samples) {}
    assert!(
        samples.len().abs_diff(RATE as usize) <= 32,
        "{}",
        samples.len()
    );
}
