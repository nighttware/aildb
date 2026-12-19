//! A video that is shown turned: the frames are given as they are
//! shown, whatever way they are stored, from the file, from a file
//! that is open and from the bytes that an index keeps; the scene of
//! such a video is the picture as it is shown; and one that is shown
//! as in a mirror, which is no turn, is given as it is stored and
//! said. The videos are `corners*` of `tests/media`, which
//! `tools/media-fixtures.sh` wrote and ffmpeg shows the same way. The
//! file is compiled with the features `video` and `fake-embedder`.
#![cfg(all(feature = "video", feature = "fake-embedder"))]

use std::path::{Path, PathBuf};

use aildb::index::scene::scenes;
use aildb::index::video::{Kept, NOT_TURNED, Picture, Turn, Video, matrices, turn};
use aildb::index::{Options, run};
use aildb::store::Index;

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

/// Which colour a point is, if it is one of the four plainly.
fn named(colour: &[u8]) -> &'static str {
    match colour {
        [r, g, b] if *r > 180 && *g < 80 && *b < 80 => "red",
        [r, g, b] if *r < 80 && *g > 180 && *b < 80 => "green",
        [r, g, b] if *r < 80 && *g < 80 && *b > 180 => "blue",
        [r, g, b] if *r > 180 && *g > 180 && *b < 80 => "yellow",
        _ => "another",
    }
}

/// The colours of the four corners of points of `width` a row: at
/// the top on the left and on the right, then at the bottom.
fn corners_of(rgb: &[u8], width: usize, height: usize) -> [&'static str; 4] {
    let at = |x: usize, y: usize| named(&rgb[(y * width + x) * 3..][..3]);
    [
        at(3, 3),
        at(width - 4, 3),
        at(3, height - 4),
        at(width - 4, height - 4),
    ]
}

fn corners(picture: &Picture) -> [&'static str; 4] {
    assert_eq!(picture.y.len(), picture.width * picture.height);
    let (cw, ch) = picture.chroma;
    assert_eq!((picture.u.len(), picture.v.len()), (cw * ch, cw * ch));
    corners_of(&picture.rgb(), picture.width, picture.height)
}

const SHOWN: [&str; 4] = ["red", "green", "blue", "yellow"];
const TURNED: [(&str, &str, Turn); 4] = [
    ("corners.mp4", "mp4", Turn::None),
    ("corners-90.mp4", "mp4", Turn::Quarter),
    ("corners-180.mp4", "mp4", Turn::Half),
    ("corners-270.mov", "mov", Turn::Back),
];

/// Each of the four turns: ten frames of 64 by 48 points, on the
/// same times, with the corners where they are shown.
#[test]
fn the_frames_of_a_video_as_they_are_shown() {
    for (name, format, turned) in TURNED {
        let mut video = Video::open(&kept(name), format).unwrap();
        assert_eq!((video.turn(), video.unturned()), (turned, false), "{name}");
        let mut times = Vec::new();
        while let Some(picture) = video.next(0) {
            assert_eq!((picture.width, picture.height), (64, 48), "{name}");
            assert_eq!(picture.chroma, (32, 24), "{name}");
            assert_eq!(corners(&picture), SHOWN, "{name} at {}", picture.time_ms);
            times.push(picture.time_ms);
        }
        let every: Vec<u64> = (0..10).map(|n| n * 100).collect();
        assert_eq!(times, every, "{name}");

        // a file that is open, read from where it is
        let file = std::fs::File::open(kept(name)).unwrap();
        let mut open = Video::of(file, format).unwrap();
        assert_eq!(corners(&open.next(500).unwrap()), SHOWN, "{name}");
    }
}

/// A picture that is turned by hand: the points of each plane go
/// where the turn says, also of a picture whose sides are odd.
#[test]
fn a_picture_that_is_turned() {
    let picture = || Picture {
        time_ms: 7,
        width: 3,
        height: 2,
        chroma: (2, 1),
        y: vec![1, 2, 3, 4, 5, 6],
        u: vec![7, 8],
        v: vec![9, 10],
        full: true,
    };
    let same = picture().turned(Turn::None);
    assert!(same == picture());
    let quarter = picture().turned(Turn::Quarter);
    assert_eq!((quarter.width, quarter.height), (2, 3));
    assert_eq!(quarter.chroma, (1, 2));
    assert_eq!(quarter.y, [4, 1, 5, 2, 6, 3]);
    assert_eq!((quarter.u, quarter.v), (vec![7, 8], vec![9, 10]));
    assert_eq!((quarter.time_ms, quarter.full), (7, true));
    let half = picture().turned(Turn::Half);
    assert_eq!((half.width, half.height, half.chroma), (3, 2, (2, 1)));
    assert_eq!(half.y, [6, 5, 4, 3, 2, 1]);
    assert_eq!((half.u, half.v), (vec![8, 7], vec![10, 9]));
    let back = picture().turned(Turn::Back);
    assert_eq!((back.width, back.height), (2, 3));
    assert_eq!(back.y, [3, 6, 2, 5, 1, 4]);
    assert_eq!((back.u, back.v), (vec![8, 7], vec![10, 9]));
    // a quarter and a quarter back is the picture
    assert!(picture().turned(Turn::Quarter).turned(Turn::Back) == picture());
}

/// What the matrix of a track says: the four turns, whatever the
/// size of its numbers, and nothing for a mirror or another angle;
/// and the matrices of the boxes of a file, of which one that ends
/// before it says gives none.
#[test]
fn the_turn_that_a_matrix_says() {
    let one = 1 << 16;
    let of = |a: i32, b: i32, c: i32, d: i32| turn(&[a, b, 0, c, d, 0, 0, 0, 1 << 30]);
    assert_eq!(of(one, 0, 0, one), Some(Turn::None));
    assert_eq!(of(0, one, -one, 0), Some(Turn::Quarter));
    assert_eq!(of(-one, 0, 0, -one), Some(Turn::Half));
    assert_eq!(of(0, -one, one, 0), Some(Turn::Back));
    assert_eq!(of(2 * one, 0, 0, 2 * one), Some(Turn::None));
    assert_eq!(of(-one, 0, 0, one), None);
    assert_eq!(of(one, 0, 0, -one), None);
    assert_eq!(of(46341, 46341, -46341, 46341), None);
    assert_eq!(of(0, 0, 0, 0), None);

    let bytes = std::fs::read(kept("corners-90.mp4")).unwrap();
    let at = bytes.windows(4).position(|w| w == b"moov").unwrap();
    let len = u32::from_be_bytes(bytes[at - 4..at].try_into().unwrap()) as usize;
    let moov = &bytes[at + 4..at - 4 + len];
    let found = matrices(moov);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, [0, one, 0, -one, 0, 0, 0, 0, 1 << 30]);
    for end in 0..moov.len() {
        // no reading past the end, whatever the bytes say
        let _ = matrices(&moov[..end]);
    }
    let header = moov.windows(4).position(|w| w == b"tkhd").unwrap();
    assert_eq!(matrices(&moov[..header + 40]), []);
    assert_eq!(matrices(b"\0\0\0\x08trak"), []);
}

/// A video that is shown as in a mirror is given as it is stored,
/// and says so; in the index of a directory it has its scene, and is
/// among the files of which a track is not read whole, on the run
/// that reads it and on one that reads nothing.
#[test]
fn a_video_that_is_shown_as_in_a_mirror() {
    let mut video = Video::open(&kept("corners-mirror.mp4"), "mp4").unwrap();
    assert_eq!((video.turn(), video.unturned()), (Turn::None, true));
    assert_eq!(corners(&video.next(0).unwrap()), SHOWN);

    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["corners-mirror.mp4", "corners-90.mp4"] {
        std::fs::copy(kept(name), dir.join(name)).unwrap();
    }
    let options = Options {
        model: Some("fake-images:64".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.records, done.skipped.len()), (2, 0));
    let said: Vec<(&str, &str, &str)> = done
        .incomplete
        .iter()
        .map(|i| (i.path.as_str(), i.track.as_str(), i.reason.as_str()))
        .collect();
    assert_eq!(said, [("corners-mirror.mp4", "pictures", NOT_TURNED)]);
    let again = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((again.unchanged, again.embedded), (2, 0));
    assert_eq!(again.incomplete, done.incomplete);
}

/// The width and the height that a file of PNG says.
fn size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

/// The scene of a video that is stored on its side is the picture as
/// it is shown, and the frame of that time is the same from the
/// file and from an index that was moved from its directory and
/// keeps the bytes of the video.
#[test]
fn the_scene_and_the_kept_frame_of_a_video_that_is_turned() {
    for (name, format, _) in TURNED {
        let mut video = Video::open(&kept(name), format).unwrap();
        let mut found = Vec::new();
        assert!(
            scenes(&mut video, None, &mut |scene| {
                found.push(scene);
                Ok(true)
            })
            .unwrap()
        );
        assert_eq!(found.len(), 1, "{name}");
        assert_eq!(size(&found[0].png), (64, 48), "{name}");
        let frame_ms = found[0].frame_ms;

        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(kept(name), dir.join(name)).unwrap();
        let options = Options {
            model: Some("fake-images:64".into()),
            store: Some(true),
            ..Default::default()
        };
        run(&dir, &options, &mut |_| {}).unwrap();
        let moved = top.path().join("moved.aildb");
        std::fs::rename(dir.join(".aildb"), &moved).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let index = Index::open(&moved).unwrap();
        let s = &index.segments()[0];
        let record = index.records(s).unwrap().get(0).unwrap().name.to_string();
        assert_eq!(record, format!("{name}:visual:0-1000"));
        let Kept::Video(mut of_index) = Video::kept(index, name, format, None).unwrap() else {
            panic!("{name}: the index keeps the video");
        };
        let shown = of_index.next(frame_ms).unwrap();
        assert_eq!(corners(&shown), SHOWN, "{name}");
        let mut of_file = Video::open(&kept(name), format).unwrap();
        assert!(of_file.next(frame_ms).as_ref() == Some(&shown), "{name}");
        assert_eq!(shown.time_ms, frame_ms, "{name}");
    }
}
