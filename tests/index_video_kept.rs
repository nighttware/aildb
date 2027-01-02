//! The frames of a video read from the bytes that an index keeps of
//! it, with no file of its directory, and from a file that is open;
//! and the sum of a file and the frame of a video that are told to
//! end. The videos are those
//! of `tests/media` and the engines those of the tests, so the file
//! is compiled with the features `video` and `fake-embedder`.
#![cfg(all(feature = "video", feature = "fake-embedder"))]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use aildb::format::Header;
use aildb::format::attachment::Form;
use aildb::index::video::{Kept, Picture, Stopped, Video};
use aildb::index::{NotKept, Options, original_until, run, sum_until};
use aildb::store::{Index, Writer};

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

/// Every frame of a video, in the order they are shown.
fn frames(mut video: Video) -> Vec<Picture> {
    let mut all = Vec::new();
    while let Some(frame) = video.next(0) {
        all.push(frame);
    }
    all
}

/// A directory with one video of `tests/media`, indexed with a model
/// of images, with the bytes of its files kept or not.
fn indexed(top: &Path, name: &str, store: bool) -> PathBuf {
    let dir = top.join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(kept(name), dir.join(name)).unwrap();
    let options = Options {
        model: Some("fake-images:64".into()),
        store: Some(store),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    if store {
        let form = Index::open(&dir.join(".aildb")).unwrap().attachments()[name].form;
        assert_eq!(form, Form::Frames, "{name}");
    }
    dir
}

/// The index that was moved from its directory, whose video is
/// gone: the frames are those of the file, one for one.
#[test]
fn the_frames_of_a_video_are_read_from_the_index() {
    for (name, format) in [("scenes.mp4", "mp4"), ("scenes.webm", "webm")] {
        let top = tempfile::tempdir().unwrap();
        let dir = indexed(top.path(), name, true);
        let moved = top.path().join("moved.aildb");
        std::fs::rename(dir.join(".aildb"), &moved).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        every_frame(&moved, name, format);

        // and where the index, of version 1, has the video as it is
        let plain = top.path().join("plain.aildb");
        let bytes = std::fs::read(kept(name)).unwrap();
        as_it_is(&moved, &plain, name, &bytes);
        let form = Index::open(&plain).unwrap().attachments()[name].form;
        assert_eq!(form, Form::Raw, "{name}");
        every_frame(&plain, name, format);
    }
}

/// The sections of an index in one of version 1, with the bytes of
/// its one original and no record.
fn as_it_is(from: &Path, to: &Path, name: &str, bytes: &[u8]) {
    let index = Index::open(from).unwrap();
    let old = index.header();
    let header = Header::new(old.dimension, old.measure).unwrap();
    let mut w = Writer::create(to, header).unwrap();
    for (section, bytes) in &index.root().sections {
        if section != aildb::format::attachment::SECTION {
            w.sections().insert(section.clone(), bytes.clone());
        }
    }
    w.attach(name, bytes.len() as u64, &mut &bytes[..]).unwrap();
    w.publish().unwrap();
}

fn every_frame(moved: &Path, name: &str, format: &str) {
    let of_file = frames(Video::open(&kept(name), format).unwrap());
    assert!(of_file.len() >= 30, "{name}: {}", of_file.len());
    let index = Index::open(moved).unwrap();
    let Kept::Video(video) = Video::kept(index, name, format, None).unwrap() else {
        panic!("{name}: the index keeps the video");
    };
    assert!(frames(*video) == of_file, "{name}");

    // and one frame, as a program that shows a scene asks it
    let index = Index::open(moved).unwrap();
    let Kept::Video(mut video) = Video::kept(index, name, format, None).unwrap() else {
        panic!("{name}: the index keeps the video");
    };
    let at = of_file[of_file.len() / 2].time_ms;
    assert!(video.next(at).as_ref() == Some(&of_file[of_file.len() / 2]));
}

/// What is given where there is no video to read: an index that
/// keeps no bytes, a path it has not, bytes that are no video, and a
/// reading that was told to end.
#[test]
fn what_an_index_gives_that_has_no_video_to_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = indexed(top.path(), "scenes.mp4", false);
    let open = || Index::open(&dir.join(".aildb")).unwrap();
    assert!(matches!(
        Video::kept(open(), "scenes.mp4", "mp4", None).unwrap(),
        Kept::NotKept(NotKept::StoreOff)
    ));

    let top = tempfile::tempdir().unwrap();
    let dir = indexed(top.path(), "scenes.mp4", true);
    std::fs::write(dir.join("notes.txt"), "zebra giraffe elephant\n").unwrap();
    let options = Options::default();
    run(&dir, &options, &mut |_| {}).unwrap();
    let open = || Index::open(&dir.join(".aildb")).unwrap();
    assert!(matches!(
        Video::kept(open(), "other.mp4", "mp4", None).unwrap(),
        Kept::NotKept(NotKept::NoFile)
    ));
    // the bytes of a text are kept, and are no video
    let Kept::Unread(why) = Video::kept(open(), "notes.txt", "mp4", None).unwrap() else {
        panic!("a text has no pictures");
    };
    assert!(
        why.starts_with("it cannot be read as a file of mp4"),
        "{why}"
    );

    // told to end, the bytes are not summed and nothing is read
    let stop = AtomicBool::new(true);
    assert!(matches!(
        Video::kept(open(), "scenes.mp4", "mp4", Some(&stop)).unwrap(),
        Kept::Stopped
    ));
    let index = open();
    assert!(
        original_until(&index, "scenes.mp4", Some(&stop))
            .unwrap()
            .is_none()
    );
    // and not told, they are what `original` gives
    let stop = AtomicBool::new(false);
    let bytes = std::fs::read(kept("scenes.mp4")).unwrap();
    assert_eq!(
        original_until(&index, "scenes.mp4", Some(&stop))
            .unwrap()
            .unwrap()
            .bytes()
            .unwrap()
            .unwrap(),
        &bytes[..]
    );
    assert!(matches!(
        Video::kept(open(), "scenes.mp4", "mp4", Some(&stop)).unwrap(),
        Kept::Video(_)
    ));
}

/// A file that is open is read from where it is, whatever takes its
/// name after it was opened; and its sum is the one of its bytes,
/// until it is told to end.
#[test]
fn a_file_that_is_open_is_summed_and_read() {
    use std::io::{Seek, SeekFrom};
    let top = tempfile::tempdir().unwrap();
    let path = top.path().join("film.mp4");
    std::fs::copy(kept("scenes.mp4"), &path).unwrap();
    let mut file = std::fs::File::open(&path).unwrap();
    let sum = sum_until(&mut file, None).unwrap().unwrap();
    assert_eq!(sum, aildb::embed::file_sha256(&kept("scenes.mp4")).unwrap());

    // another file takes the name: the one that is open is read
    let other = top.path().join("other");
    std::fs::copy(kept("scenes.webm"), &other).unwrap();
    std::fs::rename(&other, &path).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    let read = frames(Video::of(file, "mp4").unwrap());
    assert!(read == frames(Video::open(&kept("scenes.mp4"), "mp4").unwrap()));

    // a frame that is asked of a reading that is told to end is not
    // decoded, and the video is read on when it is told no more
    let mut video = Video::open(&kept("scenes.mp4"), "mp4").unwrap();
    let stop = AtomicBool::new(true);
    assert_eq!(video.next_until(3000, Some(&stop)).err(), Some(Stopped));
    stop.store(false, std::sync::atomic::Ordering::Relaxed);
    let late = video.next_until(3000, Some(&stop)).unwrap().unwrap();
    let mut again = Video::open(&kept("scenes.mp4"), "mp4").unwrap();
    assert!(Some(late) == again.next(3000));

    // a sum that is told to end reads no byte, and gives none
    let mut file = std::fs::File::open(&path).unwrap();
    let stop = AtomicBool::new(true);
    assert_eq!(sum_until(&mut file, Some(&stop)).unwrap(), None);
    assert_eq!(file.stream_position().unwrap(), 0);
    // a file of more bytes than are summed at once
    let long = top.path().join("long");
    std::fs::write(&long, vec![7u8; (1 << 20) * 2 + 5]).unwrap();
    let mut file = std::fs::File::open(&long).unwrap();
    assert_eq!(
        sum_until(&mut file, None).unwrap().unwrap(),
        aildb::embed::file_sha256(&long).unwrap()
    );
}
