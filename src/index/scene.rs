//! The scenes of a video: a frame is looked at every half second, a
//! scene ends where what is shown is another thing, or after a few
//! seconds where a part of the picture is, and each scene is given
//! with its interval and one frame of it, as a picture of PNG that a
//! model of images embeds (`docs/media.md`).

use std::sync::atomic::{AtomicBool, Ordering};

use super::picture;
use super::video::{Picture, Video};
use crate::error::Result;

/// The time between two frames that are looked at.
pub const STEP_MS: u64 = 500;
/// A scene of this length ends where its picture is no longer the
/// one it began with, also without a cut.
pub const MOST_MS: u64 = 30_000;
/// The most points of a side of the picture that is given: a frame
/// of more is made smaller, its sides in their proportion.
pub const SIDE: usize = 768;
/// How far apart two frames that follow one another are across a
/// cut, how far a frame is from the first of its scene when the
/// scene has become another without one, and how near a frame is
/// to the first of a long scene when nothing has changed: of 0, the
/// same, to 1, nothing in common.
const CUT: f32 = 0.35;
const DRIFT: f32 = 0.5;
const SAME: f32 = 0.1;
/// The frame that is given of a scene that began at a cut, or with
/// the video, is the first that is looked at this long after its
/// beginning, since such a scene may begin within a change; that of
/// a shorter scene is its first.
const SETTLED_MS: u64 = 1000;
/// A scene of this length ends where a part of its picture is no
/// longer what the frame that is given of it has there: the window
/// of a picture that changes without a cut.
pub const WINDOW_MS: u64 = 2000;
/// The picture is looked at as this many parts each way, and a part
/// is another where the mean of its brightness, or of one of the
/// two planes of its colour, is this far from what it was, of the
/// range of a value.
const PARTS: usize = 8;
const PART: f32 = 0.05;
/// A frame shows another thing than the one that is given of its
/// scene where a part is this far from it, and that thing is gone
/// where no part is `PART` from it: between the two a part is told
/// neither to have changed nor to be as it was, so that what is
/// near one of them does not come and go at each frame.
const EVENT: f32 = 0.1;

/// How the scenes of a video are cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// The length after which a scene ends where a part of its
    /// picture has changed, or `None` for no such end: the scenes as
    /// the first reader of the pictures cut them, by the colours of
    /// the whole picture alone. It is what `make eval-media`
    /// measures other lengths by.
    pub window_ms: Option<u64>,
    /// Whether, with a window, a scene also ends before it where
    /// what was shown is gone, and the last scene of a video where
    /// what it shows at its end came, and so a scene before a cut.
    /// Without it a scene ends at a cut or at a window alone.
    pub brief: bool,
}

impl Default for Policy {
    fn default() -> Policy {
        Policy {
            window_ms: Some(WINDOW_MS),
            brief: true,
        }
    }
}

/// A scene of a video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// From when it is shown and until when, which is not of it, in
    /// milliseconds of the playing.
    pub start_ms: u64,
    pub end_ms: u64,
    /// The time of the frame that is given of it.
    pub frame_ms: u64,
    /// That frame, a file of PNG.
    pub png: Vec<u8>,
}

const BINS: usize = 16;

/// What a frame looks like, for telling it from another.
#[derive(Clone, Copy)]
struct Look {
    /// How many of its values are in each sixteenth of their range,
    /// for the brightness and the two planes of the colour, each as
    /// parts of one: where in the picture a value is, it does not
    /// say.
    whole: [f32; BINS * 3],
    /// The mean of each plane in each part of the picture, row
    /// after row, of 0 to 1.
    parts: [f32; PARTS * PARTS * 3],
}

fn look(picture: &Picture) -> Look {
    let mut whole = [0f32; BINS * 3];
    let mut parts = [0f32; PARTS * PARTS * 3];
    let (cw, ch) = picture.chroma;
    let planes = [
        (&picture.y, picture.width, picture.height),
        (&picture.u, cw, ch),
        (&picture.v, cw, ch),
    ];
    for (n, (plane, width, height)) in planes.into_iter().enumerate() {
        if width == 0 || height == 0 || plane.len() < width * height {
            continue;
        }
        let each = 1.0 / (width * height) as f32;
        let mut sums = [0u64; PARTS * PARTS];
        let mut counts = [0u64; PARTS * PARTS];
        for (row, values) in plane.chunks_exact(width).take(height).enumerate() {
            let down = row * PARTS / height * PARTS;
            for (column, value) in values.iter().enumerate() {
                whole[n * BINS + usize::from(*value) * BINS / 256] += each;
                let part = down + column * PARTS / width;
                sums[part] += u64::from(*value);
                counts[part] += 1;
            }
        }
        for (part, (sum, count)) in sums.iter().zip(&counts).enumerate() {
            // a part that no point of a small plane is in is 0 in
            // every frame of the video
            if *count > 0 {
                parts[n * PARTS * PARTS + part] = *sum as f32 / *count as f32 / 255.0;
            }
        }
    }
    Look { whole, parts }
}

/// How far apart two frames are by the colours of the whole
/// picture: half the sum of the differences of their parts, the
/// mean of the three planes.
fn apart(a: &Look, b: &Look) -> f32 {
    let differences = a.whole.iter().zip(&b.whole).map(|(a, b)| (a - b).abs());
    differences.sum::<f32>() / 6.0
}

/// Whether a part of the picture is further than `by` from what it
/// is in the other frame.
fn changed(a: &Look, b: &Look, by: f32) -> bool {
    a.parts
        .iter()
        .zip(&b.parts)
        .any(|(a, b)| (a - b).abs() > by)
}

/// Whether most parts of the picture are another thing in one
/// frame than in the other: a cut that the colours of the whole
/// picture do not say, as from white to black, which have the same
/// two planes of colour.
fn another(a: &Look, b: &Look) -> bool {
    let each = PARTS * PARTS;
    let parts = (0..each).filter(|part| {
        (0..3).any(|plane| {
            let at = plane * each + part;
            (a.parts[at] - b.parts[at]).abs() > EVENT
        })
    });
    parts.count() > each / 2
}

/// A picture as a file of PNG, with no side of more than `SIDE`
/// points: one of more is made smaller, each point the mean of
/// those it is made of.
pub fn png(frame: &Picture) -> Vec<u8> {
    let rgb = frame.rgb();
    let (width, height) = (frame.width, frame.height);
    let longer = width.max(height);
    if longer <= SIDE || width == 0 || height == 0 {
        return picture::written(width, height, &rgb);
    }
    let to = |side: usize| (side * SIDE / longer).max(1);
    let (w, h) = (to(width), to(height));
    let mut small = Vec::with_capacity(w * h * 3);
    for row in 0..h {
        let rows = row * height / h..((row + 1) * height / h).max(row * height / h + 1);
        for column in 0..w {
            let columns =
                column * width / w..((column + 1) * width / w).max(column * width / w + 1);
            let mut sums = [0u32; 3];
            for y in rows.clone() {
                for x in columns.clone() {
                    for (sum, value) in sums.iter_mut().zip(&rgb[(y * width + x) * 3..]) {
                        *sum += u32::from(*value);
                    }
                }
            }
            let count = (rows.len() * columns.len()) as u32;
            small.extend(sums.map(|sum| (sum / count) as u8));
        }
    }
    picture::written(w, h, &small)
}

/// A scene that has not ended.
struct Open {
    start_ms: u64,
    first: Look,
    last: Look,
    /// The frame that is given of it, and what it looks like.
    frame: Picture,
    given: Look,
    /// Whether that frame is the one it is to be: the first of a
    /// scene that began where a part of the picture changed, which
    /// may be all that shows what changed.
    settled: bool,
    /// The first frame after that one in which a part of the picture
    /// is another thing, and what it looks like: what the scene
    /// ends with if the picture is again as it was.
    event: Option<(Picture, Look)>,
}

impl Open {
    fn new(frame: Picture, looks: Look, settled: bool) -> Open {
        Open {
            start_ms: frame.time_ms,
            first: looks,
            last: looks,
            frame,
            given: looks,
            settled,
            event: None,
        }
    }

    fn ended(self, end_ms: u64) -> Scene {
        Scene {
            start_ms: self.start_ms,
            end_ms: end_ms.max(self.start_ms + 1),
            frame_ms: self.frame.time_ms,
            png: png(&self.frame),
        }
    }
}

/// The scenes of `video`, each given to `each` when it has ended,
/// which says whether to go on, as `Policy::default()` cuts them.
pub fn scenes(
    video: &mut Video,
    stop: Option<&AtomicBool>,
    each: &mut dyn FnMut(Scene) -> Result<bool>,
) -> Result<bool> {
    scenes_by(video, Policy::default(), stop, each)
}

/// The scenes of `video` as `policy` cuts them. A scene ends where a
/// frame is far from the one before it, a cut, or far from the first
/// of the scene, or after `MOST_MS` if the picture is no longer the
/// one the scene began with; and, by the window of the policy, after
/// that long where a part of the picture is no longer what the frame
/// that is given of the scene has there, so that what changes within
/// a shot has a frame each window, and a picture that stands still
/// is one scene, however long. With a window a scene also ends,
/// however short it is, where a part of the picture was another
/// thing and the picture is again what that frame has: at the first
/// frame that showed the other thing, which is the frame of the
/// scene that begins there, so that what is shown for less than a
/// window and is gone has a frame; and the last scene of a video
/// ends so too where such a frame is held when the video ends, and
/// a scene that ends at a cut, so that what is shown until the end
/// or until a cut has one. Three frames are held, the one
/// that is looked at, the one that is given of the scene and the one
/// that such a scene would begin with. `false` says
/// that `each` said to end, or `stop` did, which is asked before
/// each packet of the video.
pub fn scenes_by(
    video: &mut Video,
    policy: Policy,
    stop: Option<&AtomicBool>,
    each: &mut dyn FnMut(Scene) -> Result<bool>,
) -> Result<bool> {
    let mut open: Option<Open> = None;
    let mut from = 0;
    loop {
        if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
            return Ok(false);
        }
        let Ok(next) = video.next_until(from, stop) else {
            return Ok(false);
        };
        let Some(frame) = next else {
            break;
        };
        from = frame.time_ms + STEP_MS;
        let looks = look(&frame);
        let Some(scene) = &mut open else {
            open = Some(Open::new(frame, looks, false));
            continue;
        };
        let windowed = policy.window_ms.is_some() && policy.brief;
        // what was shown is gone: the scene ends where it came, and
        // this frame is looked at as one of the scene that began there
        if windowed
            && !changed(&scene.given, &looks, PART)
            && let Some((shown, its)) = scene.event.take()
        {
            let at = shown.time_ms;
            if let Some(ended) = open.replace(Open::new(shown, its, true))
                && !each(ended.ended(at))?
            {
                return Ok(false);
            }
        }
        let Some(scene) = &mut open else {
            continue;
        };
        let since = frame.time_ms - scene.start_ms;
        let from_first = apart(&scene.first, &looks);
        let cut = apart(&scene.last, &looks) > CUT
            || from_first > DRIFT
            || (since >= MOST_MS && from_first >= SAME)
            || (windowed && another(&scene.last, &looks));
        let window = policy
            .window_ms
            .is_some_and(|window| since >= window && changed(&scene.given, &looks, PART));
        if cut || window {
            let at = frame.time_ms;
            // what came before a cut and was there until it: the
            // scene ends where it came, and one from there to the
            // cut has its frame, since the scene after is of
            // another picture
            if cut && let Some((shown, its)) = scene.event.take() {
                let came = shown.time_ms;
                if let Some(ended) = open.replace(Open::new(shown, its, true))
                    && !each(ended.ended(came))?
                {
                    return Ok(false);
                }
            }
            if let Some(ended) = open.replace(Open::new(frame, looks, !cut))
                && !each(ended.ended(at))?
            {
                return Ok(false);
            }
            continue;
        }
        scene.last = looks;
        if !scene.settled && since >= SETTLED_MS {
            scene.frame = frame;
            scene.given = looks;
            scene.settled = true;
            // which is after what was held, and no frame of a scene
            // that ends there
            scene.event = None;
        } else if windowed && scene.event.is_none() && changed(&scene.given, &looks, EVENT) {
            scene.event = Some((frame, looks));
        }
    }
    let Some(mut last) = open else {
        return Ok(true);
    };
    // what came and is shown until the video ends: no later frame
    // says whether it stays, and no later scene would have it
    if let Some((shown, its)) = last.event.take() {
        let at = shown.time_ms;
        if !each(last.ended(at))? {
            return Ok(false);
        }
        last = Open::new(shown, its, true);
    }
    each(last.ended(video.ends_ms()))
}
