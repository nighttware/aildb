//! What is said in a recording, as the chunks of its file: the sound
//! is read a part at a time, the engine of speech gives the passages
//! of each part, and the passages that follow one another are one
//! chunk, with the interval they are said in (`docs/media.md`).

use std::sync::atomic::{AtomicBool, Ordering};

use super::audio::Sound;
use super::chunk::Limits;
use crate::error::Result;
use crate::transcribe::{RATE, Segment, Transcriber};

/// The sound that the engine is given at a time: a minute, which is
/// 3.7 MiB of samples.
pub const PART_MS: u64 = 60_000;
/// A silence of this length between two passages ends a chunk.
pub const PAUSE_MS: u64 = 2000;

/// The passages of a recording put together as chunks: those that
/// follow one another are one chunk, until it would be of more bytes
/// than a chunk has or a silence of `PAUSE_MS` comes.
pub struct Cutter {
    bytes: usize,
    open: Option<Segment>,
}

impl Cutter {
    pub fn new(limits: Limits) -> Cutter {
        Cutter {
            bytes: limits.bytes,
            open: None,
        }
    }

    /// One more passage, after those that were given: the chunks
    /// that it ends are added to `out`.
    pub fn push(&mut self, passage: &Segment, out: &mut Vec<Segment>) {
        for piece in pieces(passage, self.bytes) {
            let ends = self.open.as_ref().is_some_and(|open| {
                open.text.len() + 1 + piece.text.len() > self.bytes
                    || piece.start_ms.saturating_sub(open.end_ms) >= PAUSE_MS
            });
            if ends {
                out.extend(self.open.take());
            }
            match &mut self.open {
                Some(open) => {
                    open.text.push(' ');
                    open.text.push_str(&piece.text);
                    open.end_ms = open.end_ms.max(piece.end_ms);
                }
                None => self.open = Some(piece),
            }
        }
    }

    /// The chunk that no passage has ended, when the recording has.
    pub fn end(&mut self, out: &mut Vec<Segment>) {
        out.extend(self.open.take());
    }
}

/// A passage as pieces of at most `bytes` bytes each: itself, or, if
/// it is longer, its words in as few pieces as hold them, each with
/// the part of its time that its bytes are of its text. A word of
/// more bytes than a piece has is cut between two characters. A
/// passage of no word is no piece.
fn pieces(passage: &Segment, bytes: usize) -> Vec<Segment> {
    let text = passage.text.trim();
    let (start, end) = (passage.start_ms, passage.end_ms.max(passage.start_ms));
    if text.is_empty() {
        return Vec::new();
    }
    if text.len() <= bytes {
        return vec![Segment {
            start_ms: start,
            end_ms: end,
            text: text.to_string(),
        }];
    }
    let mut texts: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let mut word = word;
        loop {
            match texts.last_mut() {
                Some(last) if last.len() + 1 + word.len() <= bytes => {
                    last.push(' ');
                    last.push_str(word);
                    break;
                }
                _ if word.len() <= bytes => {
                    texts.push(word.to_string());
                    break;
                }
                _ => {
                    // at least one character, whatever a chunk has
                    let mut cut = bytes;
                    while cut > 0 && !word.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    if cut == 0 {
                        cut = word.chars().next().map_or(word.len(), char::len_utf8);
                    }
                    texts.push(word[..cut].to_string());
                    word = &word[cut..];
                    if word.is_empty() {
                        break;
                    }
                }
            }
        }
    }
    let whole: u64 = texts.iter().map(|t| t.len() as u64).sum();
    let mut before = 0u64;
    texts
        .into_iter()
        .map(|text| {
            let at = |bytes: u64| start + (end - start) * bytes / whole.max(1);
            let from = at(before);
            before += text.len() as u64;
            Segment {
                start_ms: from,
                end_ms: at(before),
                text,
            }
        })
        .collect()
}

/// What is said in `sound`, as chunks on the time of its playing.
/// The sound is read `PART_MS` at a time, and no more of it is held.
/// After each part `each` is given the chunks that are ended and the
/// milliseconds of the recording that were heard, and says whether
/// to go on. The last passage of a part that began in its second
/// half is heard again with the next part: the part may have ended
/// within it. `false` says that `each` said to end, or `stop` did,
/// which is asked before each part.
pub fn hear(
    sound: &mut Sound,
    engine: &mut dyn Transcriber,
    limits: Limits,
    stop: Option<&AtomicBool>,
    each: &mut dyn FnMut(&[Segment], u64) -> Result<bool>,
) -> Result<bool> {
    let ms = |samples: usize| samples as u64 * 1000 / u64::from(RATE);
    let part = (PART_MS * u64::from(RATE) / 1000) as usize;
    let mut cutter = Cutter::new(limits);
    let mut samples: Vec<f32> = Vec::new();
    // the samples of the recording that are before `samples`
    let mut before = 0usize;
    loop {
        if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
            return Ok(false);
        }
        let more = sound.read(part.saturating_sub(samples.len()), &mut samples);
        // a part is no longer than it is said to be: what was read
        // beyond it is of the next
        let end = match more {
            true => samples.len().min(part),
            false => samples.len(),
        };
        // a part in which no sample is other than silence is not
        // given to the engine: a track that begins hours into its
        // file is not heard for those hours
        let mut passages = match samples[..end].iter().all(|s| *s == 0.0) {
            true => Vec::new(),
            false => engine.transcribe(&samples[..end])?,
        };
        // from where the sound is heard again with the next part
        let mut again = end;
        if more
            && let Some(last) = passages.last()
            && (last.start_ms * u64::from(RATE) / 1000) as usize >= part / 2
        {
            again = ((last.start_ms * u64::from(RATE) / 1000) as usize).min(end);
            passages.pop();
        }
        let mut ended = Vec::new();
        for mut passage in passages {
            passage.start_ms += ms(before);
            passage.end_ms += ms(before);
            cutter.push(&passage, &mut ended);
        }
        if !more {
            cutter.end(&mut ended);
            return each(&ended, ms(before + end));
        }
        if !each(&ended, ms(before + again))? {
            return Ok(false);
        }
        samples.drain(..again);
        before += again;
    }
}
