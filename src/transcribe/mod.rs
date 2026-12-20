//! The engine of speech: the samples of a recording in, what is said
//! in them out, with the time of each passage, computed in this
//! process from a model file (`docs/speech.md`).

#[cfg(feature = "fake-embedder")]
pub mod fake;
#[cfg(feature = "whisper")]
pub mod whisper;

use crate::error::Result;

/// The samples a second that an engine is given, of one channel.
pub const RATE: u32 = 16_000;

/// A passage that was heard: its words, and its time in milliseconds
/// from the first sample, `start_ms` of it and `end_ms` the first
/// that is not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

pub trait Transcriber: Send {
    /// What is said in these samples, of one channel and `RATE` a
    /// second, each from -1 to 1: the passages in their order, none
    /// of them without a word. Samples in which nothing is said give
    /// none.
    fn transcribe(&mut self, samples: &[f32]) -> Result<Vec<Segment>>;
}

/// How an engine of speech is asked to run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The threads of the processor it computes on; 0 is one for each
    /// processor.
    pub threads: usize,
    /// Whether it computes on the processor alone, in an executable
    /// that was built for a graphics card.
    pub processor: bool,
    /// The language that is spoken, as `pt`; `None` is the one the
    /// model hears.
    pub language: Option<String>,
}

/// Whether this executable has an engine of speech that reads a
/// model file.
pub fn built() -> bool {
    cfg!(feature = "whisper")
}

/// The engine for the model that `model` names: a file of whisper.cpp
/// (`ggml-*.bin`).
pub fn open(model: &str, options: &Options) -> Result<Box<dyn Transcriber>> {
    #[cfg(feature = "fake-embedder")]
    if model.starts_with(fake::NAME) {
        return Ok(Box::new(fake::Fake));
    }
    #[cfg(feature = "whisper")]
    {
        Ok(Box::new(whisper::Whisper::load(
            std::path::Path::new(model),
            options,
        )?))
    }
    #[cfg(not(feature = "whisper"))]
    {
        let _ = (model, options);
        Err(crate::error::Error::Embedding(
            "this aildb was built without its engine of speech".into(),
        ))
    }
}
