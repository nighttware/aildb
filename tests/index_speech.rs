//! What is said in the recordings of a directory: the records of a
//! recording, each with the interval it is said in, in an index
//! that has a model of speech, and no record, counted, in one that
//! has none; a recording of more than a part; one that is not read;
//! both ways of keeping; a run that is told to end; and the same
//! source from the library, the command and the MCP server. The
//! engines are those of the tests, in which a tone is a word, so
//! the file is compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aildb::index::chunk::Limits;
use aildb::index::speech::{Cutter, PAUSE_MS};
use aildb::index::state::Config;
use aildb::index::{Options, Original, Summary, Texts, original, run, source};
use aildb::search::{Query, search};
use aildb::store::Index;
use aildb::transcribe::Segment;
use aildb::transcribe::fake::WORDS;
use common::aildb_env;
use serde_json::{Value as Json, json};

const RATE: usize = 16_000;

/// The number of a word of the engine of speech of the tests, whose
/// tone is a hundred times one more.
fn word(name: &str) -> usize {
    WORDS.iter().position(|w| *w == name).unwrap()
}

/// A WAV file of 16 kHz and one channel, `seconds` long, in which
/// each of `said` is heard: from a time in milliseconds, words that
/// follow one another, each for `each` milliseconds.
fn recording(seconds: usize, said: &[(usize, &[&str], usize)]) -> Vec<u8> {
    let mut samples = vec![0i16; seconds * RATE];
    for (from, words, each) in said {
        for (n, name) in words.iter().enumerate() {
            let hz = (word(name) + 1) as f32 * 100.0;
            let first = (from + n * each) * RATE / 1000;
            let tone = samples.iter_mut().enumerate().skip(first);
            for (i, sample) in tone.take(each * RATE / 1000) {
                let t = i as f32 / RATE as f32;
                *sample = (0.5 * (std::f32::consts::TAU * hz * t).sin() * 32767.0) as i16;
            }
        }
    }
    let bytes = (samples.len() * 2) as u32;
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for s in samples {
        out.extend(s.to_le_bytes());
    }
    out
}

fn options(speech: Option<&str>) -> Options {
    Options {
        model: Some("fake:64".into()),
        speech_model: speech.map(str::to_string),
        ..Default::default()
    }
}

fn again(dir: &Path) -> Summary {
    run(dir, &Options::default(), &mut |_| {}).unwrap()
}

/// The records of the index: the name of each, the source it has as
/// JSON, and its data if the index keeps it.
fn records(dir: &Path) -> Vec<(String, Json, Option<String>)> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        let data = index.data(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                let r = records.get(i).unwrap();
                let text = data
                    .as_ref()
                    .map(|d| String::from_utf8(d.get(i).unwrap().to_vec()).unwrap());
                out.push((r.name.to_string(), source::of(&r).unwrap().json(), text));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn names(dir: &Path) -> Vec<String> {
    records(dir).into_iter().map(|r| r.0).collect()
}

/// The name of the record nearest to the words.
fn nearest(dir: &Path, words: &str) -> String {
    let mut texts = Texts::open(dir, &Default::default()).unwrap();
    let vector = texts.query(words).unwrap();
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let hits = search(
        &index,
        &Query {
            vector: &vector,
            limit: 1,
            filters: &[],
            integers: false,
            probes: None,
            recall: None,
            threads: 0,
        },
    )
    .unwrap();
    let s = &index.segments()[hits[0].segment];
    let records = index.records(s).unwrap();
    records
        .get(hits[0].record as usize)
        .unwrap()
        .name
        .to_string()
}

/// A talk of twenty seconds: two passages from 5 s that follow one
/// another, and one from 12 s, after a silence that ends a chunk.
fn talk() -> Vec<u8> {
    recording(
        20,
        &[
            (5000, &["river", "copper"], 500),
            (6500, &["lantern"], 500),
            (12_000, &["harbour", "winter", "orchard"], 400),
        ],
    )
}

/// The passages that follow one another are one record, with the
/// interval they are said in, in milliseconds of the playing, and
/// what was said as its data; a silence begins another. The bytes
/// of the recording are kept with them, and the other files of the
/// directory are as they would be without it.
#[test]
fn what_is_said_in_a_recording_with_its_interval() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("talks")).unwrap();
    std::fs::write(dir.join("talks/first.wav"), talk()).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();

    let done = run(&dir, &options(Some("fake-speech:")), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.embedded), (2, 3, 3));
    assert_eq!((done.added, done.passed_over, done.originals), (2, 0, 2));
    assert_eq!((done.speech_skipped, done.transcribed_ms), (0, 20_000));
    assert_eq!(
        records(&dir),
        [
            (
                "notes.txt:1-1".to_string(),
                json!({"path": "notes.txt", "format": "text", "lines": [1, 1]}),
                Some("a giraffe is tall\n".to_string()),
            ),
            (
                "talks/first.wav:speech:12000-13200".to_string(),
                json!({"path": "talks/first.wav", "format": "wav", "modality": "speech",
                    "start_ms": 12_000, "end_ms": 13_200}),
                Some("harbour winter orchard.".to_string()),
            ),
            (
                "talks/first.wav:speech:5000-7000".to_string(),
                json!({"path": "talks/first.wav", "format": "wav", "modality": "speech",
                    "start_ms": 5000, "end_ms": 7000}),
                Some("river copper. lantern.".to_string()),
            ),
        ]
    );
    assert_eq!(
        nearest(&dir, "winter"),
        "talks/first.wav:speech:12000-13200"
    );
    assert_eq!(
        nearest(&dir, "a copper lantern"),
        "talks/first.wav:speech:5000-7000"
    );
    assert_eq!(nearest(&dir, "giraffe"), "notes.txt:1-1");
    let index = Index::open(&dir.join(".aildb")).unwrap();
    assert_eq!(
        original(&index, "talks/first.wav")
            .unwrap()
            .bytes()
            .unwrap()
            .unwrap(),
        &talk()[..]
    );
    let config = Config::decode(&index.root().sections["config"]).unwrap();
    assert!(config.speech() && !config.images());
    assert_eq!(config.speech_model, "fake-speech:");

    // a run that finds nothing changed hears nothing
    let same = again(&dir);
    assert_eq!(
        (same.unchanged, same.embedded, same.transcribed_ms),
        (2, 0, 0)
    );
    assert_eq!((same.files, same.records), (2, 3));

    // the recording written again with other words: its records
    // are those of what is said now
    std::fs::write(
        dir.join("talks/first.wav"),
        recording(4, &[(1000, &["marble"], 500)]),
    )
    .unwrap();
    let changed = again(&dir);
    assert_eq!(
        (changed.changed, changed.unchanged, changed.embedded),
        (1, 1, 1)
    );
    assert_eq!(
        names(&dir),
        ["notes.txt:1-1", "talks/first.wav:speech:1000-1500"]
    );
    // and gone
    std::fs::remove_file(dir.join("talks/first.wav")).unwrap();
    let gone = again(&dir);
    assert_eq!((gone.removed, gone.records, gone.originals), (1, 1, 1));
}

/// An index without a model of speech has no record of a recording
/// and counts it. The run that names one hears the recordings and
/// reads no other file again; the run that names another model
/// hears them again, and the one that names none takes their
/// records out. The index is not made anew for any of them.
#[test]
fn the_model_of_speech_is_of_the_recordings_alone() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("talk.wav"), talk()).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    // a text that has the name of a recording is a text
    std::fs::write(dir.join("words.mp3"), b"zebra stripes\n").unwrap();

    let without = run(&dir, &options(None), &mut |_| {}).unwrap();
    assert_eq!((without.files, without.records), (3, 2));
    assert_eq!((without.speech_skipped, without.passed_over), (1, 1));
    assert_eq!((without.originals, without.transcribed_ms), (2, 0));
    assert_eq!(names(&dir), ["notes.txt:1-1", "words.mp3:1-1"]);
    let same = again(&dir);
    assert_eq!((same.unchanged, same.speech_skipped), (3, 1));
    assert_eq!(same.passed_over, 1);

    let with = |model: &str| {
        let options = Options {
            speech_model: Some(model.into()),
            ..Default::default()
        };
        run(&dir, &options, &mut |_| {}).unwrap()
    };
    let heard = with("fake-speech:");
    assert!(!heard.rebuilt);
    assert_eq!((heard.changed, heard.unchanged, heard.embedded), (1, 2, 2));
    assert_eq!((heard.records, heard.speech_skipped), (4, 0));
    assert_eq!((heard.originals, heard.transcribed_ms), (3, 20_000));
    // the model is the index's from there on
    let same = again(&dir);
    assert_eq!((same.unchanged, same.records, same.embedded), (3, 4, 0));

    // another model, which the engine of the tests is by its name
    let other = with("fake-speech:other");
    assert!(!other.rebuilt);
    assert_eq!((other.changed, other.unchanged, other.embedded), (1, 2, 2));
    assert_eq!(other.records, 4);

    let none = with("");
    assert!(!none.rebuilt);
    assert_eq!((none.changed, none.records, none.speech_skipped), (1, 2, 1));
    assert_eq!((none.originals, none.embedded), (2, 0));
    assert_eq!(names(&dir), ["notes.txt:1-1", "words.mp3:1-1"]);
}

/// A recording of more than the sound that is heard at a time: the
/// words that are said across the end of a part are heard once and
/// whole, each at its time, and the run says how far it is while it
/// hears.
#[test]
fn a_recording_of_more_than_a_part() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("long.wav"),
        recording(
            150,
            &[
                (10_000, &["river"], 500),
                // across the first minute
                (59_300, &["copper", "lantern", "harbour"], 500),
                // and across what the second part ends at
                (118_900, &["winter", "orchard"], 600),
                (140_000, &["signal"], 500),
            ],
        ),
    )
    .unwrap();
    let mut said = Vec::new();
    let done = run(&dir, &options(Some("fake-speech:")), &mut |p| {
        said.push(p.transcribed_ms)
    })
    .unwrap();
    assert_eq!((done.records, done.transcribed_ms), (4, 150_000));
    let texts: Vec<(String, Option<String>)> =
        records(&dir).into_iter().map(|r| (r.0, r.2)).collect();
    assert_eq!(
        texts,
        [
            (
                "long.wav:speech:10000-10500".to_string(),
                Some("river.".to_string())
            ),
            (
                "long.wav:speech:118900-120100".to_string(),
                Some("winter orchard.".to_string())
            ),
            (
                "long.wav:speech:140000-140500".to_string(),
                Some("signal.".to_string())
            ),
            (
                "long.wav:speech:59300-60800".to_string(),
                Some("copper lantern harbour.".to_string())
            ),
        ]
    );
    // it went on, part by part, to the end
    assert!(said.windows(2).all(|pair| pair[0] <= pair[1]), "{said:?}");
    let steps: std::collections::BTreeSet<u64> = said.iter().copied().collect();
    assert!(steps.len() >= 3, "{said:?}");
    assert_eq!(said.last(), Some(&150_000));
}

/// A recording that cannot be read, one of a codec that is not read
/// and one in which nothing is said have no record, the first two
/// with why, and the run goes on with the others.
#[test]
fn a_recording_that_is_not_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media");
    std::fs::copy(kept.join("opus.ogg"), dir.join("opus.ogg")).unwrap();
    std::fs::copy(kept.join("words.mp3"), dir.join("words.mp3")).unwrap();
    std::fs::write(
        dir.join("broken.flac"),
        b"fLaC and then nothing of a recording",
    )
    .unwrap();
    std::fs::write(dir.join("silent.wav"), recording(3, &[])).unwrap();

    let done = run(&dir, &options(Some("fake-speech:")), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.passed_over), (4, 1, 3));
    assert_eq!(done.originals, 1);
    let skipped: Vec<(&str, &str)> = done
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.reason.as_str()))
        .collect();
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    assert_eq!(skipped[0].0, "broken.flac");
    assert!(
        skipped[0]
            .1
            .starts_with("it cannot be read as a file of flac: "),
        "{skipped:?}"
    );
    assert_eq!(
        skipped[1],
        ("opus.ogg", "its sound is of a codec that is not read: opus")
    );
    let found = records(&dir);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].2.as_deref(), Some("lantern signal."));
    assert_eq!(found[0].1["format"], "mp3");
    // the tones are from 1 s to 2 s, to the tenth of a second that
    // the engine hears in
    let (start, end) = (
        found[0].1["start_ms"].as_u64().unwrap(),
        found[0].1["end_ms"].as_u64().unwrap(),
    );
    assert!(
        start.abs_diff(1000) <= 100 && end.abs_diff(2000) <= 100,
        "{found:?}"
    );
    // the next run says them still, and reads none again
    let same = again(&dir);
    assert_eq!(
        (same.unchanged, same.skipped.len(), same.passed_over),
        (4, 2, 3)
    );
}

/// An index that keeps nothing has neither what was said nor the
/// bytes of the recording, and its records have their intervals.
#[test]
fn an_index_that_keeps_nothing() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("talk.wav"), talk()).unwrap();
    let options = Options {
        store: Some(false),
        ..options(Some("fake-speech:"))
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.records, done.originals), (2, 0));
    let found = records(&dir);
    assert_eq!(found[0].0, "talk.wav:speech:12000-13200");
    assert!(found.iter().all(|r| r.2.is_none()));
    assert_eq!(nearest(&dir, "orchard"), "talk.wav:speech:12000-13200");
    let index = Index::open(&dir.join(".aildb")).unwrap();
    assert!(matches!(
        original(&index, "talk.wav").unwrap(),
        Original::NotKept(_)
    ));
}

/// A run that is told to end while it hears a recording leaves the
/// index without a record of it, and with those it had published;
/// the next run hears the recording from its beginning.
#[test]
fn a_run_that_is_told_to_end_while_it_hears() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    std::fs::write(
        dir.join("long.wav"),
        recording(
            130,
            &[(10_000, &["river"], 500), (100_000, &["copper"], 500)],
        ),
    )
    .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let options = Options {
        stop: Some(stop.clone()),
        ..options(Some("fake-speech:"))
    };
    let ended = run(&dir, &options, &mut |p| {
        // after its first part
        if p.transcribed_ms > 0 {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(ended.stopped);
    assert_eq!((ended.files, ended.records), (1, 1));
    assert_eq!(names(&dir), ["a.txt:1-1"]);

    let done = again(&dir);
    assert!(!done.stopped);
    assert_eq!(
        (done.added, done.unchanged, done.transcribed_ms),
        (1, 1, 130_000)
    );
    assert_eq!(
        names(&dir),
        [
            "a.txt:1-1",
            "long.wav:speech:10000-10500",
            "long.wav:speech:100000-100500"
        ]
    );
}

/// The passages of a recording as chunks: one that follows another
/// is of its chunk until the chunk would be longer than its bytes,
/// a silence ends one, and a passage of more bytes than a chunk has
/// is cut between its words, each piece with its part of the time.
#[test]
fn the_passages_as_chunks() {
    let passage = |start_ms: u64, end_ms: u64, text: &str| Segment {
        start_ms,
        end_ms,
        text: text.to_string(),
    };
    let cut = |bytes: usize, passages: &[Segment]| {
        let mut cutter = Cutter::new(Limits { lines: 1, bytes });
        let mut out = Vec::new();
        for p in passages {
            cutter.push(p, &mut out);
        }
        cutter.end(&mut out);
        out
    };
    let said = [
        passage(0, 1000, " One two three. "),
        passage(1200, 2000, "Four five."),
        // nothing but blanks is no passage
        passage(2000, 2100, "  "),
        passage(2100, 3000, "Six seven eight nine."),
        // after a silence
        passage(3000 + PAUSE_MS, 6000, "Ten."),
    ];
    assert_eq!(
        cut(1000, &said),
        [
            passage(0, 3000, "One two three. Four five. Six seven eight nine."),
            passage(3000 + PAUSE_MS, 6000, "Ten."),
        ]
    );
    assert_eq!(
        cut(26, &said),
        [
            passage(0, 2000, "One two three. Four five."),
            passage(2100, 3000, "Six seven eight nine."),
            passage(3000 + PAUSE_MS, 6000, "Ten."),
        ]
    );
    // a passage of 40 bytes in chunks of 16: its time by its bytes
    let long = [passage(
        1000,
        5000,
        "alpha beta gamma delta epsilon zeta eta",
    )];
    let pieces = cut(16, &long);
    let texts: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["alpha beta gamma", "delta epsilon", "zeta eta"]);
    assert_eq!((pieces[0].start_ms, pieces[2].end_ms), (1000, 5000));
    assert!(pieces.windows(2).all(|p| p[0].end_ms == p[1].start_ms));
    assert!(pieces.iter().all(|p| p.end_ms > p.start_ms));
    // and a word of more bytes than a chunk, between two characters
    let word = [passage(0, 900, "çççççççç")];
    let texts: Vec<String> = cut(5, &word).into_iter().map(|p| p.text).collect();
    assert_eq!(texts, ["çç", "çç", "çç", "çç"]);
    assert!(cut(64, &[]).is_empty());
}

/// The configuration of an index that has a model of speech is one
/// that an aildb which knows none refuses, by its version, and one
/// without it is as it was.
#[test]
fn the_configuration_names_the_model_of_speech() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    let section = |dir: &Path| -> Json {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        serde_json::from_slice(&index.root().sections["config"]).unwrap()
    };
    run(&dir, &options(None), &mut |_| {}).unwrap();
    let plain = section(&dir);
    assert_eq!(plain["version"], 1);
    assert!(plain.get("speech_model").is_none());

    let with = Options {
        speech_model: Some("fake-speech:".into()),
        ..Default::default()
    };
    let done = run(&dir, &with, &mut |_| {}).unwrap();
    assert!(!done.rebuilt);
    assert_eq!((done.unchanged, done.embedded), (1, 0));
    let named = section(&dir);
    assert_eq!(named["version"], 4);
    assert_eq!(named["speech_model"], "fake-speech:");
    assert_eq!(named["speech_sha256"], "fake-speech:");

    // a model file that is not there is said, and nothing is written
    let missing = Options {
        speech_model: Some(top.path().join("none.bin").to_str().unwrap().into()),
        ..Default::default()
    };
    let why = run(&dir, &missing, &mut |_| {}).unwrap_err().to_string();
    assert!(why.contains("cannot read the model of speech"), "{why}");
    assert_eq!(section(&dir), named);
}

/// The first result of the tool `search` of `aildb mcp -d DIR` for
/// a query.
fn asked(top: &Path, dir: &Path, query: &str) -> (Json, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args(["mcp", "--stale", "-d"])
        .arg(dir)
        .env_remove("AILDB_DEVICE")
        .env("GIT_CEILING_DIRECTORIES", top)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    for l in [
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "search", "arguments": {"query": query, "limit": 1}}}),
    ] {
        writeln!(to, "{l}").unwrap();
    }
    drop(to);
    let done = child.wait_with_output().unwrap();
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&done.stderr), "");
    let out = String::from_utf8(done.stdout).unwrap();
    let answer: Json = serde_json::from_str(out.lines().nth(1).unwrap()).unwrap();
    let r = &answer["result"];
    assert_eq!(r["isError"], false, "{answer}");
    (
        r["structuredContent"]["results"][0].clone(),
        r["content"][0]["text"].as_str().unwrap().to_string(),
    )
}

/// The command hears the recordings of a directory with
/// `--speech-model`, and its line counts them; the command and the
/// MCP server give of a result the source that the library does.
#[test]
fn the_same_source_from_the_library_the_command_and_the_server() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("talk.wav"), talk()).unwrap();
    let aildb = |args: &[&OsStr]| {
        let r = aildb_env(
            args,
            &[("GIT_CEILING_DIRECTORIES", top.path().to_str().unwrap())],
        );
        assert_eq!(r.err, "");
        assert_eq!(r.code, Some(0));
        r.out
    };
    let s = OsStr::new;
    let line: Json = serde_json::from_str(&aildb(&[
        s("index"),
        dir.as_os_str(),
        s("-m"),
        s("fake:64"),
    ]))
    .unwrap();
    assert_eq!(
        (&line["records"], &line["speech_skipped"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(line["transcribed_ms"], 0);
    let line: Json = serde_json::from_str(&aildb(&[
        s("index"),
        dir.as_os_str(),
        s("--speech-model"),
        s("fake-speech:"),
    ]))
    .unwrap();
    assert_eq!(
        (&line["records"], &line["speech_skipped"]),
        (&json!(2), &json!(0))
    );
    assert_eq!(
        (&line["transcribed_ms"], &line["rebuilt"]),
        (&json!(20_000), &json!(false))
    );

    let of_library = records(&dir)
        .into_iter()
        .find(|r| r.0 == "talk.wav:speech:12000-13200")
        .unwrap()
        .1;
    assert_eq!(
        of_library,
        json!({"path": "talk.wav", "format": "wav", "modality": "speech",
            "start_ms": 12_000, "end_ms": 13_200})
    );
    let found = aildb(&[
        s("search"),
        dir.as_os_str(),
        s("--text"),
        s("winter orchard"),
        s("-k"),
        s("1"),
        s("--data"),
    ]);
    let found: Json = serde_json::from_str(found.lines().next().unwrap()).unwrap();
    assert_eq!(found["name"], "talk.wav:speech:12000-13200");
    assert_eq!(found["source"], of_library);
    assert_eq!(found["data"], "harbour winter orchard.");
    let (result, text) = asked(top.path(), &dir, "winter orchard");
    assert_eq!(result["source"], of_library);
    assert!(
        text.contains("talk.wav (wav): speech from 0:12.000 to 0:13.200"),
        "{text}"
    );
}
