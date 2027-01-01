//! An index with a model of images that an executable without the
//! decoders of video wrote, read by one that has them: the videos
//! it has are read for their scenes, though no byte of them is
//! another, what is said in them is not heard again, and no other
//! file is read. And an index whose scenes the first reader of the
//! pictures cut, read by this one: the scenes of its videos are
//! made again, and nothing else is; one of the second reader,
//! which ended a scene at a window alone; and one that says the
//! number of the third. The test says that the first
//! run decodes no video, or reads as one of those readers, by a point
//! that is of the whole process, so it is alone in its file, which
//! is compiled with the features `video`, `fake-embedder` and
//! `failpoints`.
#![cfg(all(feature = "video", feature = "fake-embedder", feature = "failpoints"))]

use std::path::{Path, PathBuf};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aildb::index::state::Rules;
use aildb::index::{Options, original, picture, run, source};
use aildb::store::Index;

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

/// The names of the records, and the readers the list names.
fn index(dir: &Path) -> (Vec<String>, Vec<String>) {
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
    let rules = Rules::decode(&index.root().sections["manifest"]).unwrap();
    (out, rules.readers.into_keys().collect())
}

/// What the list of the index says of the files that are not read
/// whole.
fn said(dir: &Path) -> Rules {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let rules = Rules::decode(&index.root().sections["manifest"]).unwrap();
    assert!(rules.stale.is_empty(), "{:?}", rules.stale);
    rules
}

/// A video whose sound is not read, which an executable without
/// the decoders says is not read at all: with them it has its
/// scenes, and its sound is said as a run on a new index says it,
/// by the summary and by the list, and by a run that reads nothing.
fn a_video_that_was_not_read_at_all(top: &Path, both: &Options) {
    let alone = |name: &str| {
        let dir = top.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(kept("unheard.webm"), dir.join("unheard.webm")).unwrap();
        dir
    };
    let (before, new) = (alone("before"), alone("new"));
    aildb::hook::fail(Some("no-video"));
    let first = run(&before, both, &mut |_| {}).unwrap();
    aildb::hook::fail(None);
    assert_eq!((first.records, first.incomplete.len()), (0, 0));
    assert_eq!(
        first.skipped[0].reason,
        "its sound is of a codec that is not read: opus"
    );

    let second = run(&before, both, &mut |_| {}).unwrap();
    let fresh = run(&new, both, &mut |_| {}).unwrap();
    assert_eq!((second.records, second.embedded), (3, 3));
    assert_eq!(second.skipped, []);
    assert_eq!(second.incomplete.len(), 1);
    assert_eq!(second.incomplete[0].track, "sound");
    assert_eq!(
        (&second.skipped, &second.incomplete),
        (&fresh.skipped, &fresh.incomplete)
    );
    assert_eq!(index(&before), index(&new));
    let (upgraded, made) = (said(&before), said(&new));
    assert_eq!(
        (&upgraded.skipped, &upgraded.incomplete, &upgraded.readers),
        (&made.skipped, &made.incomplete, &made.readers)
    );

    let third = run(&before, both, &mut |_| {}).unwrap();
    assert_eq!((third.unchanged, third.embedded), (1, 0));
    assert_eq!(third.incomplete, fresh.incomplete);
    assert_eq!(said(&before).incomplete, made.incomplete);
}

/// The records of an index, each with where it is in its file as
/// a search gives it, and the number of the reader of the pictures.
fn sources(dir: &Path) -> (Vec<(String, String)>, Option<u64>) {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                let r = records.get(i).unwrap();
                let place = source::of(&r).unwrap().json().to_string();
                out.push((r.name.to_string(), place));
            }
        }
    }
    out.sort();
    let rules = Rules::decode(&index.root().sections["manifest"]).unwrap();
    (out, rules.readers.get("visual").copied())
}

/// A directory of videos that have scenes and words, of one whose
/// sound is not read and one of which nothing is, of a recording, a
/// picture and a text.
fn mixed(top: &Path, name: &str) -> PathBuf {
    let dir = top.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "scenes.mp4",
        "square.mp4",
        "corners-90.mp4",
        "unheard.webm",
        "vp8.webm",
        "words.mp3",
    ] {
        std::fs::copy(kept(name), dir.join(name)).unwrap();
    }
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    let green = [0u8, 200, 0].repeat(16);
    std::fs::write(dir.join("green.png"), picture::written(4, 4, &green)).unwrap();
    dir
}

/// An index that the first reader of the pictures wrote, with the
/// scenes and the words of its videos: a run of this reader makes
/// the scenes again, those of before are gone, and the index is
/// what a run on a new one makes, with what is said, the picture,
/// the text and the bytes that are kept as they were, and nothing
/// heard. The same after a run that was told to end meanwhile.
fn the_scenes_that_the_first_reader_cut(top: &Path, both: &Options) {
    let first = Options {
        scene_window_ms: Some(0),
        ..both.clone()
    };
    let old = |name: &str| {
        let dir = mixed(top, name);
        aildb::hook::fail(Some("visual-1"));
        let made = run(&dir, &first, &mut |_| {}).unwrap();
        aildb::hook::fail(None);
        assert_eq!(made.records, 12, "{made:?}");
        dir
    };
    let before = old("first");
    let (had, reader) = sources(&before);
    assert_eq!(reader, Some(1));
    let names: Vec<&str> = had.iter().map(|r| r.0.as_str()).collect();
    assert!(names.contains(&"square.mp4:visual:0-6000"), "{names:?}");
    assert!(names.contains(&"scenes.mp4:speech:1000-2100"), "{names:?}");

    let new = mixed(top, "second");
    let fresh = run(&new, both, &mut |_| {}).unwrap();
    let (made, reader) = sources(&new);
    assert_eq!((fresh.records, reader), (13, Some(4)));

    // no file is another: the four videos that have pictures are
    // read for them, and the one of which nothing was read is tried
    let second = run(&before, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!(
        (second.changed, second.unchanged, second.added),
        (5, 3, 0),
        "{second:?}"
    );
    assert_eq!((second.embedded, second.transcribed_ms), (9, 0));
    assert_eq!(second.records, 13);
    let (now, reader) = sources(&before);
    assert_eq!(reader, Some(4));
    assert_eq!(now, made);
    let names: Vec<&str> = now.iter().map(|r| r.0.as_str()).collect();
    assert!(!names.contains(&"square.mp4:visual:0-6000"), "{names:?}");
    assert!(names.contains(&"square.mp4:visual:3000-6000"), "{names:?}");
    assert_eq!(
        (&second.skipped, &second.incomplete, second.originals),
        (&fresh.skipped, &fresh.incomplete, fresh.originals)
    );
    assert_eq!(second.incomplete.len(), 1);
    assert_eq!(second.skipped.len(), 1);
    let (upgraded, of_new) = (said(&before), said(&new));
    assert_eq!(
        (&upgraded.skipped, &upgraded.incomplete, &upgraded.readers),
        (&of_new.skipped, &of_new.incomplete, &of_new.readers)
    );
    let index = Index::open(&before.join(".aildb")).unwrap();
    let bytes = std::fs::read(kept("square.mp4")).unwrap();
    assert_eq!(
        original(&index, "square.mp4")
            .unwrap()
            .bytes()
            .unwrap()
            .unwrap(),
        &bytes[..]
    );
    drop(index);

    // a third run reads nothing but the file of which nothing can be
    let third = run(&before, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((third.embedded, third.transcribed_ms), (0, 0));
    assert_eq!((third.unchanged, third.changed), (8, 0), "{third:?}");
    assert_eq!(sources(&before).0, made);

    // a run that is told to end while it makes the scenes again
    // leaves an index that the next run finishes: the videos whose
    // turn had not come are read whole by it, as files that are no
    // longer what the index has of them
    let ended = old("third");
    let stop = Arc::new(AtomicBool::new(false));
    let until = Options {
        stop: Some(stop.clone()),
        ..Options::default()
    };
    let part = run(&ended, &until, &mut |p| {
        if p.embedded > 0 {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(part.stopped);
    assert!(part.embedded < 9, "{part:?}");
    let rest = run(&ended, &Options::default(), &mut |_| {}).unwrap();
    assert!(!rest.stopped);
    assert_eq!(sources(&ended), (made, Some(4)));
    assert_eq!(said(&ended).incomplete, of_new.incomplete);
    let quiet = run(&ended, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((quiet.embedded, quiet.changed), (0, 0));
}

/// An index that the second reader of the pictures wrote, which
/// ended a scene at a window alone: a square that a video shows for
/// less than a window has no scene in it. A run of this reader makes
/// the scenes again, and the index is what a run on a new one makes,
/// with nothing heard; a run after it embeds nothing.
fn the_scenes_that_the_second_reader_cut(top: &Path, both: &Options) {
    let dir = |name: &str| {
        let dir = mixed(top, name);
        std::fs::copy(kept("passing-1200.mp4"), dir.join("passing-1200.mp4")).unwrap();
        dir
    };
    let before = dir("of-two");
    aildb::hook::fail(Some("visual-2"));
    let old = run(&before, both, &mut |_| {}).unwrap();
    aildb::hook::fail(None);
    let (had, reader) = sources(&before);
    assert_eq!(reader, Some(2));
    let of = |records: &[(String, String)], path: &str| -> Vec<String> {
        let names = records.iter().map(|r| r.0.clone());
        names.filter(|name| name.starts_with(path)).collect()
    };
    // the window is there, and the square that was gone before it
    // is in no scene
    assert_eq!(
        of(&had, "square.mp4:visual"),
        ["square.mp4:visual:0-3000", "square.mp4:visual:3000-6000"]
    );
    assert_eq!(
        of(&had, "passing-1200.mp4"),
        ["passing-1200.mp4:visual:0-8000"]
    );

    let new = dir("of-three");
    let fresh = run(&new, both, &mut |_| {}).unwrap();
    let (made, reader) = sources(&new);
    assert_eq!(reader, Some(4));
    assert_eq!(fresh.records, old.records + 2);
    assert_eq!(
        of(&made, "passing-1200.mp4"),
        [
            "passing-1200.mp4:visual:0-1500",
            "passing-1200.mp4:visual:1500-3500",
            "passing-1200.mp4:visual:3500-8000"
        ]
    );

    let second = run(&before, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!(second.transcribed_ms, 0, "{second:?}");
    assert_eq!((second.added, second.records), (0, fresh.records));
    // every scene of the videos that have pictures is embedded, and
    // no word, picture or text
    let scenes = made.iter().filter(|r| r.0.contains(":visual:")).count();
    assert_eq!(second.embedded, scenes as u64);
    assert_eq!(sources(&before), (made.clone(), Some(4)));
    assert_eq!(
        (&second.skipped, &second.incomplete, second.originals),
        (&fresh.skipped, &fresh.incomplete, fresh.originals)
    );
    let third = run(&before, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((third.embedded, third.transcribed_ms), (0, 0));
    assert_eq!(third.changed, 0, "{third:?}");
    assert_eq!(sources(&before).0, made);
}

/// An index whose list says the third reader of the pictures, which
/// gave no scene of what a video shows until a cut: its number is
/// lower, so the scenes of its videos are made again, nothing is
/// heard, and a run after it embeds nothing.
fn the_scenes_that_the_third_reader_cut(top: &Path, both: &Options) {
    let before = mixed(top, "of-third");
    aildb::hook::fail(Some("visual-3"));
    let old = run(&before, both, &mut |_| {}).unwrap();
    aildb::hook::fail(None);
    let (had, reader) = sources(&before);
    assert_eq!(reader, Some(3));

    let second = run(&before, &Options::default(), &mut |_| {}).unwrap();
    let scenes = had.iter().filter(|r| r.0.contains(":visual:")).count();
    assert!(scenes > 0);
    assert_eq!(
        (second.embedded, second.transcribed_ms),
        (scenes as u64, 0),
        "{second:?}"
    );
    assert_eq!((second.added, second.records), (0, old.records));
    assert_eq!(sources(&before), (had.clone(), Some(4)));
    let third = run(&before, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((third.embedded, third.changed), (0, 0), "{third:?}");
    assert_eq!(sources(&before), (had, Some(4)));
}

fn directory(top: &Path, name: &str) -> PathBuf {
    let dir = top.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["scenes.mp4", "silent.mov", "words.mp3"] {
        std::fs::copy(kept(name), dir.join(name)).unwrap();
    }
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    dir
}

#[test]
fn the_videos_of_an_index_that_was_written_without_the_decoders() {
    let top = tempfile::tempdir().unwrap();
    let heard = directory(top.path(), "heard");
    let unheard = directory(top.path(), "unheard");
    let both = Options {
        model: Some("fake-images:512".into()),
        speech_model: Some("fake-speech:".into()),
        ..Default::default()
    };
    let images = Options {
        speech_model: Some(String::new()),
        ..both.clone()
    };

    // as an executable without the decoders: what is said, and no
    // scene
    aildb::hook::fail(Some("no-video"));
    let first = run(&heard, &both, &mut |_| {}).unwrap();
    let alone = run(&unheard, &images, &mut |_| {}).unwrap();
    aildb::hook::fail(None);
    let spoken = [
        "a.txt:1-1",
        "scenes.mp4:speech:1000-2100",
        "words.mp3:speech:1000-2000",
    ];
    let (names, readers) = index(&heard);
    assert_eq!(names, spoken);
    assert!(!readers.contains(&"visual".to_string()), "{readers:?}");
    assert_eq!((first.records, first.passed_over), (3, 1));
    assert_eq!((alone.records, alone.speech_skipped), (1, 3));

    // with them, and no file changed: the two videos are read for
    // their scenes, nothing is heard, and the text and the
    // recording are not read
    let second = run(&heard, &both, &mut |_| {}).unwrap();
    assert_eq!(
        (second.changed, second.unchanged, second.added),
        (2, 2, 0),
        "{second:?}"
    );
    assert_eq!((second.embedded, second.transcribed_ms), (6, 0));
    assert_eq!((second.records, second.passed_over), (9, 0));
    let (names, readers) = index(&heard);
    assert_eq!(
        names,
        [
            "a.txt:1-1",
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
    assert!(readers.contains(&"visual".to_string()));
    assert_eq!(second.originals, 4);

    // and a third run finds the index as the directory is
    let third = run(&heard, &both, &mut |_| {}).unwrap();
    assert_eq!((third.unchanged, third.changed, third.embedded), (4, 0, 0));
    assert_eq!(third.records, 9);

    // an index that hears nothing has read no byte of its videos
    // but the first: they are read for their scenes all the same
    let seen = run(&unheard, &images, &mut |_| {}).unwrap();
    assert_eq!((seen.records, seen.embedded, seen.unchanged), (7, 6, 2));
    assert_eq!(seen.speech_skipped, 3);

    // without the decoders again, the scenes stay, and the list no
    // longer names their reader; with them, the scenes are read
    // again and are the same, once
    aildb::hook::fail(Some("no-video"));
    let without = run(&heard, &both, &mut |_| {}).unwrap();
    aildb::hook::fail(None);
    assert_eq!((without.records, without.embedded), (9, 0));
    let fourth = run(&heard, &both, &mut |_| {}).unwrap();
    assert_eq!((fourth.records, fourth.embedded), (9, 6));
    assert_eq!(fourth.transcribed_ms, 0);
    assert_eq!(index(&heard).0, names);

    a_video_that_was_not_read_at_all(top.path(), &both);
    the_scenes_that_the_first_reader_cut(top.path(), &both);
    the_scenes_that_the_second_reader_cut(top.path(), &both);
    the_scenes_that_the_third_reader_cut(top.path(), &both);
}
