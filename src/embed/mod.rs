//! The embedding engine: texts in, vectors out, computed in this
//! process from a model file (`docs/embedding.md`).

pub mod check;
#[cfg(feature = "fake-embedder")]
pub mod fake;
#[cfg(feature = "llama")]
pub mod llama;
pub mod points;

use std::fs::File;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// What a text is embedded as. A model may want another prefix for
/// each, which the caller puts before the text; the engine is told so
/// that an engine which treats the two differently can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Query,
}

pub trait Embedder: Send {
    /// The number of elements of a vector of this model.
    fn dimension(&self) -> usize;

    /// The vector of each text, in their order, as the model gives
    /// them: not normalized by this function.
    fn embed(&mut self, texts: &[&str], kind: Kind) -> Result<Vec<Vec<f32>>>;

    /// Whether the model embeds an image, into the space its texts
    /// are in: a model with its projector.
    fn images(&self) -> bool {
        false
    }

    /// The vector of each image, in their order, as the model gives
    /// them. An image is the bytes of its file, of PNG or of JPEG. A
    /// model that embeds none refuses. Bytes that the engine cannot
    /// make a picture of are `Error::Image`, which is of that image
    /// alone: the engine embeds another after it. It is given only
    /// for what the bytes say, and the same bytes give it again
    /// whenever they are asked for: a run of the index keeps no
    /// record of such a file and does not read it again until it is
    /// another. Any other error is a failure of the engine, also
    /// one that may not come again, as memory that the system did
    /// not give for the points of a picture. An engine whose reader
    /// of pictures gives up without saying why asks `check::unread`
    /// which of the two it was.
    fn embed_images(&mut self, images: &[&[u8]]) -> Result<Vec<Vec<f32>>> {
        let _ = images;
        Err(Error::Embedding(
            "the model embeds no image: one that does is a model with its projector".into(),
        ))
    }

    /// The most tokens of the model that this engine makes an image
    /// (`Options::image_tokens`): a run of the index asks it of an
    /// engine that was loaded before the run knew its configuration.
    fn image_tokens(&self) -> u32 {
        IMAGE_TOKENS
    }
}

/// The most tokens of the model that an image is made where nothing
/// asks for another number: a picture of more points is made smaller
/// for it. The time and the memory of an image grow with its tokens
/// (`docs/embedding.md`).
pub const IMAGE_TOKENS: u32 = 576;
/// The least and the greatest number that may be asked for in its
/// place.
pub const IMAGE_TOKENS_LEAST: u32 = 64;
pub const IMAGE_TOKENS_MOST: u32 = 4096;

/// The most tokens of an image for what was asked: `IMAGE_TOKENS`
/// for nothing, and an error of usage for a number that is not
/// within the two bounds.
pub fn image_tokens(asked: Option<u32>) -> Result<u32> {
    match asked {
        None => Ok(IMAGE_TOKENS),
        Some(n) if (IMAGE_TOKENS_LEAST..=IMAGE_TOKENS_MOST).contains(&n) => Ok(n),
        Some(n) => Err(Error::Usage(format!(
            "the most tokens of an image are {IMAGE_TOKENS_LEAST} to {IMAGE_TOKENS_MOST}, and not {n}"
        ))),
    }
}

/// How an engine is asked to run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The threads of the processor it computes on; 0 is one for each
    /// processor.
    pub threads: usize,
    /// How many layers of the model go to a graphics card, in an
    /// executable built for one; `None` is all of them.
    pub gpu_layers: Option<u32>,
    /// The device the model is computed on: a name of `devices`, in
    /// either case, or `cpu`, `gpu` or `igpu` for the first device of
    /// that kind. `None` leaves the choice to llama.cpp.
    pub device: Option<String>,
    /// The projector of a model that embeds images, a second file of
    /// GGUF: with it the model takes an image as well as a text.
    pub projector: Option<std::path::PathBuf>,
    /// The most tokens of the model that an image is made, 64 to
    /// 4096; `None` is 576 (`IMAGE_TOKENS`). An image embedded with
    /// another number has another vector. A run of the index takes
    /// it for what the run asks: `None` is then what the index has.
    pub image_tokens: Option<u32>,
}

/// A device that the engine of this executable can compute on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The name llama.cpp gives it, as `Vulkan0`.
    pub name: String,
    /// `cpu`, `gpu`, `igpu`, `accelerator` or `unknown`.
    pub kind: &'static str,
    /// The part of llama.cpp that computes on it, as `Vulkan`.
    pub backend: String,
    pub description: String,
    /// Its memory and what of it is free, in bytes; 0 where the
    /// device does not say.
    pub memory: u64,
    pub memory_free: u64,
}

/// The most texts that one run of the model embeds.
pub const TOGETHER: usize = 32;

/// How texts of these many tokens are given to a model: the texts
/// that follow one another are one run of it, as many as `TOGETHER`
/// and of no more tokens in all than `most`. A text of more tokens
/// than `most` is a run of its own. The context of a model is made
/// for the longest run, and so is no larger than the texts need; it
/// is public for the test of it.
pub fn runs(tokens: &[usize], most: usize) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut first = 0;
    while first < tokens.len() {
        let mut end = first + 1;
        let mut sum = tokens[first];
        while end < tokens.len() && end - first < TOGETHER && sum + tokens[end] <= most {
            sum += tokens[end];
            end += 1;
        }
        out.push(first..end);
        first = end;
    }
    out
}

/// The devices of the engine, in the order llama.cpp has them. An
/// executable that was built for no card has the processor alone.
pub fn devices() -> Result<Vec<Device>> {
    #[cfg(feature = "llama")]
    {
        llama::devices()
    }
    #[cfg(not(feature = "llama"))]
    {
        Err(Error::Embedding(
            "this aildb was built without its embedding engine".into(),
        ))
    }
}

/// The engine for the model that `model` names: a file of GGUF.
pub fn open(model: &str, options: &Options) -> Result<Box<dyn Embedder>> {
    // a number that may not be asked for is refused by every engine,
    // also by one that embeds no image
    image_tokens(options.image_tokens)?;
    #[cfg(feature = "fake-embedder")]
    if let Some(dimension) = model.strip_prefix("fake:") {
        // with a projector, which is any file, it embeds an image,
        // as a model of llama.cpp does
        return Ok(Box::new(
            fake::Fake::new(dimension, options.projector.is_some())?
                .with_image_tokens(image_tokens(options.image_tokens)?),
        ));
    }
    #[cfg(feature = "fake-embedder")]
    if let Some(dimension) = model.strip_prefix("fake-images:") {
        return Ok(Box::new(
            fake::Fake::new(dimension, true)?
                .with_image_tokens(image_tokens(options.image_tokens)?),
        ));
    }
    #[cfg(feature = "llama")]
    {
        Ok(Box::new(llama::Llama::load(Path::new(model), options)?))
    }
    #[cfg(not(feature = "llama"))]
    {
        let _ = (model, options);
        Err(Error::Embedding(
            "this aildb was built without its embedding engine".into(),
        ))
    }
}

/// The SHA-256 of a file, in hexadecimal: the identity of a model.
pub fn file_sha256(path: &Path) -> Result<String> {
    let name = path.display();
    let mut file = File::open(path).map_err(|e| Error::io(format!("cannot open {name}"), e))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|e| Error::io(format!("cannot read {name}"), e))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
