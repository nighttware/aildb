//! The sound of a recording or of a video: its container read and
//! its first track that can be decoded given as samples of one
//! channel at the rate the engine of speech takes, a part at a time,
//! on the time of its playing (`docs/media.md`). The containers and
//! the codecs are those of the crate `symphonia`.

use std::path::Path;

use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecId, AudioDecoder};
use symphonia::core::codecs::video::VideoCodecId;
use symphonia::core::errors::Error as Failed;
use symphonia::core::formats::FormatReader;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::units::TimeBase;

use crate::transcribe::RATE;

/// The formats whose file is a recording, without a picture.
pub const RECORDINGS: [&str; 5] = ["wav", "mp3", "flac", "m4a", "ogg"];

/// The format that the name and the first bytes of a file say, one
/// of `extract::MEDIA`, or nothing for a file of none: its name ends
/// as the format and its bytes begin as its container. `first` is
/// the first 12 bytes of the file, or all it has.
pub fn format(path: &str, first: &[u8]) -> Option<&'static str> {
    let ends = |end: &str| {
        let (path, end) = (path.as_bytes(), end.as_bytes());
        path.len() >= end.len() && path[path.len() - end.len()..].eq_ignore_ascii_case(end)
    };
    let at = |from: usize, bytes: &[u8]| first.get(from..from + bytes.len()) == Some(bytes);
    // an MP3 file begins with a tag of ID3 or with a frame, whose
    // first eleven bits are set
    let frame = first.len() >= 2 && first[0] == 0xff && first[1] & 0xe0 == 0xe0;
    // a file of ISO base media begins with a box: its length and
    // its name
    let boxed = [b"ftyp", b"moov", b"mdat", b"free", b"wide", b"skip"]
        .iter()
        .any(|name| at(4, &name[..]));
    let matroska = at(0, b"\x1a\x45\xdf\xa3");
    let formats: [(&'static str, &[&str], bool); 9] = [
        ("wav", &[".wav"], at(0, b"RIFF") && at(8, b"WAVE")),
        ("mp3", &[".mp3"], at(0, b"ID3") || frame),
        ("flac", &[".flac"], at(0, b"fLaC")),
        ("m4a", &[".m4a"], boxed),
        ("ogg", &[".ogg", ".oga"], at(0, b"OggS")),
        ("mp4", &[".mp4", ".m4v"], boxed),
        ("mkv", &[".mkv"], matroska),
        ("webm", &[".webm"], matroska),
        ("mov", &[".mov"], boxed),
    ];
    formats
        .into_iter()
        .find(|(_, names, begins)| *begins && names.iter().any(|name| ends(name)))
        .map(|(format, _, _)| format)
}

/// What the list of an index names the reading of a recording or a
/// video as, among its readers, with its number: an index that does
/// not name it was written before such a file was known as one, and
/// one of the number 1 before a recording was heard where a voice is
/// alone: it has the words that a model of speech writes for noise.
pub const READER: &str = "media";
pub const VERSION: u64 = 2;

/// What the list names the reading of the pictures of a video as,
/// with its number, in an executable that decodes them: an index
/// that does not name it has the scenes of no video, whatever model
/// it has, and its videos are read for them; and one of the number
/// 1 has one frame of a shot however much changes in it, and the
/// frames of a video that is shown turned as they are stored, and
/// one of the number 2 no frame of what a video shows for less than
/// a window, or from within its last window to its end, and one of
/// the number 3 none of what it shows until a cut: its
/// videos are read for their scenes again, and what is said in them
/// is not heard again.
pub const VISUAL: &str = "visual";
pub const VISUAL_VERSION: u64 = 4;

/// What `Sound::open` says of a file that has no sound, which is
/// no part of it that is not read.
pub const NO_SOUND: &str = "it has no track of sound";

/// The format of the file `file`, whose path in its directory is
/// `path`: what its name and its first bytes say together, or
/// nothing, also for a file that cannot be read.
pub fn of(file: &Path, path: &str) -> Option<&'static str> {
    use std::io::Read;
    if !named(path) {
        return None;
    }
    let mut first = Vec::with_capacity(12);
    std::fs::File::open(file)
        .ok()?
        .take(12)
        .read_to_end(&mut first)
        .ok()?;
    format(path, &first)
}

/// Whether the name of a file is that of a recording or of a video,
/// by its end.
pub fn named(path: &str) -> bool {
    const ENDS: [&str; 11] = [
        ".wav", ".mp3", ".flac", ".m4a", ".ogg", ".oga", ".mp4", ".m4v", ".mkv", ".webm", ".mov",
    ];
    let path = path.as_bytes();
    ENDS.iter().any(|end| {
        path.len() >= end.len()
            && path[path.len() - end.len()..].eq_ignore_ascii_case(end.as_bytes())
    })
}

/// Whether the name of a file is that of a video, by its end.
pub fn named_video(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    named(&path)
        && !RECORDINGS
            .iter()
            .chain(&["oga"])
            .any(|end| path.ends_with(&format!(".{end}")))
}

/// A track of a file, as it is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// `audio`, `video` or `other`.
    pub kind: &'static str,
    /// The codec, by the short name that Symphonia has for it, as
    /// `aac`, or by its number where it has none.
    pub codec: String,
    /// Whether it is the track whose samples are read.
    pub read: bool,
}

/// The name of a codec of sound.
fn codec_name(id: AudioCodecId) -> String {
    match symphonia::default::get_codecs().get_audio_decoder(id) {
        Some(decoder) => decoder.codec.info.short_name.to_string(),
        None if id == CODEC_ID_OPUS => "opus".to_string(),
        None => format!("of the number {id}"),
    }
}

/// The name of a codec of pictures, for those a file of these
/// containers is likely to have, or its number.
pub fn video_codec(id: VideoCodecId) -> String {
    use symphonia::core::codecs::video::well_known as known;
    let named = [
        (known::CODEC_ID_H264, "h264"),
        (known::CODEC_ID_HEVC, "hevc"),
        (known::CODEC_ID_VP8, "vp8"),
        (known::CODEC_ID_VP9, "vp9"),
        (known::CODEC_ID_AV1, "av1"),
        (known::CODEC_ID_MPEG4, "mpeg4"),
        (known::CODEC_ID_MPEG2, "mpeg2"),
        (known::CODEC_ID_MJPEG, "mjpeg"),
        (known::CODEC_ID_THEORA, "theora"),
    ];
    match named.iter().find(|(known, _)| *known == id) {
        Some((_, name)) => name.to_string(),
        None => format!("of the number {id}"),
    }
}

/// Samples of one rate made samples of `RATE`: each is a sum of
/// those around its time, weighted by a sinc under a window of Hann
/// that is cut at half the lower of the two rates, so that what a
/// rate of 16 kHz cannot carry is taken out before it is sampled.
struct Resampler {
    /// Samples of the input for one of the output.
    step: f64,
    /// The lower rate over the rate of the input, at most 1.
    scale: f64,
    /// The samples of the input on each side of a time that weigh.
    half: i64,
    held: Vec<f32>,
    /// The place in the input of the first sample that is held.
    base: i64,
    /// The samples of the output that were given.
    given: u64,
}

/// The zeros of the sinc on each side of a time.
const ZEROS: f64 = 16.0;

impl Resampler {
    fn new(rate: u32) -> Resampler {
        let step = f64::from(rate) / f64::from(RATE);
        let scale = (1.0 / step).min(1.0);
        Resampler {
            step,
            scale,
            half: (ZEROS / scale).ceil() as i64,
            held: Vec::new(),
            base: 0,
            given: 0,
        }
    }

    /// The samples of the output whose time is so far before the
    /// end of what was fed that every sample that weighs is there.
    fn feed(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.held.extend_from_slice(input);
        let end = self.base + self.held.len() as i64;
        loop {
            let time = self.given as f64 * self.step;
            let centre = time.floor() as i64;
            if centre + self.half >= end {
                break;
            }
            let mut sum = 0.0f64;
            for i in (centre - self.half + 1).max(self.base)..=centre + self.half {
                let x = (i as f64 - time) * self.scale;
                let weight = match x.abs() < 1e-9 {
                    true => 1.0,
                    false => {
                        let sinc = (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x);
                        let hann = 0.5 + 0.5 * (std::f64::consts::PI * x / ZEROS).cos();
                        sinc * hann
                    }
                };
                sum += f64::from(self.held[(i - self.base) as usize]) * weight;
            }
            out.push((sum * self.scale) as f32);
            self.given += 1;
        }
        // what no later time weighs is let go
        let keep = (self.given as f64 * self.step).floor() as i64 - self.half;
        if keep > self.base {
            let gone = ((keep - self.base) as usize).min(self.held.len());
            self.held.drain(..gone);
            self.base += gone as i64;
        }
    }

    /// As `feed` of `count` samples of silence, of which none is
    /// made: once the samples that are held are silence, every
    /// sample of the output is, and the place alone moves on.
    fn silence(&mut self, count: usize, out: &mut Vec<f32>) {
        // as many as weigh on a sample, after which none that was
        // fed before does
        let first = count.min(2 * self.half as usize + self.step.ceil() as usize + 2);
        self.feed(&vec![0.0f32; first], out);
        let rest = count - first;
        if rest == 0 {
            return;
        }
        if self.held.iter().any(|s| *s != 0.0) {
            self.feed(&vec![0.0f32; rest], out);
            return;
        }
        self.base += rest as i64;
        let end = self.base + self.held.len() as i64;
        while (self.given as f64 * self.step).floor() as i64 + self.half < end {
            out.push(0.0);
            self.given += 1;
        }
    }

    /// The samples of the output that are left when the input ends,
    /// as if silence followed it.
    fn end(&mut self, fed: u64, out: &mut Vec<f32>) {
        let silence = vec![0.0f32; self.half as usize + 1];
        let all = (fed as f64 / self.step).ceil() as u64;
        self.feed(&silence, out);
        // no sample of a time after the input ended
        let over = self.given.saturating_sub(all) as usize;
        out.truncate(out.len().saturating_sub(over));
        self.given -= over as u64;
    }
}

/// The sound of a file that is open: its samples are read a part at
/// a time, and the file is not held in memory.
pub struct Sound {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: Option<TimeBase>,
    tracks: Vec<Track>,
    resampler: Option<Resampler>,
    rate: u32,
    /// The samples of the track that were fed, silence among them:
    /// the place in its playing of the next.
    fed: u64,
    interleaved: Vec<f32>,
    mono: Vec<f32>,
    /// The samples of silence that are still to be fed before
    /// `mono`: a time at which nothing is heard is given a second
    /// at a time, and is never held.
    silence: u64,
    /// Whether `mono` is a packet that is still to be fed.
    waits: bool,
    /// The packets that could not be decoded.
    unread: u64,
    /// Why the reading ended before the end of the file, if it did.
    cut: Option<String>,
    ended: bool,
}

/// The longest silence that is put where the time of a packet is
/// after the samples before it: a day. A time further on is taken
/// for a number that is wrong, and the reading ends there with why
/// (`cut`): what follows has no time that is known.
const GAP: f64 = 86_400.0;

impl Sound {
    /// The sound of `file`, which is of `format`, one of
    /// `extract::MEDIA`; or why it has none that is read, as a line
    /// for a person that follows the path of the file.
    pub fn open(file: &Path, format: &str) -> Result<Sound, String> {
        let mut hint = Hint::new();
        hint.with_extension(format);
        let source = std::fs::File::open(file).map_err(|e| format!("it cannot be opened: {e}"))?;
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let reader = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .map_err(|e| format!("it cannot be read as a file of {format}: {e}"))?;
        let mut tracks = Vec::new();
        let mut chosen = None;
        for track in reader.tracks() {
            match &track.codec_params {
                Some(CodecParameters::Audio(params)) => {
                    // the first track that has a decoder is read
                    let made = match chosen {
                        None => symphonia::default::get_codecs()
                            .make_audio_decoder(params, &Default::default())
                            .ok(),
                        Some(_) => None,
                    };
                    tracks.push(Track {
                        kind: "audio",
                        codec: codec_name(params.codec),
                        read: made.is_some(),
                    });
                    if let Some(decoder) = made {
                        chosen = Some((decoder, track.id, track.time_base));
                    }
                }
                Some(CodecParameters::Video(params)) => tracks.push(Track {
                    kind: "video",
                    codec: video_codec(params.codec),
                    read: false,
                }),
                _ => tracks.push(Track {
                    kind: "other",
                    codec: String::new(),
                    read: false,
                }),
            }
        }
        let Some((decoder, track, base)) = chosen else {
            let codecs: Vec<&str> = tracks
                .iter()
                .filter(|t| t.kind == "audio")
                .map(|t| t.codec.as_str())
                .collect();
            return Err(match codecs.is_empty() {
                true => NO_SOUND.to_string(),
                false => format!(
                    "its sound is of a codec that is not read: {}",
                    codecs.join(", ")
                ),
            });
        };
        Ok(Sound {
            reader,
            decoder,
            track,
            base,
            tracks,
            resampler: None,
            rate: 0,
            fed: 0,
            interleaved: Vec::new(),
            mono: Vec::new(),
            silence: 0,
            waits: false,
            unread: 0,
            cut: None,
            ended: false,
        })
    }

    /// The tracks of the file, in its order.
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// The packets of the track that could not be decoded: silence
    /// is in the place of each, where the next says its time.
    pub fn unread(&self) -> u64 {
        self.unread
    }

    /// Why the reading ended before the end of the file: what the
    /// container said of a part that cannot be read.
    pub fn cut(&self) -> Option<&str> {
        self.cut.as_deref()
    }

    /// At least `most` samples more of the track, of one channel
    /// and `RATE` a second, added to `out`, or what is left of it:
    /// `false` once the track has ended and nothing more comes. The
    /// first sample of the first call is the time 0 of the playing
    /// of the file: a track that begins later begins with silence.
    /// What a call adds beyond `most` is less than a packet of the
    /// track and a second, however long the track is silent.
    pub fn read(&mut self, most: usize, out: &mut Vec<f32>) -> bool {
        let wanted = out.len() + most;
        while out.len() < wanted && !self.ended {
            if self.silence > 0 {
                let some = self.silence.min(u64::from(self.rate.max(1)));
                self.silence -= some;
                self.fed += some;
                if let Some(resampler) = self.resampler.as_mut() {
                    resampler.silence(some as usize, out);
                }
                continue;
            }
            if self.waits {
                self.waits = false;
                let mono = std::mem::take(&mut self.mono);
                self.feed(&mono, out);
                self.mono = mono;
                continue;
            }
            let packet = match self.reader.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.end(out);
                    break;
                }
                Err(Failed::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    self.end(out);
                    break;
                }
                Err(e) => {
                    self.cut = Some(e.to_string());
                    self.end(out);
                    break;
                }
            };
            if packet.track_id != self.track {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(Failed::ResetRequired) => {
                    self.decoder.reset();
                    self.unread += 1;
                    continue;
                }
                Err(_) => {
                    self.unread += 1;
                    continue;
                }
            };
            let (rate, channels) = (decoded.spec().rate(), decoded.spec().channels().count());
            if rate == 0 || channels == 0 || decoded.frames() == 0 {
                continue;
            }
            self.interleaved.clear();
            decoded.copy_to_vec_interleaved::<f32>(&mut self.interleaved);
            // one channel: the mean of them all
            self.mono.clear();
            self.mono.extend(
                self.interleaved
                    .chunks(channels)
                    .map(|frame| frame.iter().sum::<f32>() / channels as f32),
            );
            if self.resampler.is_none() {
                self.resampler = Some(Resampler::new(rate));
                self.rate = rate;
            }
            // a track that changes its rate on the way is not gone
            // on with
            if rate != self.rate {
                self.cut = Some(format!(
                    "its rate changes from {} to {rate} samples a second",
                    self.rate
                ));
                self.end(out);
                break;
            }
            // silence where the packet says a time after the samples
            // that came: a track that begins later, and packets that
            // could not be decoded
            let time = self.base.and_then(|base| {
                let pts = packet
                    .pts
                    .get()
                    .checked_add(packet.trim_start.get() as i64)?;
                base.calc_time(pts.into())
            });
            if let Some(time) = time {
                let at = time.as_secs_f64() * f64::from(rate);
                let gap = at - self.fed as f64;
                // a hundredth of a second is within what a time
                // base rounds to
                if gap >= GAP * f64::from(rate) {
                    self.cut = Some(format!(
                        "after {} seconds its sound goes on at {}, and a time without sound of a day or more is not read",
                        self.fed / u64::from(rate),
                        time.as_secs_f64() as u64
                    ));
                    self.end(out);
                    break;
                }
                if gap > f64::from(rate) / 100.0 {
                    self.silence = gap as u64;
                }
            }
            // the silence and then the packet, as the next turns
            // of the loop and the next calls ask for them
            self.waits = true;
        }
        !self.ended || out.len() >= wanted
    }

    fn feed(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        self.fed += samples.len() as u64;
        if let Some(resampler) = self.resampler.as_mut() {
            resampler.feed(samples, out);
        }
    }

    fn end(&mut self, out: &mut Vec<f32>) {
        self.ended = true;
        if let Some(resampler) = self.resampler.as_mut() {
            resampler.end(self.fed, out);
        }
    }
}
