//! A recording or a video that has records and of which a track
//! was not read to its end, or not at all: the records stay, and
//! the run says the file, the track and why, apart from the files
//! of which nothing is read and from those the index has no model
//! for. The files are those of `tests/media` and the engines those
//! of the tests, so the file is compiled with the feature
//! `fake-embedder`.
#![cfg(feature = "fake-embedder")]

use std::path::{Path, PathBuf};

use aildb::index::{Incomplete, Options, incomplete, run};
use aildb::store::Index;
use serde_json::Value as Json;

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

fn options(model: &str, speech: Option<&str>) -> Options {
    Options {
        model: Some(model.into()),
        speech_model: speech.map(str::to_string),
        ..Default::default()
    }
}

fn names(dir: &Path) -> Vec<String> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                out.push(records.get(i).unwrap().name.to_string());
            }
        }
    }
    out.sort();
    out
}

fn said(path: &str, track: &str, reason: &str) -> Incomplete {
    Incomplete {
        path: path.into(),
        track: track.into(),
        reason: reason.into(),
    }
}

/// The line of `aildb index DIR`, which is given no option.
fn line(top: &Path, dir: &Path) -> Json {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"))
        .arg("index")
        .arg(dir)
        .env("GIT_CEILING_DIRECTORIES", top)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(out.status.code(), Some(0));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A video whose pictures are read and whose sound is of Opus, in
/// an index that hears: its scenes are records, and its sound is
/// said, by the run that reads it, by one that reads nothing, by
/// the command and by the index itself. In an index without a
/// model of speech nothing is said of it but that it is not heard.
#[cfg(feature = "video")]
#[test]
fn a_video_whose_sound_is_not_read_has_its_scenes() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["unheard.webm", "silent.mov"] {
        std::fs::copy(kept(name), dir.join(name)).unwrap();
    }
    let both = options("fake-images:512", Some("fake-speech:"));
    let done = run(&dir, &both, &mut |_| {}).unwrap();
    assert_eq!((done.records, done.passed_over), (6, 0));
    assert_eq!(
        names(&dir),
        [
            "silent.mov:visual:0-2000",
            "silent.mov:visual:2000-4000",
            "silent.mov:visual:4000-6000",
            "unheard.webm:visual:0-2000",
            "unheard.webm:visual:2000-4000",
            "unheard.webm:visual:4000-6000",
        ]
    );
    // a video without a sound is whole, and one whose sound is not
    // read is not
    let opus = said(
        "unheard.webm",
        "sound",
        "its sound is of a codec that is not read: opus",
    );
    assert_eq!(done.skipped, []);
    assert_eq!(done.incomplete, std::slice::from_ref(&opus));

    let again = run(&dir, &both, &mut |_| {}).unwrap();
    assert_eq!((again.unchanged, again.embedded), (2, 0));
    assert_eq!(again.incomplete, std::slice::from_ref(&opus));
    let index = Index::open(&dir.join(".aildb")).unwrap();
    assert_eq!(incomplete(&index.root().sections).unwrap(), [opus]);
    drop(index);
    let line = line(top.path(), &dir);
    assert_eq!(line["skipped"], serde_json::json!([]));
    assert_eq!(
        line["incomplete"],
        serde_json::json!([{"path": "unheard.webm", "track": "sound",
            "reason": "its sound is of a codec that is not read: opus"}])
    );

    // no model of speech: the videos are counted, and no track of
    // them is said to be missing
    let seen = run(&dir, &options("fake-images:512", Some("")), &mut |_| {}).unwrap();
    assert_eq!((seen.records, seen.speech_skipped), (6, 2));
    assert_eq!((seen.skipped.len(), seen.incomplete.len()), (0, 0));
}

/// A recording of which packets cannot be decoded after what is
/// said in it: the passage is a record, and the packets are said
/// until the file is one that is read whole.
#[test]
fn a_recording_of_which_packets_are_not_decoded() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    // bytes of its sound after the two tones
    let mut bytes = std::fs::read(kept("words.m4a")).unwrap();
    let (from, to) = (bytes.len() * 60 / 100, bytes.len() * 66 / 100);
    for (i, b) in bytes[from..to].iter_mut().enumerate() {
        *b = (i * 37 % 251) as u8;
    }
    std::fs::write(dir.join("talk.m4a"), &bytes).unwrap();
    let hears = options("fake:8", Some("fake-speech:"));
    let done = run(&dir, &hears, &mut |_| {}).unwrap();
    assert_eq!((done.records, done.passed_over), (1, 0));
    assert_eq!(names(&dir), ["talk.m4a:speech:1000-2100"]);
    assert_eq!(done.skipped, []);
    assert_eq!(
        done.incomplete,
        [said(
            "talk.m4a",
            "sound",
            "3 of the packets of its sound could not be decoded"
        )]
    );
    let line = line(top.path(), &dir);
    assert_eq!(line["incomplete"][0]["path"], "talk.m4a");
    assert_eq!(line["incomplete"][0]["track"], "sound");

    std::fs::copy(kept("words.m4a"), dir.join("talk.m4a")).unwrap();
    let whole = run(&dir, &hears, &mut |_| {}).unwrap();
    assert_eq!((whole.changed, whole.records), (1, 1));
    assert_eq!(whole.incomplete, []);
    assert_eq!(line_of(&dir), 0);
}

/// The tracks the index itself says are not whole.
fn line_of(dir: &Path) -> usize {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    incomplete(&index.root().sections).unwrap().len()
}
