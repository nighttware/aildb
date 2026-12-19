//! What changes within a shot of a video: a scene ends after the
//! window where a part of the picture is another, though the colours
//! of the whole picture are the same, so that each thing that is
//! shown has a frame; the frame of each scene, by its points and its
//! time; a picture that stands still, which is one scene; and the
//! scenes without a window, as the first reader of the pictures cut
//! them. The videos are those of `tests/media`, which
//! `tools/media-fixtures.sh` wrote. No model is asked. The file is
//! compiled with the decoders (the feature `video`).
#![cfg(feature = "video")]

use std::path::{Path, PathBuf};

use aildb::index::scene::{Policy, STEP_MS, Scene, WINDOW_MS, scenes, scenes_by};
use aildb::index::video::Video;

fn kept(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/media")
        .join(name)
}

fn format(name: &str) -> &str {
    name.rsplit('.').next().unwrap()
}

/// The scenes of a video of `tests/media` by a policy: the
/// beginning, the end and the time of the frame of each.
fn by(name: &str, policy: Policy) -> Vec<(u64, u64, u64)> {
    let mut video = Video::open(&kept(name), format(name)).unwrap();
    let mut out: Vec<Scene> = Vec::new();
    assert!(
        scenes_by(&mut video, policy, None, &mut |scene| {
            out.push(scene);
            Ok(true)
        })
        .unwrap()
    );
    out.iter()
        .map(|s| (s.start_ms, s.end_ms, s.frame_ms))
        .collect()
}

fn of(name: &str) -> Vec<(u64, u64, u64)> {
    by(name, Policy::default())
}

const NONE: Policy = Policy { window_ms: None };

/// Which colour a point is, if it is one of these plainly.
fn named(colour: &[u8]) -> &'static str {
    match colour {
        [r, g, b] if *r > 180 && *g < 80 && *b < 80 => "red",
        [r, g, b] if *r < 80 && *g > 90 && *b < 80 => "green",
        [r, g, b] if *r < 80 && *g < 80 && *b > 180 => "blue",
        [r, g, b] if *r > 200 && *g > 200 && *b > 200 => "white",
        _ => "another",
    }
}

/// The colour of a point of the frame of a video that is shown at
/// a time, read from the file again.
fn point(name: &str, time_ms: u64, x: usize, y: usize) -> &'static str {
    let mut video = Video::open(&kept(name), format(name)).unwrap();
    let frame = video.next(time_ms).unwrap();
    assert_eq!(frame.time_ms, time_ms, "{name}");
    let rgb = frame.rgb();
    named(&rgb[(y * frame.width + x) * 3..][..3])
}

/// A square that is red for three seconds and blue for three, on a
/// white picture of which it is a sixteenth: a scene of each, with
/// a frame in which the square is of that colour, since the first
/// was of a window and more when the square became another. Without a window
/// it is one scene, whose frame is red.
#[test]
fn a_part_of_the_picture_that_changes_has_a_frame() {
    assert_eq!(WINDOW_MS, 2000);
    let found = of("square.mp4");
    assert_eq!(found, [(0, 3000, 1000), (3000, 6000, 3000)]);
    assert_eq!(point("square.mp4", found[0].2, 160, 120), "red");
    assert_eq!(point("square.mp4", found[1].2, 160, 120), "blue");
    assert_eq!(point("square.mp4", found[1].2, 10, 10), "white");
    assert_eq!(by("square.mp4", NONE), [(0, 6000, 1000)]);
    // the scenes that are scenes by the colours of the whole picture
    // are the same with a window
    for name in ["scenes.mp4", "silent.mov"] {
        let cut = [(0, 2000, 1000), (2000, 4000, 3000), (4000, 6000, 5000)];
        assert_eq!(of(name), cut, "{name}");
        assert_eq!(by(name, NONE), cut, "{name}");
    }
}

/// A square that is there for a second of eight: the scene before
/// it, one that begins with it and whose frame has it, of a window,
/// and what is left.
#[test]
fn what_is_shown_for_a_second() {
    let found = of("brief.mp4");
    assert_eq!(
        found,
        [(0, 4000, 1000), (4000, 6000, 4000), (6000, 8000, 6000)]
    );
    assert_eq!(point("brief.mp4", found[0].2, 40, 40), "white");
    assert_eq!(point("brief.mp4", found[1].2, 40, 40), "green");
    assert_eq!(point("brief.mp4", found[2].2, 40, 40), "white");
    assert_eq!(by("brief.mp4", NONE), [(0, 8000, 1000)]);
}

/// A square that is there for seven tenths of a second, before its
/// scene is as long as a window, and is gone at the next frame that
/// is looked at: the scene ends where the square came, and the one
/// that begins there has the frame with it, wherever in the window
/// that is. Without a window no frame has it.
#[test]
fn what_is_gone_before_the_window() {
    // in the frame at half a second, before the frame of the scene
    // is the one it is to be
    let found = of("passing-200.mp4");
    assert_eq!(found, [(0, 500, 0), (500, 2500, 500), (2500, 8000, 2500)]);
    // at a second, which is the frame that is given of the first
    // scene of a video
    let at_one = of("passing-700.mp4");
    assert_eq!(at_one, [(0, 2000, 1000), (2000, 8000, 2000)]);
    // and at a second and a half, after it
    let later = of("passing-1200.mp4");
    assert_eq!(
        later,
        [(0, 1500, 1000), (1500, 3500, 1500), (3500, 8000, 3500)]
    );
    for (name, found, with) in [
        ("passing-200.mp4", &found, 1),
        ("passing-700.mp4", &at_one, 0),
        ("passing-1200.mp4", &later, 1),
    ] {
        for (n, scene) in found.iter().enumerate() {
            let colour = if n == with { "green" } else { "white" };
            assert_eq!(point(name, scene.2, 40, 40), colour, "{name} {scene:?}");
            assert_eq!(point(name, scene.2, 100, 100), "white", "{name}");
            assert!(scene.0 <= scene.2 && scene.2 < scene.1, "{name} {scene:?}");
            assert!(n == 0 || found[n - 1].1 == scene.0, "{name} {found:?}");
        }
        assert_eq!(by(name, NONE), [(0, 8000, 1000)], "{name}");
        // a longer window has the frame too, and ends the scene of
        // the square a window after it began
        let long = by(
            name,
            Policy {
                window_ms: Some(5000),
            },
        );
        assert_eq!(long[with].2, found[with].2, "{name}");
        assert_eq!(point(name, long[with].2, 40, 40), "green", "{name}");
    }
    // what changes slowly and what stands still have no more scenes
    // for it: none is ended before its window
    assert_eq!(of("fade.mp4").len(), 5);
    assert_eq!(of("moved.mp4").len(), 2);
    assert_eq!(of("still.webm").len(), 1);
}

/// A square that goes from the left to the right: the picture has
/// the same colours, and is another.
#[test]
fn what_moves_with_the_same_colours() {
    let found = of("moved.mp4");
    assert_eq!(found, [(0, 4000, 1000), (4000, 8000, 4000)]);
    assert_eq!(point("moved.mp4", found[0].2, 30, 60), "red");
    assert_eq!(point("moved.mp4", found[0].2, 130, 60), "white");
    assert_eq!(point("moved.mp4", found[1].2, 30, 60), "white");
    assert_eq!(point("moved.mp4", found[1].2, 130, 60), "red");
    assert_eq!(by("moved.mp4", NONE), [(0, 8000, 1000)]);
}

/// A square that goes from black to white in ten seconds, with no
/// cut: a scene each window, the last one shorter, and none after
/// the end of the video. The window is what the policy says.
#[test]
fn what_changes_slowly_is_cut_each_window() {
    assert_eq!(
        of("fade.mp4"),
        [
            (0, 2000, 1000),
            (2000, 4000, 2000),
            (4000, 6000, 4000),
            (6000, 8000, 6000),
            (8000, 10_000, 8000)
        ]
    );
    let each = |window_ms: u64| {
        by(
            "fade.mp4",
            Policy {
                window_ms: Some(window_ms),
            },
        )
    };
    assert_eq!(
        each(3000),
        [
            (0, 3000, 1000),
            (3000, 6000, 3000),
            (6000, 9000, 6000),
            (9000, 10_000, 9000)
        ]
    );
    assert_eq!(each(5000), [(0, 5000, 1000), (5000, 10_000, 5000)]);
    let short = each(1000);
    assert_eq!(short.len(), 10);
    assert_eq!((short[0], short[9]), ((0, 1000, 0), (9000, 10_000, 9000)));
    // in half a second the square is not yet another, by what a
    // part is told to have changed by: the shortest window ends a
    // scene each second, and not at each frame that is looked at
    assert_eq!(STEP_MS, 500);
    assert_eq!(each(1), short);
    assert_eq!(by("fade.mp4", NONE), [(0, 10_000, 1000)]);
    // the scenes are one after the other, and each has its frame
    for found in [of("fade.mp4"), each(3000), each(1000), each(1)] {
        for (n, scene) in found.iter().enumerate() {
            assert!(scene.0 <= scene.2 && scene.2 < scene.1, "{scene:?}");
            assert!(n == 0 || found[n - 1].1 == scene.0, "{found:?}");
        }
    }
}

/// Frames that are not a fixed time apart: the times are those the
/// file says of each frame, and not the count of the frames.
#[test]
fn the_scenes_of_frames_that_are_not_evenly_apart() {
    let found = of("uneven.mkv");
    assert_eq!(found, [(0, 3000, 1000), (3000, 9100, 3000)]);
    assert_eq!(point("uneven.mkv", 3000, 130, 60), "red");
    assert_eq!(point("uneven.mkv", 2900, 130, 60), "white");
}

/// A picture that stands still for 65 seconds is one scene, with a
/// window as without one.
#[test]
fn a_picture_that_stands_still_has_no_window() {
    for policy in [Policy::default(), NONE, Policy { window_ms: Some(1) }] {
        assert_eq!(by("still.webm", policy), [(0, 65_000, 1000)]);
    }
    // and `scenes` is the usual policy
    let mut video = Video::open(&kept("square.mp4"), "mp4").unwrap();
    let mut count = 0;
    scenes(&mut video, None, &mut |_| {
        count += 1;
        Ok(true)
    })
    .unwrap();
    assert_eq!(count, 2);
}
