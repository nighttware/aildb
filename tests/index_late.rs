//! A track of sound that begins hours into its file: the silence
//! before it is given a part at a time and is never held, so the
//! file is indexed under a limit of memory below those hours of
//! samples, a run is told to end within them, and what is said
//! after them has the time of its playing. And a time without
//! sound of a day or more, which is not read and is said. The files
//! are those of `tests/media` and the engines those of the tests,
//! so the file is compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aildb::index::audio::Sound;
use aildb::index::{Options, run};
use aildb::store::Index;
use aildb::transcribe::RATE;

/// The seconds after which the sound of `late.mkv` begins.
const LATE: usize = 10_800;

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

fn directory(top: &Path, files: &[&str]) -> PathBuf {
    let dir = top.join("d");
    std::fs::create_dir_all(&dir).unwrap();
    for name in files {
        std::fs::copy(kept(name), dir.join(name)).unwrap();
    }
    dir
}

fn options() -> Options {
    Options {
        model: Some("fake:8".into()),
        speech_model: Some("fake-speech:".into()),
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

/// No call gives more than it is asked for, a packet and a second,
/// however long the silence is, and the first sample that is heard
/// is at the time the file says.
#[test]
fn the_silence_before_a_late_track_comes_a_part_at_a_time() {
    let rate = RATE as usize;
    let mut sound = Sound::open(&kept("late.mkv"), "mkv").unwrap();
    let mut part = Vec::new();
    let (mut total, mut first) = (0usize, None);
    loop {
        part.clear();
        let more = sound.read(rate, &mut part);
        assert!(part.len() < 3 * rate, "{} samples at once", part.len());
        if first.is_none()
            && let Some(at) = part.iter().position(|s| s.abs() > 0.1)
        {
            first = Some(total + at);
        }
        total += part.len();
        if !more {
            break;
        }
    }
    // four seconds of sound after the silence, and a tone a second
    // into them
    assert_eq!(total, (LATE + 4) * rate);
    let first = first.unwrap();
    assert!(first.abs_diff((LATE + 1) * rate) < rate / 100, "{first}");
    assert_eq!((sound.unread(), sound.cut()), (0, None));
}

/// The command under a limit of memory that the samples of the
/// silence are many times: what is said has its time.
#[cfg(target_os = "linux")]
#[test]
fn a_late_track_under_a_limit_of_memory() {
    // in units of 1024 bytes: three hours at 16 kHz are 659 MiB
    const LIMIT: usize = 64_000;
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["late.mkv"]);
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("ulimit -d {LIMIT} && exec \"$0\" \"$@\""))
        .arg(env!("CARGO_BIN_EXE_aildb"))
        .arg("index")
        .arg(&dir)
        .args(["-m", "fake:8", "--speech-model", "fake-speech:"])
        .env("RAYON_NUM_THREADS", "2")
        .env("GIT_CEILING_DIRECTORIES", top.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(out.status.code(), Some(0));
    let line: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(line["records"], 1);
    assert_eq!(line["transcribed_ms"], (LATE as u64 + 4) * 1000);
    assert_eq!(names(&dir), ["late.mkv:speech:10801000-10802000"]);
}

/// A run that is told to end within the silence ends there, and the
/// next one hears the file.
#[test]
fn a_run_that_is_told_to_end_in_the_silence() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["late.mkv"]);
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let told = Options {
        stop: Some(stop.clone()),
        ..options()
    };
    let ended = run(&dir, &told, &mut |p| {
        if p.transcribed_ms > 0 {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(ended.stopped);
    // within its first minutes, of three hours
    assert!((1..600_000).contains(&ended.transcribed_ms), "{ended:?}");
    assert_eq!(names(&dir), ["a.txt:1-1"]);

    let done = run(&dir, &options(), &mut |_| {}).unwrap();
    assert!(!done.stopped);
    assert_eq!(done.transcribed_ms, (LATE as u64 + 4) * 1000);
    assert_eq!(
        names(&dir),
        ["a.txt:1-1", "late.mkv:speech:10801000-10802000"]
    );
    assert_eq!((done.skipped.len(), done.incomplete.len()), (0, 0));
}

/// A time without sound of a day or more is taken for a number
/// that is wrong: the reading ends there, and the file says why.
#[test]
fn a_time_without_sound_of_a_day_is_not_read() {
    let mut sound = Sound::open(&kept("day.mkv"), "mkv").unwrap();
    let mut out = Vec::new();
    assert!(!sound.read(RATE as usize, &mut out));
    assert!(out.is_empty());
    let why = "after 0 seconds its sound goes on at 90000, and a time without sound of a day or more is not read";
    assert_eq!(sound.cut(), Some(why));

    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["day.mkv"]);
    let done = run(&dir, &options(), &mut |_| {}).unwrap();
    assert_eq!((done.records, done.passed_over), (0, 1));
    assert_eq!(done.skipped.len(), 1);
    assert_eq!(
        done.skipped[0].reason,
        format!("its sound is not read to its end: {why}")
    );
}
