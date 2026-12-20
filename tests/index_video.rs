//! The pictures of a video: the frames of its track that can be
//! decoded, in the order they are shown and each with its time, for
//! H.264 and VP9 in the containers that have them; the track of a
//! codec that is not read; and a file that is cut. The videos are
//! those of `tests/media`, which `tools/media-fixtures.sh` wrote. The
//! file is compiled with the decoders (the feature `video`).
#![cfg(feature = "video")]

use std::path::{Path, PathBuf};

use aildb::index::audio::{Sound, Track};
use aildb::index::video::{Picture, Video};

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

/// The colour of the middle of a picture, as red, green and blue.
fn middle(picture: &Picture) -> [u8; 3] {
    let rgb = picture.rgb();
    assert_eq!(rgb.len(), picture.width * picture.height * 3);
    let at = (picture.height / 2 * picture.width + picture.width / 2) * 3;
    [rgb[at], rgb[at + 1], rgb[at + 2]]
}

/// Which of red, green and blue a colour is, if it is one of them
/// plainly.
fn named(colour: [u8; 3]) -> &'static str {
    match colour {
        [r, g, b] if r > 180 && g < 80 && b < 80 => "red",
        [r, g, b] if r < 80 && g > 180 && b < 80 => "green",
        [r, g, b] if r < 80 && g < 80 && b > 180 => "blue",
        _ => "another",
    }
}

/// Sixty frames of 64 by 48 points, one each tenth of a second in
/// the order they are shown, two seconds red, two green and two
/// blue: of H.264 in which a frame is made of one shown after it,
/// of H.264 without such frames, and of VP9. The first frame of a
/// file of Matroska is at 23 ms, where ffmpeg put it for the sound
/// beside it, and `ffprobe` says the same times.
#[test]
fn the_frames_of_each_codec_on_their_time() {
    for (name, format, codec, first) in [
        ("scenes.mp4", "mp4", "h264", 0),
        ("scenes.mkv", "mkv", "h264", 23),
        ("silent.mov", "mov", "h264", 0),
        ("scenes.webm", "webm", "vp9", 23),
    ] {
        let mut video = Video::open(&kept(name), format).unwrap();
        assert_eq!(
            video.tracks(),
            [Track {
                kind: "video",
                codec: codec.to_string(),
                read: true,
            }],
            "{name}"
        );
        let mut times = Vec::new();
        while let Some(picture) = video.next(0) {
            assert_eq!((picture.width, picture.height), (64, 48), "{name}");
            assert_eq!(picture.chroma, (32, 24), "{name}");
            let colour = match picture.time_ms {
                0..2000 => "red",
                2000..4000 => "green",
                _ => "blue",
            };
            assert_eq!(
                named(middle(&picture)),
                colour,
                "{name} at {}: {:?}",
                picture.time_ms,
                middle(&picture)
            );
            times.push(picture.time_ms);
        }
        let every: Vec<u64> = (0..60).map(|n| first + n * 100).collect();
        assert_eq!(times, every, "{name}");
        assert_eq!((video.unread(), video.cut()), (0, None), "{name}");
        // nothing more comes once it has ended
        assert!(video.next(0).is_none());
    }
}

/// A frame is asked for by its time: the first that is shown then
/// or after, and the frames before it are not given.
#[test]
fn the_frame_of_a_time() {
    for (name, format, first) in [("scenes.mp4", "mp4", 0), ("scenes.webm", "webm", 23)] {
        let mut video = Video::open(&kept(name), format).unwrap();
        let mut seen = Vec::new();
        for from in [0, 950, 1000, 2530, 2530, 5900] {
            let picture = video.next(first + from).unwrap();
            seen.push(picture.time_ms - first);
        }
        // one that was given is not given again
        assert_eq!(seen, [0, 1000, 1100, 2600, 2700, 5900], "{name}");
        assert!(video.next(0).is_none(), "{name}");
        let mut video = Video::open(&kept(name), format).unwrap();
        assert!(video.next(6000).is_none(), "{name}");
    }
}

/// The colours of a picture from its three planes, for values of
/// 16 to 235 and of 0 to 255.
#[test]
fn a_picture_as_red_green_and_blue() {
    let picture = |y: u8, u: u8, v: u8, full: bool| Picture {
        time_ms: 0,
        width: 3,
        height: 3,
        chroma: (2, 2),
        y: vec![y; 9],
        u: vec![u; 4],
        v: vec![v; 4],
        full,
    };
    let all = |p: Picture| {
        let rgb = p.rgb();
        assert_eq!(rgb.len(), 27);
        assert!(rgb.chunks(3).all(|c| c == &rgb[..3]));
        [rgb[0], rgb[1], rgb[2]]
    };
    assert_eq!(all(picture(16, 128, 128, false)), [0, 0, 0]);
    assert_eq!(all(picture(235, 128, 128, false)), [255, 255, 255]);
    assert_eq!(all(picture(126, 128, 128, false)), [128, 128, 128]);
    assert_eq!(all(picture(0, 128, 128, true)), [0, 0, 0]);
    assert_eq!(all(picture(128, 128, 128, true)), [128, 128, 128]);
    // red, as BT.601 has it
    assert_eq!(named(all(picture(81, 90, 240, false))), "red");
    assert_eq!(named(all(picture(145, 54, 34, false))), "green");
    assert_eq!(named(all(picture(41, 240, 110, false))), "blue");
    assert_eq!(named(all(picture(76, 85, 255, true))), "red");
}

/// A track of VP8 is listed and not read, and a recording has no
/// pictures: each is said. The sound of a video is read by the
/// reader of the sound, which lists the track of the pictures with
/// its codec.
#[test]
fn what_has_no_pictures_that_are_read() {
    let why = |name: &str, format: &str| match Video::open(&kept(name), format) {
        Ok(_) => panic!("{name} was opened"),
        Err(why) => why,
    };
    assert_eq!(
        why("vp8.webm", "webm"),
        "its pictures are of a codec that is not read: vp8"
    );
    assert_eq!(why("words.mp3", "mp3"), "it has no track of pictures");
    assert!(why("none.mp4", "mp4").starts_with("it cannot be opened: "));

    let sound = Sound::open(&kept("scenes.mp4"), "mp4").unwrap();
    let listed: Vec<(&str, &str, bool)> = sound
        .tracks()
        .iter()
        .map(|t| (t.kind, t.codec.as_str(), t.read))
        .collect();
    assert_eq!(listed, [("video", "h264", false), ("audio", "aac", true)]);
    let silent = match Sound::open(&kept("silent.mov"), "mov") {
        Ok(_) => panic!("a video without a sound gave one"),
        Err(why) => why,
    };
    assert_eq!(silent, "it has no track of sound");
}

/// A video that is cut gives no frame, and says why: the readers
/// of MP4 and of Matroska do not read a file whose data end before
/// its container says, the first when it is asked for a packet and
/// the second when the file is opened.
#[test]
fn a_video_that_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let cut = |name: &str, format: &str| {
        let whole = std::fs::read(kept(name)).unwrap();
        let file = dir.path().join(name);
        std::fs::write(&file, &whole[..whole.len() * 3 / 5]).unwrap();
        let mut video = Video::open(&file, format)?;
        let mut frames = 0;
        while video.next(0).is_some() {
            frames += 1;
        }
        Ok::<_, String>((frames, video.cut().map(str::to_string)))
    };
    let (frames, why) = cut("scenes.mp4", "mp4").unwrap();
    assert_eq!(frames, 0);
    assert!(why.is_some_and(|why| why.contains("isomp4")));
    for (name, format) in [("scenes.webm", "webm"), ("scenes.mkv", "mkv")] {
        let why = cut(name, format).unwrap_err();
        assert!(
            why.starts_with(&format!("it cannot be read as a file of {format}: ")),
            "{name}: {why}"
        );
    }
}
