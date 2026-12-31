//! whisper.cpp as the engine of speech (the feature `whisper`). It is
//! compiled by `build.rs` from `vendor/whisper.cpp` and linked with
//! the ggml of llama.cpp; no other source calls it, and it is called
//! through the functions of `shim.cpp`.

use std::ffi::{CStr, CString, c_char, c_int, c_longlong, c_void};
use std::path::Path;
use std::ptr::NonNull;

use super::{Options, RATE, Segment, Transcriber};
use crate::error::{Error, Result};

unsafe extern "C" {
    fn aildb_whisper_open(path: *const c_char, gpu: c_int) -> *mut c_void;
    fn aildb_whisper_multilingual(ctx: *mut c_void) -> c_int;
    fn aildb_whisper_run(
        ctx: *mut c_void,
        samples: *const f32,
        n: c_int,
        threads: c_int,
        language: *const c_char,
    ) -> c_int;
    fn aildb_whisper_segments(ctx: *mut c_void) -> c_int;
    fn aildb_whisper_text(ctx: *mut c_void, i: c_int) -> *const c_char;
    fn aildb_whisper_start(ctx: *mut c_void, i: c_int) -> c_longlong;
    fn aildb_whisper_end(ctx: *mut c_void, i: c_int) -> c_longlong;
    fn aildb_whisper_close(ctx: *mut c_void);
    fn aildb_voice_open(model: *const u8, n: usize, threads: c_int) -> *mut c_void;
    fn aildb_voice_run(voice: *mut c_void, samples: *const f32, n: c_int) -> c_int;
    fn aildb_voice_start(voice: *mut c_void, i: c_int) -> f32;
    fn aildb_voice_end(voice: *mut c_void, i: c_int) -> f32;
    fn aildb_voice_close(voice: *mut c_void);
}

/// The model of the detector of a voice, Silero VAD 5.1.2 as
/// whisper.cpp reads it: it is a part of the executable, since a
/// model of speech writes words for what is no speech and says of
/// none that it did (`docs/speech.md`).
static VOICE: &[u8] = include_bytes!("../../vendor/silero-vad/ggml-silero-v5.1.2.bin");

/// The detector of a voice: where in samples someone speaks. It is
/// public for the test that gives it sound without a voice, which
/// needs no model file.
pub struct Voice {
    ctx: NonNull<c_void>,
}

// SAFETY: as for `Whisper`: the detector is used by one thread at a
// time, since `heard` takes it by `&mut self`, and whisper.cpp keeps
// nothing of it in the thread that made it.
unsafe impl Send for Voice {}

impl Voice {
    /// The detector, on `threads` threads of the processor; 0 is one
    /// for each processor. It takes four at most: its model is
    /// small, and more threads wait for each other longer than they
    /// compute.
    pub fn open(threads: usize) -> Result<Voice> {
        crate::embed::llama::runs_here()?;
        let threads = match threads {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        }
        .min(4);
        // SAFETY: `VOICE` has as many bytes as is said, and they are
        // read before the call returns.
        let ctx = unsafe {
            aildb_voice_open(
                VOICE.as_ptr(),
                VOICE.len(),
                c_int::try_from(threads).unwrap_or(c_int::MAX),
            )
        };
        NonNull::new(ctx)
            .map(|ctx| Voice { ctx })
            .ok_or_else(|| Error::Embedding("the detector of a voice cannot be loaded".to_string()))
    }

    /// The intervals of `samples`, of one channel and `RATE` a
    /// second, in which someone speaks, in milliseconds from the
    /// first sample and in their order: none for silence, for noise
    /// and for music that nobody sings.
    pub fn heard(&mut self, samples: &[f32]) -> Result<Vec<(u64, u64)>> {
        let n = c_int::try_from(samples.len()).map_err(|_| {
            Error::Embedding(format!(
                "{} samples are more than whisper.cpp takes at once",
                samples.len()
            ))
        })?;
        if samples.is_empty() {
            return Ok(Vec::new());
        }
        let ctx = self.ctx.as_ptr();
        // SAFETY: `samples` has `n` elements, which live until the
        // call returns, and the detector is the one that was opened.
        let count = unsafe { aildb_voice_run(ctx, samples.as_ptr(), n) };
        if count < 0 {
            return Err(Error::Embedding(format!(
                "whisper.cpp could not look for a voice in {n} samples: it returned {count}"
            )));
        }
        let ms = |hundredths: f32| (f64::from(hundredths.max(0.0)) * 10.0) as u64;
        Ok((0..count)
            .map(|i| {
                // SAFETY: the detector has the intervals of the run
                // that just returned, and `i` is below their number.
                let (start, end) = unsafe { (aildb_voice_start(ctx, i), aildb_voice_end(ctx, i)) };
                (ms(start), ms(end).max(ms(start)))
            })
            .collect())
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: the detector is closed once, here.
        unsafe { aildb_voice_close(self.ctx.as_ptr()) }
    }
}

/// A model of whisper.cpp that is loaded.
pub struct Whisper {
    ctx: NonNull<c_void>,
    threads: c_int,
    language: CString,
    voice: Voice,
}

// SAFETY: the context is used by one thread at a time, since every
// function that takes it takes the engine by `&mut self` or by value,
// and whisper.cpp keeps nothing of a context in the thread that made
// it.
unsafe impl Send for Whisper {}

impl Whisper {
    /// The model of the file `model`, loaded.
    pub fn load(model: &Path, options: &Options) -> Result<Whisper> {
        let name = model.display();
        // a file that is not there is said as that, and not as a
        // model that cannot be loaded
        std::fs::File::open(model).map_err(|e| Error::io(format!("cannot open {name}"), e))?;
        let text = |t: &str, what: &str| {
            CString::new(t).map_err(|_| Error::Usage(format!("{what} has a byte that is zero")))
        };
        let path = text(&model.to_string_lossy(), "the name of the model of speech")?;
        let language = text(
            options.language.as_deref().unwrap_or("auto"),
            "the language",
        )?;
        let threads = match options.threads {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        };
        // the detector is opened first: it is dropped if the model
        // is not loaded
        let voice = Voice::open(threads)?;
        // SAFETY: `path` is a text that ends with a zero and lives
        // until the call returns; whisper.cpp copies what it keeps.
        let ctx = unsafe { aildb_whisper_open(path.as_ptr(), c_int::from(!options.processor)) };
        let ctx = NonNull::new(ctx).ok_or_else(|| {
            Error::Embedding(format!("{name} cannot be loaded as a model of whisper.cpp"))
        })?;
        Ok(Whisper {
            ctx,
            threads: c_int::try_from(threads).unwrap_or(c_int::MAX),
            language,
            voice,
        })
    }

    /// Whether the model was trained on more languages than English.
    pub fn multilingual(&self) -> bool {
        // SAFETY: the context is one that `aildb_whisper_open` gave
        // and that is not closed before `self` is dropped.
        unsafe { aildb_whisper_multilingual(self.ctx.as_ptr()) != 0 }
    }
}

impl Drop for Whisper {
    fn drop(&mut self) {
        // SAFETY: the context is closed once, here, and no pointer
        // into it outlives a call of `transcribe`.
        unsafe { aildb_whisper_close(self.ctx.as_ptr()) }
    }
}

/// Whether a passage is words: whisper.cpp writes what it hears that
/// is no speech between brackets or parentheses, as `[BLANK_AUDIO]`
/// and `(music)`, also where it was told not to, and full stops and
/// other signs without a letter or a digit for sound that has none.
/// It is public for its test.
pub fn spoken(text: &str) -> bool {
    let whole = |open: char, close: char| text.starts_with(open) && text.ends_with(close);
    text.chars().any(char::is_alphanumeric) && !whole('[', ']') && !whole('(', ')')
}

impl Transcriber for Whisper {
    fn transcribe(&mut self, samples: &[f32]) -> Result<Vec<Segment>> {
        let n = c_int::try_from(samples.len()).map_err(|_| {
            Error::Embedding(format!(
                "{} samples are more than whisper.cpp takes at once",
                samples.len()
            ))
        })?;
        // less than a tenth of a second is refused by whisper.cpp,
        // and has no word
        if samples.len() < RATE as usize / 10 {
            return Ok(Vec::new());
        }
        // a model of speech writes words for noise and for music, as
        // `Thank you.`, and is as sure of them as of what is said:
        // it is given the samples in which the detector hears a
        // voice, and of what it writes the passages that are within
        // one are kept
        let voiced = self.voice.heard(samples)?;
        if voiced.is_empty() {
            return Ok(Vec::new());
        }
        let ctx = self.ctx.as_ptr();
        // SAFETY: `samples` has `n` elements and `language` ends with
        // a zero; both live until the call returns, and the context
        // is the one that was opened.
        let ran = unsafe {
            aildb_whisper_run(
                ctx,
                samples.as_ptr(),
                n,
                self.threads,
                self.language.as_ptr(),
            )
        };
        if ran != 0 {
            return Err(Error::Embedding(format!(
                "whisper.cpp could not transcribe {n} samples: it returned {ran}"
            )));
        }
        // SAFETY: the context has the segments of the run that just
        // returned, and `i` is below their number.
        let count = unsafe { aildb_whisper_segments(ctx) };
        let mut out = Vec::new();
        for i in 0..count {
            // SAFETY: as above; the text is of the context and is
            // copied before the next call that changes it.
            let (text, start, end) = unsafe {
                let text = aildb_whisper_text(ctx, i);
                if text.is_null() {
                    continue;
                }
                (
                    CStr::from_ptr(text).to_string_lossy().trim().to_string(),
                    aildb_whisper_start(ctx, i),
                    aildb_whisper_end(ctx, i),
                )
            };
            if !spoken(&text) {
                continue;
            }
            // hundredths of a second, never below zero and never an
            // end before its start
            let start_ms = u64::try_from(start).unwrap_or(0) * 10;
            let end_ms = (u64::try_from(end).unwrap_or(0) * 10).max(start_ms);
            if !voiced
                .iter()
                .any(|(from, to)| *from < end_ms.max(start_ms + 1) && start_ms < *to)
            {
                continue;
            }
            out.push(Segment {
                start_ms,
                end_ms,
                text,
            });
        }
        Ok(out)
    }
}
