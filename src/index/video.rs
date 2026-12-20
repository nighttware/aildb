//! The pictures of a video: its container read by the crate
//! `symphonia` and the frames of its first track that can be decoded
//! given one at a time, in the order they are shown, each with its
//! time of the playing and as it is shown, turned where its file
//! says so (`docs/media.md`). H.264 is decoded by
//! OpenH264 (the crate `openh264`, which compiles it) and VP9 by
//! libvpx (the crate `sk-vpx-sys`, which compiles its decoder); no
//! other source calls either.

use std::collections::{BTreeSet, VecDeque};
use std::path::Path;

use openh264::OpenH264API;
use openh264::decoder::{DecodedYUV, Decoder as H264, DecoderConfig, Flush};
use openh264::formats::YUVSource;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::video::well_known::{CODEC_ID_H264, CODEC_ID_VP9};
use symphonia::core::formats::FormatReader;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::units::TimeBase;

use super::audio::{Track, video_codec};
use super::{NotKept, Original as Bytes, original_until};
use crate::store::Index;

/// A frame of a video: its three planes of 8 bits, the brightness
/// of each point and the two of the colour, which have one value
/// for two points each way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// When it is shown, in milliseconds of the playing.
    pub time_ms: u64,
    pub width: usize,
    pub height: usize,
    /// The width and the height of the two planes of the colour.
    pub chroma: (usize, usize),
    /// `width * height` values, row after row.
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    /// Whether the values are of 0 to 255, and not of 16 to 235.
    pub full: bool,
}

impl Picture {
    /// The picture as red, green and blue, three bytes a point, row
    /// after row, by the numbers of BT.601.
    pub fn rgb(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height * 3);
        let (cw, ch) = self.chroma;
        for row in 0..self.height {
            let crow = (row / 2).min(ch.saturating_sub(1));
            for column in 0..self.width {
                let at = crow * cw + (column / 2).min(cw.saturating_sub(1));
                let y = i32::from(self.y[row * self.width + column]);
                let u = i32::from(self.u.get(at).copied().unwrap_or(128)) - 128;
                let v = i32::from(self.v.get(at).copied().unwrap_or(128)) - 128;
                // in parts of 1024
                let (y, to) = match self.full {
                    true => (y * 1024, [1436, -352, -731, 1815]),
                    false => ((y - 16) * 1192, [1634, -401, -832, 2066]),
                };
                let part = |n: i32| ((y + n + 512) >> 10).clamp(0, 255) as u8;
                out.push(part(to[0] * v));
                out.push(part(to[1] * u + to[2] * v));
                out.push(part(to[3] * u));
            }
        }
        out
    }
}

/// By how many quarters a picture is turned with the clock to be
/// shown: what the track of a file of MP4 or of QuickTime says of
/// its pictures, which a telephone that is held upright stores on
/// their side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// As it is stored.
    None,
    /// A quarter with the clock.
    Quarter,
    Half,
    /// A quarter against the clock.
    Back,
}

/// What `Video::unturned` says of a file whose pictures are shown
/// by something that is no quarter turn.
pub const NOT_TURNED: &str = "its pictures are shown by a transform that is no quarter turn, and are read as they are stored";

/// The turn that the matrix of the header of a track says (ISO
/// 14496-12, 8.3.2: nine numbers of which the first, the second,
/// the fourth and the fifth are where a point goes), or nothing for
/// one that is no turn by quarters: a mirror, or another angle. The
/// size of the numbers is not looked at, since a matrix that makes
/// the picture larger turns it all the same.
pub fn turn(matrix: &[i32; 9]) -> Option<Turn> {
    let sign = |n: i32| n.signum();
    match (
        sign(matrix[0]),
        sign(matrix[1]),
        sign(matrix[3]),
        sign(matrix[4]),
    ) {
        (1, 0, 0, 1) => Some(Turn::None),
        (0, 1, -1, 0) => Some(Turn::Quarter),
        (-1, 0, 0, -1) => Some(Turn::Half),
        (0, -1, 1, 0) => Some(Turn::Back),
        _ => None,
    }
}

/// A plane of `width` values a row and `height` rows, turned.
fn turned_plane(from: &[u8], width: usize, height: usize, turn: Turn) -> Vec<u8> {
    if from.len() < width * height {
        return from.to_vec();
    }
    let mut out = Vec::with_capacity(width * height);
    match turn {
        Turn::None => out.extend_from_slice(&from[..width * height]),
        // the row at the bottom becomes the column on the left
        Turn::Quarter => {
            for row in 0..width {
                for column in 0..height {
                    out.push(from[(height - 1 - column) * width + row]);
                }
            }
        }
        Turn::Half => out.extend(from[..width * height].iter().rev()),
        Turn::Back => {
            for row in 0..width {
                for column in 0..height {
                    out.push(from[column * width + (width - 1 - row)]);
                }
            }
        }
    }
    out
}

impl Picture {
    /// The picture as it is shown after the turn.
    pub fn turned(self, turn: Turn) -> Picture {
        if turn == Turn::None {
            return self;
        }
        let side = matches!(turn, Turn::Quarter | Turn::Back);
        let (cw, ch) = self.chroma;
        Picture {
            time_ms: self.time_ms,
            width: if side { self.height } else { self.width },
            height: if side { self.width } else { self.height },
            chroma: if side { (ch, cw) } else { (cw, ch) },
            y: turned_plane(&self.y, self.width, self.height, turn),
            u: turned_plane(&self.u, cw, ch, turn),
            v: turned_plane(&self.v, cw, ch, turn),
            full: self.full,
        }
    }
}

/// The most boxes that are looked at for the headers of the tracks,
/// and the most bytes of the box that has them that are read.
const BOXES: usize = 4096;
const MOST_HEADERS: u64 = 64 << 20;

/// The header of a box at `at`: its kind, where what it holds
/// begins and where it ends, which is not after `end`.
fn boxed(bytes: &[u8], at: usize, end: usize) -> Option<([u8; 4], usize, usize)> {
    let head = bytes.get(at..at.checked_add(8)?)?;
    let kind = [head[4], head[5], head[6], head[7]];
    let (from, len) = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
        0 => (at + 8, end - at),
        1 => {
            let long = bytes.get(at + 8..at.checked_add(16)?)?;
            let len = u64::from_be_bytes(long.try_into().ok()?);
            (at + 16, usize::try_from(len).ok()?)
        }
        n => (at + 8, n as usize),
    };
    let to = at.checked_add(len)?;
    (to <= end && from <= to).then_some((kind, from, to))
}

/// The number and the matrix of each track that the bytes of a box
/// `moov` have, in their order.
pub fn matrices(moov: &[u8]) -> Vec<(u32, [i32; 9])> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some((kind, from, to)) = boxed(moov, at, moov.len()) {
        at = to;
        if &kind != b"trak" {
            continue;
        }
        let mut inner = from;
        while let Some((kind, from, to)) = boxed(moov, inner, at) {
            inner = to;
            if &kind != b"tkhd" {
                continue;
            }
            let header = &moov[from..to];
            // the version, then two times, the number, and a
            // length, of 4 or of 8 bytes each by the version
            let (id, rest) = match header.first() {
                Some(0) => (12, 36),
                Some(1) => (20, 48),
                _ => continue,
            };
            let number = |at: usize| -> Option<[u8; 4]> { header.get(at..at + 4)?.try_into().ok() };
            let Some(track) = number(id).map(u32::from_be_bytes) else {
                continue;
            };
            let mut matrix = [0i32; 9];
            let whole = matrix.iter_mut().enumerate().all(|(n, value)| {
                number(rest + 4 + n * 4)
                    .map(|bytes| *value = i32::from_be_bytes(bytes))
                    .is_some()
            });
            if whole {
                out.push((track, matrix));
            }
        }
    }
    out
}

/// The matrices of the tracks of a file of MP4 or of QuickTime that
/// is read from where it is, and is left there: nothing for a file
/// that is no such file, or whose boxes end before they say.
fn headers(source: &mut dyn MediaSource) -> Vec<(u32, [i32; 9])> {
    use std::io::{Read, SeekFrom};
    let Ok(start) = source.stream_position() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut at = start;
    for _ in 0..BOXES {
        let mut head = [0u8; 16];
        if source.seek(SeekFrom::Start(at)).is_err() || source.read_exact(&mut head[..8]).is_err() {
            break;
        }
        let (mut len, mut skip) = (
            u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]])),
            8,
        );
        if len == 1 {
            if source.read_exact(&mut head[8..]).is_err() {
                break;
            }
            len = u64::from_be_bytes([
                head[8], head[9], head[10], head[11], head[12], head[13], head[14], head[15],
            ]);
            skip = 16;
        }
        if &head[4..8] == b"moov" {
            // to the end of the file where the box says no length
            let inside = match len {
                0 => MOST_HEADERS,
                _ => len.saturating_sub(skip).min(MOST_HEADERS),
            };
            let mut moov = Vec::new();
            if Read::take(&mut *source, inside)
                .read_to_end(&mut moov)
                .is_ok()
            {
                found = matrices(&moov);
            }
            break;
        }
        if len < skip {
            break;
        }
        let Some(next) = at.checked_add(len) else {
            break;
        };
        at = next;
    }
    let _ = source.seek(SeekFrom::Start(start));
    found
}

/// A plane of `width` values a row and `height` rows, taken from
/// rows that are `stride` bytes apart; zeros where the bytes end
/// before it does.
fn plane(from: &[u8], stride: usize, width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * height);
    for row in 0..height {
        match from.get(row * stride..row * stride + width) {
            Some(values) => out.extend_from_slice(values),
            None => out.resize(out.len() + width, 0),
        }
    }
    out
}

/// A frame that OpenH264 gave, as a picture.
fn of_h264(yuv: &DecodedYUV, time_ms: u64) -> Picture {
    let (width, height) = yuv.dimensions();
    let chroma = yuv.dimensions_uv();
    let strides = yuv.strides();
    Picture {
        time_ms,
        width,
        height,
        chroma,
        y: plane(yuv.y(), strides.0, width, height),
        u: plane(yuv.u(), strides.1, chroma.0, chroma.1),
        v: plane(yuv.v(), strides.2, chroma.0, chroma.1),
        full: false,
    }
}

/// The length of the length that is before each unit of a packet of
/// H.264 in a file, and the units that are before every packet, the
/// parameters of the sequence and of the picture, as a decoder takes
/// them, each after `00 00 00 01`: what the record of the
/// configuration of the track says (ISO 14496-15). Nothing for a
/// record that ends before what it says.
fn configuration(record: &[u8]) -> Option<(usize, Vec<u8>)> {
    let length = usize::from(record.get(4)? & 3) + 1;
    let mut out = Vec::new();
    let mut at = 6;
    let mut units = |count: usize, at: &mut usize| -> Option<()> {
        for _ in 0..count {
            let n = usize::from(u16::from_be_bytes([
                *record.get(*at)?,
                *record.get(*at + 1)?,
            ]));
            out.extend([0, 0, 0, 1]);
            out.extend(record.get(*at + 2..*at + 2 + n)?);
            *at += 2 + n;
        }
        Some(())
    };
    units(usize::from(record.get(5)? & 31), &mut at)?;
    let pictures = usize::from(*record.get(at)?);
    at += 1;
    units(pictures, &mut at)?;
    Some((length, out))
}

/// A packet of H.264 as a file has it, each unit after its length,
/// as a decoder takes it, each after `00 00 00 01`. A unit that
/// would end after the packet does is left out with what follows.
fn units(packet: &[u8], length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(packet.len() + 16);
    let mut at = 0;
    while let Some(head) = packet.get(at..at + length) {
        let n = head.iter().fold(0usize, |n, b| n << 8 | usize::from(*b));
        at += length;
        let Some(unit) = at.checked_add(n).and_then(|end| packet.get(at..end)) else {
            break;
        };
        out.extend([0, 0, 0, 1]);
        out.extend(unit);
        at += n;
    }
    out
}

enum Decoder {
    H264 {
        decoder: Box<H264>,
        /// The bytes of the length before each unit of a packet.
        length: usize,
    },
    Vp9(Box<sk_vpx_sys::Decoder>),
}

/// The pictures of a file that is open: the frames of its first
/// track that has a decoder.
pub struct Video {
    reader: Box<dyn FormatReader>,
    decoder: Decoder,
    track: u32,
    base: Option<TimeBase>,
    tracks: Vec<Track>,
    /// The times of the packets that were given to the decoder and
    /// whose frame it has not given yet, each with its number among
    /// them: a decoder gives the frames in the order they are shown,
    /// which is that of their times and not that of their packets.
    times: BTreeSet<(u64, u64)>,
    fed: u64,
    /// The frames that the decoder gave together.
    ready: VecDeque<Picture>,
    /// The times of the last frame that the decoder gave and of
    /// the one before it.
    shown: (Option<u64>, Option<u64>),
    unread: u64,
    cut: Option<String>,
    ended: bool,
    /// How each frame is turned to be shown, and whether the file
    /// says something of it that is no turn.
    turn: Turn,
    unturned: bool,
}

/// What `Video::next_until` gives of a reading that was told to
/// end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// What `Video::kept` gives.
pub enum Kept {
    /// The video, read from the bytes that the index keeps.
    Video(Box<Video>),
    /// The index has not the bytes of the path, and why.
    NotKept(NotKept),
    /// It has them, and they have no pictures that are read: why.
    Unread(String),
    /// It was told to end before the bytes were summed.
    Stopped,
}

/// The bytes that an index keeps of a file, as a file that is read
/// and sought in: the index is held, and the bytes are asked of it
/// at each reading, where it is mapped.
struct Original {
    index: Index,
    path: String,
    at: u64,
    len: u64,
}

impl std::io::Read for Original {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        // the index had them when they were summed, and is the same
        // mapping since; nothing is read of one that has them not
        let bytes = self
            .index
            .attachment(&self.path)
            .ok()
            .flatten()
            .unwrap_or(&[]);
        let from = usize::try_from(self.at)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let n = out.len().min(bytes.len() - from);
        out[..n].copy_from_slice(&bytes[from..from + n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl std::io::Seek for Original {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            std::io::SeekFrom::Start(at) => Some(at),
            std::io::SeekFrom::End(by) => self.len.checked_add_signed(by),
            std::io::SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        match at {
            Some(at) => {
                self.at = at;
                Ok(at)
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "a place before the first byte",
            )),
        }
    }
}

impl MediaSource for Original {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// What `Video::open` says of a file that has no pictures, which
/// is no part of it that is not read.
pub const NO_PICTURES: &str = "it has no track of pictures";

impl Video {
    /// The file `file`, of the format `format`, or why it has no
    /// pictures that are read.
    pub fn open(file: &Path, format: &str) -> Result<Video, String> {
        let source = std::fs::File::open(file).map_err(|e| format!("it cannot be opened: {e}"))?;
        Video::of(source, format)
    }

    /// A file that is open, read from where it is: for whoever has
    /// looked at the file, as at its sum, and is to have the frames
    /// of that file and of no other that takes its name meanwhile.
    pub fn of(file: std::fs::File, format: &str) -> Result<Video, String> {
        Video::from(Box::new(file), format)
    }

    /// The video that the index of a directory keeps the bytes of
    /// as `path`, read from where the index is mapped, with no file
    /// of the directory and none of the bytes copied: so an index
    /// that was moved has the frames of its videos. The bytes are
    /// summed first, as `index::original` sums them, and `stop` ends
    /// that. The index is held while the video is.
    pub fn kept(
        index: Index,
        path: &str,
        format: &str,
        stop: Option<&std::sync::atomic::AtomicBool>,
    ) -> crate::error::Result<Kept> {
        let len = match original_until(&index, path, stop)? {
            None => return Ok(Kept::Stopped),
            Some(Bytes::NotKept(why)) => return Ok(Kept::NotKept(why)),
            Some(Bytes::Kept(bytes)) => bytes.len() as u64,
        };
        let source = Original {
            index,
            path: path.to_string(),
            at: 0,
            len,
        };
        Ok(match Video::from(Box::new(source), format) {
            Ok(video) => Kept::Video(Box::new(video)),
            Err(why) => Kept::Unread(why),
        })
    }

    fn from(mut source: Box<dyn MediaSource>, format: &str) -> Result<Video, String> {
        // the boxes of a file of MP4 or of QuickTime say how its
        // pictures are turned, which the reader of the container
        // does not give
        let shown = match format {
            "mp4" | "mov" => headers(source.as_mut()),
            _ => Vec::new(),
        };
        let mut hint = Hint::new();
        hint.with_extension(format);
        let stream = MediaSourceStream::new(source, Default::default());
        let reader = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .map_err(|e| format!("it cannot be read as a file of {format}: {e}"))?;
        let mut tracks = Vec::new();
        let mut chosen = None;
        for track in reader.tracks() {
            let Some(CodecParameters::Video(params)) = &track.codec_params else {
                continue;
            };
            let made = match (&chosen, params.codec) {
                (Some(_), _) => None,
                (None, CODEC_ID_H264) => params
                    .extra_data
                    .iter()
                    .find_map(|extra| configuration(&extra.data))
                    .and_then(|(length, parameters)| {
                        // a frame is given when the frames that are
                        // shown before it were, and not as soon as
                        // it is decoded, which loses those
                        let config = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
                        let mut decoder =
                            H264::with_api_config(OpenH264API::from_source(), config).ok()?;
                        // the parameters alone give no frame
                        let _ = decoder.decode(&parameters);
                        Some(Decoder::H264 {
                            decoder: Box::new(decoder),
                            length,
                        })
                    }),
                (None, CODEC_ID_VP9) => sk_vpx_sys::Decoder::new()
                    .ok()
                    .map(|decoder| Decoder::Vp9(Box::new(decoder))),
                _ => None,
            };
            tracks.push(Track {
                kind: "video",
                codec: video_codec(params.codec),
                read: made.is_some(),
            });
            if let Some(decoder) = made {
                chosen = Some((decoder, track.id, track.time_base));
            }
        }
        let Some((decoder, track, base)) = chosen else {
            let codecs: Vec<&str> = tracks.iter().map(|t| t.codec.as_str()).collect();
            return Err(match codecs.is_empty() {
                true => NO_PICTURES.to_string(),
                false => format!(
                    "its pictures are of a codec that is not read: {}",
                    codecs.join(", ")
                ),
            });
        };
        let matrix = shown.iter().find(|(id, _)| *id == track).map(|t| &t.1);
        let turned = matrix.map(turn);
        Ok(Video {
            turn: turned.flatten().unwrap_or(Turn::None),
            unturned: turned == Some(None),
            reader,
            decoder,
            track,
            base,
            tracks,
            times: BTreeSet::new(),
            fed: 0,
            ready: VecDeque::new(),
            shown: (None, None),
            unread: 0,
            cut: None,
            ended: false,
        })
    }

    /// The tracks of pictures of the file, in their order.
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// The packets of the track that could not be decoded: each is
    /// a frame that is not given.
    pub fn unread(&self) -> u64 {
        self.unread
    }

    /// By how much each frame was turned to be given as it is
    /// shown.
    pub fn turn(&self) -> Turn {
        self.turn
    }

    /// Whether the file says that its pictures are shown by
    /// something that is no turn by quarters, as in a mirror: they
    /// are given as they are stored, and `NOT_TURNED` says so.
    pub fn unturned(&self) -> bool {
        self.unturned
    }

    /// Why the file was not read to its end, if its container said
    /// so.
    pub fn cut(&self) -> Option<&str> {
        self.cut.as_deref()
    }

    /// Until when the last frame that was decoded is shown, in
    /// milliseconds: its time and the time between it and the frame
    /// before it, or a millisecond for a video of one frame; 0
    /// before any frame.
    pub fn ends_ms(&self) -> u64 {
        match self.shown {
            (Some(last), Some(before)) => last + last.saturating_sub(before).max(1),
            (Some(last), None) => last + 1,
            _ => 0,
        }
    }

    /// The next frame that is shown at `from_ms` or after, or
    /// nothing when the video has ended. The frames before it are
    /// decoded, since a frame is made of those before it, and are
    /// not kept.
    pub fn next(&mut self, from_ms: u64) -> Option<Picture> {
        // nothing tells it to end
        self.next_until(from_ms, None).unwrap_or(None)
    }

    /// What `next` gives, or `Stopped` where `stop` was set before
    /// the frame was reached: it is asked before each packet, so
    /// whoever waits for a late frame of a long video is not kept
    /// for the whole of it once nobody wants the frame. The video
    /// can be read on after it.
    pub fn next_until(
        &mut self,
        from_ms: u64,
        stop: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Option<Picture>, Stopped> {
        loop {
            while let Some(picture) = self.ready.pop_front() {
                if picture.time_ms >= from_ms {
                    return Ok(Some(picture));
                }
            }
            if self.ended {
                return Ok(None);
            }
            if stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err(Stopped);
            }
            let packet = match self.reader.next_packet() {
                Ok(Some(packet)) => packet,
                other => {
                    if let Err(why) = other {
                        self.cut = Some(why.to_string());
                    }
                    self.end(from_ms);
                    continue;
                }
            };
            if packet.track_id != self.track {
                continue;
            }
            // a packet without a time is shown with the one before
            let time = self
                .base
                .and_then(|base| base.calc_time(packet.pts))
                .and_then(|time| u64::try_from(time.as_millis()).ok())
                .or(self.times.last().map(|last| last.0))
                .unwrap_or(0);
            self.fed += 1;
            let key = (time, self.fed);
            self.times.insert(key);
            match &mut self.decoder {
                Decoder::H264 { decoder, length } => {
                    match decoder.decode(&units(&packet.data, *length)) {
                        Ok(Some(yuv)) => {
                            let time = self.times.pop_first().map_or(time, |t| t.0);
                            self.shown = (Some(time), self.shown.0);
                            if time >= from_ms {
                                self.ready.push_back(of_h264(&yuv, time).turned(self.turn));
                            }
                        }
                        Ok(None) => {}
                        Err(_) => {
                            self.times.remove(&key);
                            self.unread += 1;
                        }
                    }
                }
                Decoder::Vp9(decoder) => match decoder.decode(&packet.data) {
                    Ok(shown) => match decoder.frame().filter(|_| shown) {
                        Some(frame) => {
                            let time = self.times.pop_first().map_or(time, |t| t.0);
                            self.shown = (Some(time), self.shown.0);
                            if time >= from_ms {
                                let [y, u, v] = frame.planes;
                                let picture = Picture {
                                    time_ms: time,
                                    width: y.width,
                                    height: y.height,
                                    chroma: (u.width, u.height),
                                    y: plane(y.data, y.stride, y.width, y.height),
                                    u: plane(u.data, u.stride, u.width, u.height),
                                    v: plane(v.data, v.stride, u.width, u.height),
                                    full: frame.full_range,
                                };
                                self.ready.push_back(picture.turned(self.turn));
                            }
                        }
                        // a frame that is not shown, of which the
                        // ones after it are made
                        None => {
                            self.times.remove(&key);
                        }
                    },
                    Err(_) => {
                        self.times.remove(&key);
                        self.unread += 1;
                    }
                },
            }
        }
    }

    /// The video has ended: the frames that the decoder still holds
    /// are given, those of `from_ms` and after.
    fn end(&mut self, from_ms: u64) {
        self.ended = true;
        if let Decoder::H264 { decoder, .. } = &mut self.decoder
            && let Ok(held) = decoder.flush_remaining()
        {
            for yuv in &held {
                let Some((time, _)) = self.times.pop_first() else {
                    break;
                };
                self.shown = (Some(time), self.shown.0);
                if time >= from_ms {
                    self.ready.push_back(of_h264(yuv, time).turned(self.turn));
                }
            }
        }
    }
}
