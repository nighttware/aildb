//! The scenes of a video: where one ends, the frame that is given of
//! it, a picture that stands still, and the records of the scenes in
//! the index of a directory, beside those of what is said, in an
//! index with a model of images, of speech, both or neither. The
//! videos are those of `tests/media` and the engines those of the
//! tests, in which a frame is near the name of its colour, so the
//! file is compiled with the features `video` and `fake-embedder`.
#![cfg(all(feature = "video", feature = "fake-embedder"))]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aildb::embed::Embedder;
use aildb::embed::fake::Fake;
use aildb::index::scene::{self, Scene, scenes};
use aildb::index::video::{Picture, Video};
use aildb::index::{Options, Summary, Texts, original, picture, run, source};
use aildb::search::{Query, search};
use aildb::store::Index;
use serde_json::{Value as Json, json};

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

/// The scenes of a video of `tests/media`.
fn of(name: &str, format: &str) -> Vec<Scene> {
    let mut video = Video::open(&kept(name), format).unwrap();
    let mut out = Vec::new();
    assert!(
        scenes(&mut video, None, &mut |scene| {
            out.push(scene);
            Ok(true)
        })
        .unwrap()
    );
    out
}

/// The width and the height that a file of PNG says.
fn size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

/// Whether the engine of the tests has a picture nearer to the name
/// of this colour than to those of the others.
fn is(png: &[u8], colour: &str) -> bool {
    let mut engine = Fake::new("512", true).unwrap();
    let image = engine.embed_images(&[png]).unwrap().remove(0);
    let mut near = |word: &str| {
        let text = engine
            .embed(&[word], aildb::embed::Kind::Query)
            .unwrap()
            .remove(0);
        image.iter().zip(&text).map(|(a, b)| a * b).sum::<f32>()
    };
    let own = near(colour);
    ["red", "green", "blue", "yellow", "gray"]
        .iter()
        .all(|other| *other == colour || own > near(other))
}

/// Three scenes of two seconds, where the colour is another: each
/// with its interval, and the frame that is shown a second after it
/// began, as a picture of PNG of the size of the video.
#[test]
fn a_scene_ends_where_the_picture_is_another() {
    for (name, format, first) in [
        ("scenes.mp4", "mp4", 0),
        ("silent.mov", "mov", 0),
        ("scenes.webm", "webm", 23),
    ] {
        let found = of(name, format);
        let said: Vec<(u64, u64, u64)> = found
            .iter()
            .map(|s| (s.start_ms, s.end_ms, s.frame_ms))
            .collect();
        assert_eq!(
            said,
            [
                (first, first + 2000, first + 1000),
                (first + 2000, first + 4000, first + 3000),
                (first + 4000, first + 6000, first + 5000),
            ],
            "{name}"
        );
        for (scene, colour) in found.iter().zip(["red", "green", "blue"]) {
            assert_eq!(size(&scene.png), (64, 48), "{name}");
            assert!(is(&scene.png, colour), "{name}: {colour}");
        }
    }
}

/// A picture that stands still for 65 seconds is one scene, and not
/// one each half minute.
#[test]
fn a_picture_that_stands_still_is_one_scene() {
    let found = of("still.webm", "webm");
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].start_ms, found[0].end_ms), (0, 65_000));
    assert_eq!(found[0].frame_ms, 1000);
    assert!(is(&found[0].png, "yellow"));
}

/// The one that is told to end gives the scenes that had ended.
#[test]
fn the_scenes_until_they_are_told_to_end() {
    let mut video = Video::open(&kept("scenes.mp4"), "mp4").unwrap();
    let mut seen = 0;
    let whole = scenes(&mut video, None, &mut |_| {
        seen += 1;
        Ok(false)
    })
    .unwrap();
    assert!(!whole);
    assert_eq!(seen, 1);
    let stop = AtomicBool::new(true);
    let mut video = Video::open(&kept("scenes.mp4"), "mp4").unwrap();
    assert!(
        !scenes(&mut video, Some(&stop), &mut |_| panic!(
            "a scene was given"
        ))
        .unwrap()
    );
}

/// A frame of more points than a side of the picture has is made
/// smaller in its proportion, each point the mean of those it is
/// of; a smaller one is given as it is.
#[test]
fn a_large_frame_is_made_smaller() {
    let frame = |width: usize, height: usize| Picture {
        time_ms: 0,
        width,
        height,
        chroma: (width / 2, height / 2),
        // red, as BT.601 has it
        y: vec![81; width * height],
        u: vec![90; width * height / 4],
        v: vec![240; width * height / 4],
        full: false,
    };
    assert_eq!(size(&scene::png(&frame(1920, 1080))), (768, 432));
    assert_eq!(size(&scene::png(&frame(480, 1920))), (192, 768));
    assert_eq!(size(&scene::png(&frame(768, 2))), (768, 2));
    let small = scene::png(&frame(4000, 2));
    assert_eq!(size(&small), (768, 1));
    assert!(is(&small, "red"));
    assert!(is(&scene::png(&frame(1920, 1080)), "red"));
    // and the file of PNG itself, of points that are given
    let two = picture::written(2, 1, &[0, 0, 255, 0, 0, 255]);
    assert_eq!(size(&two), (2, 1));
    assert!(is(&two, "blue"));
    // what the points lack is black
    assert_eq!(size(&picture::written(2, 2, &[])), (2, 2));
}

fn options(model: &str, speech: Option<&str>) -> Options {
    Options {
        model: Some(model.into()),
        speech_model: speech.map(str::to_string),
        ..Default::default()
    }
}

/// The records of the index: the name of each, and its source as
/// JSON.
fn records(dir: &Path) -> Vec<(String, Json)> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                let r = records.get(i).unwrap();
                out.push((r.name.to_string(), source::of(&r).unwrap().json()));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn names(dir: &Path) -> Vec<String> {
    records(dir).into_iter().map(|r| r.0).collect()
}

/// The names of the records nearest to the words, the nearest
/// first.
fn nearest(dir: &Path, words: &str, limit: usize) -> Vec<String> {
    let mut texts = Texts::open(dir, &Default::default()).unwrap();
    let vector = texts.query(words).unwrap();
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let hits = search(
        &index,
        &Query {
            vector: &vector,
            limit,
            filters: &[],
            integers: false,
            probes: None,
            recall: None,
            threads: 0,
        },
    )
    .unwrap();
    hits.iter()
        .map(|hit| {
            let s = &index.segments()[hit.segment];
            let records = index.records(s).unwrap();
            records.get(hit.record as usize).unwrap().name.to_string()
        })
        .collect()
}

fn directory(top: &Path, files: &[&str]) -> PathBuf {
    let dir = top.join("d");
    std::fs::create_dir_all(&dir).unwrap();
    for name in files {
        std::fs::copy(kept(name), dir.join(name)).unwrap();
    }
    dir
}

/// A video in an index that has a model of images and one of speech
/// has a record of each scene and one of what is said, each found on
/// its own: the scene by what it shows, also in a video without a
/// sound, and the passage by its words. A recording has no scene.
#[test]
fn what_a_video_shows_and_what_is_said_in_it() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["scenes.mp4", "silent.mov", "words.mp3"]);
    let done = run(
        &dir,
        &options("fake-images:512", Some("fake-speech:")),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!((done.files, done.records, done.embedded), (3, 8, 8));
    assert_eq!((done.passed_over, done.originals), (0, 3));
    assert_eq!((done.speech_skipped, done.skipped.len()), (0, 0));
    // six seconds and four, and what the encoder of AAC put before
    // the sound of the first
    assert!((10_000..10_200).contains(&done.transcribed_ms));
    // the sound of AAC in MP4 is 46 ms late (`docs/media.md`), and
    // the engine of the tests hears in tenths of a second: its
    // passage ends a tenth later than the tones do
    let found = records(&dir);
    assert_eq!(
        found.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        [
            "scenes.mp4:speech:1000-2100",
            "scenes.mp4:visual:0-2000",
            "scenes.mp4:visual:2000-4000",
            "scenes.mp4:visual:4000-6000",
            "silent.mov:visual:0-2000",
            "silent.mov:visual:2000-4000",
            "silent.mov:visual:4000-6000",
            "words.mp3:speech:1000-2000",
        ]
    );
    assert_eq!(
        found[2].1,
        json!({"path": "scenes.mp4", "format": "mp4", "modality": "visual",
            "start_ms": 2000, "end_ms": 4000, "frame_ms": 3000})
    );
    assert_eq!(
        found[0].1,
        json!({"path": "scenes.mp4", "format": "mp4", "modality": "speech",
            "start_ms": 1000, "end_ms": 2100})
    );
    // two kinds of match in one video
    let mut green = nearest(&dir, "green", 2);
    green.sort();
    assert_eq!(
        green,
        ["scenes.mp4:visual:2000-4000", "silent.mov:visual:2000-4000"]
    );
    let mut blue = nearest(&dir, "blue", 2);
    blue.sort();
    assert_eq!(
        blue,
        ["scenes.mp4:visual:4000-6000", "silent.mov:visual:4000-6000"]
    );
    let mut said = nearest(&dir, "lantern signal", 2);
    said.sort();
    assert_eq!(
        said,
        ["scenes.mp4:speech:1000-2100", "words.mp3:speech:1000-2000"]
    );
    // the bytes of the video are kept once, for the records of both
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let bytes = std::fs::read(kept("scenes.mp4")).unwrap();
    assert_eq!(
        original(&index, "scenes.mp4")
            .unwrap()
            .bytes()
            .unwrap()
            .unwrap(),
        &bytes[..]
    );
    drop(index);

    // nothing is read again
    let same = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((same.unchanged, same.embedded, same.records), (3, 0, 8));
    // a video that went away takes its records of both kinds
    std::fs::remove_file(dir.join("scenes.mp4")).unwrap();
    let gone = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((gone.removed, gone.records), (1, 4));
}

/// With a model of images alone a video has its scenes, is counted
/// as one that is not heard, and a recording has no record; with a
/// model of speech alone it has what is said, and one without a
/// sound is said; with neither it is counted and not read.
#[test]
fn a_video_by_the_models_of_the_index() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["scenes.webm", "silent.mov", "words.mp3"]);
    let fresh = |model: &str, speech: Option<&str>| -> Summary {
        let _ = std::fs::remove_file(dir.join(".aildb"));
        run(&dir, &options(model, speech), &mut |_| {}).unwrap()
    };
    let seen = fresh("fake-images:512", None);
    assert_eq!((seen.files, seen.records, seen.speech_skipped), (3, 6, 3));
    assert_eq!((seen.passed_over, seen.transcribed_ms), (1, 0));
    assert_eq!(
        names(&dir),
        [
            "scenes.webm:visual:2023-4023",
            "scenes.webm:visual:23-2023",
            "scenes.webm:visual:4023-6023",
            "silent.mov:visual:0-2000",
            "silent.mov:visual:2000-4000",
            "silent.mov:visual:4000-6000",
        ]
    );
    // the run that names a model of speech hears them, and sees the
    // videos again with them
    let heard = run(
        &dir,
        &Options {
            speech_model: Some("fake-speech:".into()),
            ..Default::default()
        },
        &mut |_| {},
    )
    .unwrap();
    assert!(!heard.rebuilt);
    assert_eq!(
        (heard.changed, heard.records, heard.speech_skipped),
        (3, 8, 0)
    );

    let said = fresh("fake:64", Some("fake-speech:"));
    assert_eq!((said.files, said.records, said.passed_over), (3, 2, 1));
    // the sound of the video is 23 ms after its pictures, and the
    // engine of the tests hears in tenths of a second
    let heard = names(&dir);
    assert_eq!(heard.len(), 2);
    assert!(
        heard[0].starts_with("scenes.webm:speech:1000-2"),
        "{heard:?}"
    );
    assert_eq!(heard[1], "words.mp3:speech:1000-2000");
    let skipped: Vec<(&str, &str)> = said
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.reason.as_str()))
        .collect();
    assert_eq!(skipped, [("silent.mov", "it has no track of sound")]);

    let neither = fresh("fake:64", None);
    assert_eq!(
        (neither.files, neither.records, neither.speech_skipped),
        (3, 0, 3)
    );
    assert_eq!((neither.passed_over, neither.skipped.len()), (3, 0));
}

/// A video of which neither the sound nor the pictures are read is
/// said with why of each, and the run goes on.
#[test]
fn a_video_of_which_nothing_is_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["vp8.webm", "still.webm"]);
    let whole = std::fs::read(kept("scenes.mp4")).unwrap();
    std::fs::write(dir.join("cut.mp4"), &whole[..whole.len() * 3 / 5]).unwrap();
    let done = run(
        &dir,
        &options("fake-images:512", Some("fake-speech:")),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!((done.files, done.records, done.passed_over), (3, 1, 2));
    assert_eq!(names(&dir), ["still.webm:visual:0-65000"]);
    assert_eq!(nearest(&dir, "yellow", 1), ["still.webm:visual:0-65000"]);
    let skipped: Vec<(&str, &str)> = done
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.reason.as_str()))
        .collect();
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    assert_eq!(skipped[0].0, "cut.mp4");
    assert!(
        skipped[0]
            .1
            .starts_with("its sound is not read to its end: ")
            && skipped[0]
                .1
                .contains("; its pictures are not read to their end: "),
        "{skipped:?}"
    );
    assert_eq!(
        skipped[1],
        (
            "vp8.webm",
            "it has no track of sound; its pictures are of a codec that is not read: vp8"
        )
    );
}

/// A run that is told to end while it reads the scenes of a video
/// leaves no record of the video, and the next run reads it whole.
#[test]
fn a_run_that_is_told_to_end_while_it_reads_the_scenes() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path(), &["scenes.mp4"]);
    let stop = Arc::new(AtomicBool::new(false));
    let options = Options {
        stop: Some(stop.clone()),
        ..options("fake-images:512", Some("fake-speech:"))
    };
    let ended = run(&dir, &options, &mut |p| {
        // when what is said has been heard and embedded
        if p.embedded > 0 {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(ended.stopped);
    assert_eq!(ended.records, 0);
    // nothing was published, so there is no index yet
    assert!(!dir.join(".aildb").exists());
    let again = Options {
        stop: None,
        ..options
    };
    let done = run(&dir, &again, &mut |_| {}).unwrap();
    assert!(!done.stopped);
    assert_eq!((done.records, done.embedded), (4, 4));
}
