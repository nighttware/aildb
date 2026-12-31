//! llama.cpp, linked into the executable: a model file of GGUF loaded
//! once, and the texts embedded on the processor or, in an executable
//! built for one, on a graphics card.

use std::num::NonZeroU32;
use std::os::raw::{c_char, c_int, c_void};
use std::path::Path;
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::params::LlamaPoolingType;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputChunkType, MtmdInputChunks, MtmdInputText,
};

use super::{Embedder, Kind, Options, TOGETHER, points};
use crate::error::{Error, Result};
use crate::index::extract::{JPEG, PNG};

/// What llama.cpp logged as errors since the list was last emptied,
/// a line each, and whether the line that is being written is one of
/// them: a line comes in pieces, of which those after the first have
/// no level of their own.
struct Said {
    errors: Vec<String>,
    open: bool,
}

static SAID: Mutex<Said> = Mutex::new(Said {
    errors: Vec::new(),
    open: false,
});

/// One model is loaded at a time, so that the errors llama.cpp logs
/// while it loads one are those of that model.
static LOADING: Mutex<()> = Mutex::new(());

/// The log of llama.cpp and of its tensor library: nothing is
/// printed, and the lines of an error are kept, since the reason of a
/// model that does not load is said nowhere else.
unsafe extern "C" fn record(
    level: llama_cpp_sys_2::ggml_log_level,
    text: *const std::os::raw::c_char,
    _data: *mut std::os::raw::c_void,
) {
    if text.is_null() {
        return;
    }
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let said = &mut *said;
    let more = level == llama_cpp_sys_2::GGML_LOG_LEVEL_CONT && said.open;
    if level != llama_cpp_sys_2::GGML_LOG_LEVEL_ERROR && !more {
        said.open = false;
        return;
    }
    // SAFETY: llama.cpp gives a string that ends with a zero and
    // lives until this function returns
    let text = unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy();
    // a line is open until a piece ends it
    let open = !text.ends_with('\n');
    if more && let Some(line) = said.errors.last_mut() {
        line.push_str(&text);
    } else if said.errors.len() < 16 {
        // a failure that logs without end keeps its first lines
        said.errors.push(text.into_owned());
    } else {
        return;
    }
    said.open = open;
}

/// The first error llama.cpp logged, which is the cause of those
/// after it, without the errors that are kept.
fn first_error() -> Option<String> {
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    said.open = false;
    let lines = std::mem::take(&mut said.errors);
    lines
        .iter()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// The instructions that the tensor library was compiled with and that
/// this processor has not. It computes with them without asking, and
/// the system ends a program at an instruction that the processor does
/// not know, with no word of what it was.
#[cfg(target_arch = "x86_64")]
fn lacking() -> Vec<&'static str> {
    use llama_cpp_sys_2 as ggml;
    // SAFETY: each says what the library was compiled with, takes
    // nothing and reads nothing
    let compiled = unsafe {
        [
            ggml::ggml_cpu_has_avx(),
            ggml::ggml_cpu_has_avx2(),
            ggml::ggml_cpu_has_bmi2(),
            ggml::ggml_cpu_has_f16c(),
            ggml::ggml_cpu_has_fma(),
            ggml::ggml_cpu_has_avx512(),
        ]
    };
    let here = [
        ("AVX", is_x86_feature_detected!("avx")),
        ("AVX2", is_x86_feature_detected!("avx2")),
        ("BMI2", is_x86_feature_detected!("bmi2")),
        ("F16C", is_x86_feature_detected!("f16c")),
        ("FMA", is_x86_feature_detected!("fma")),
        ("AVX-512", is_x86_feature_detected!("avx512f")),
    ];
    compiled
        .into_iter()
        .zip(here)
        .filter(|(compiled, (_, here))| *compiled != 0 && !here)
        .map(|(_, (name, _))| name)
        .collect()
}

#[cfg(not(target_arch = "x86_64"))]
fn lacking() -> Vec<&'static str> {
    Vec::new()
}

/// An error if the tensor library cannot run on this processor. It is
/// asked before anything of llama.cpp or of whisper.cpp is started.
pub(crate) fn runs_here() -> Result<()> {
    let lacking = lacking();
    if lacking.is_empty() {
        return Ok(());
    }
    Err(Error::Embedding(format!(
        "this processor has no {}, which the engine of the models was compiled for; \
         an index is still searched with a vector (docs/install.md, \"A processor without AVX2\")",
        lacking.join(", ")
    )))
}

/// llama.cpp is started once in a process, and says nothing on the
/// standard error: what it has to say of a failure comes back as an
/// error.
fn backend() -> Result<&'static LlamaBackend> {
    static BACKEND: OnceLock<std::result::Result<LlamaBackend, String>> = OnceLock::new();
    runs_here()?;
    BACKEND
        .get_or_init(|| {
            // the log of llama.cpp and that of its tensor library,
            // which a build for a graphics card writes to while it
            // starts: both are taken before anything is started
            // SAFETY: the calls keep a pointer to a function that
            // lives as long as the process
            unsafe {
                llama_cpp_sys_2::llama_log_set(Some(record), std::ptr::null_mut());
                llama_cpp_sys_2::ggml_log_set(Some(record), std::ptr::null_mut());
                // the library that reads a picture has a log of its
                // own, and so has what it reads the projector with
                llama_cpp_sys_2::mtmd_helper_log_set(Some(record), std::ptr::null_mut());
            }
            LlamaBackend::init().map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| Error::Embedding(format!("llama.cpp did not start: {e}")))
}

/// The devices llama.cpp can compute on.
pub fn devices() -> Result<Vec<super::Device>> {
    use llama_cpp_2::LlamaBackendDeviceType as Type;
    backend()?;
    Ok(llama_cpp_2::list_llama_ggml_backend_devices()
        .into_iter()
        .map(|d| super::Device {
            name: d.name,
            kind: match d.device_type {
                Type::Cpu => "cpu",
                Type::Gpu => "gpu",
                Type::IntegratedGpu => "igpu",
                Type::Accelerator => "accelerator",
                _ => "unknown",
            },
            backend: d.backend,
            description: d.description,
            memory: d.memory_total as u64,
            memory_free: d.memory_free as u64,
        })
        .collect())
}

pub struct Llama {
    model: LlamaModel,
    threads: i32,
    /// Whether nothing is to be computed on a graphics card: no layer
    /// was asked to go to one.
    processor: bool,
    /// The most tokens of a text that the model takes.
    context: u32,
    /// The most tokens of the texts of one run: as many as a text may
    /// have, and fewer once a context of a run was not made, as on a
    /// card that does not hold it.
    most: usize,
    /// What a model of images has: its projector, and the form its
    /// inputs are put in.
    images: Option<Images>,
    /// The most tokens of the model that an image is made.
    image_tokens: u32,
}

/// The line of the system that a model of images was trained with
/// for embeddings, before what is embedded.
const REPRESENT: &str = "Represent the user's input.";

/// What stands for the input while the form of a model is made.
const INPUT: &str = "\u{1}aildb-input\u{1}";

// stb_image, the reader of pictures that llama.cpp has in its
// sources and compiles into its library `mtmd`
// (`vendor/stb/stb_image.h`, in `tools/mtmd/mtmd-helper.cpp`). It
// is called here and not through `mtmd_helper_bitmap_init_from_buf`,
// which calls it too: that function goes on, for bytes that are no
// picture, to start the programs `ffprobe` and `ffmpeg` if the
// machine has them, and takes what they make of the bytes. The
// three functions are of C and are in the library as the header
// declares them.
unsafe extern "C" {
    fn stbi_load_from_memory(
        buffer: *const u8,
        len: c_int,
        x: *mut c_int,
        y: *mut c_int,
        channels_in_file: *mut c_int,
        desired_channels: c_int,
    ) -> *mut u8;
    fn stbi_failure_reason() -> *const c_char;
    fn stbi_image_free(data: *mut c_void);
}

/// The points of a picture as stb_image gave them: three bytes
/// each, red, green and blue, row by row, in memory that it frees.
struct Points {
    data: NonNull<u8>,
    width: u32,
    height: u32,
}

impl Points {
    /// The points of the picture that `image` is the file of, of PNG
    /// or of JPEG. Nothing is started and nothing but the bytes is
    /// read, so the same bytes give the same points, or the same
    /// reason, on every machine. `Error::Image` is for bytes that
    /// are no picture whatever the machine has; memory that was not
    /// given is a failure of the engine.
    fn read(image: &[u8]) -> Result<Points> {
        let unread = |why: &str| Error::Image(format!("llama.cpp could not read an image: {why}"));
        // stb_image reads other formats too, and takes for one of
        // them bytes that have no head at all
        if !image.starts_with(PNG) && !image.starts_with(JPEG) {
            return Err(unread("its bytes begin as no picture of PNG or of JPEG"));
        }
        let len = c_int::try_from(image.len())
            .map_err(|_| unread("it has more bytes than a picture is read of"))?;
        // stb_image ends a file of JPEG without a failure at a
        // segment that it does not take after the frame, as tables
        // that are not as long as their segment says, and gives the
        // points it has: before the first scan they are of no scan.
        // The bytes say that, and no points are made of such a file
        if image.starts_with(JPEG)
            && let Some(why) = super::check::unread(image)
        {
            return Err(unread(&format!(
                "its bytes are no picture that it reads: {why}"
            )));
        }
        let (mut x, mut y, mut channels): (c_int, c_int, c_int) = (0, 0, 0);
        // stb_image keeps the reason of the last picture it did not
        // read, and gives no picture without a reason when the
        // system gives it no memory for what it unpacks
        // (`stbi_zlib_decode_malloc_guesssize_headerflag`). So it is
        // first given a byte that is no picture, whose reason is
        // that it is of no kind it knows: no file that begins as
        // one of PNG or of JPEG has that reason but one for which
        // the memory to look at it was not given, and the reason
        // that is still that one after the picture was said by
        // nothing that failed
        let none = [0u8];
        // SAFETY: the buffer is one byte that lives through the
        // call, and the three numbers are written to places that do
        let unsaid = unsafe {
            let no = stbi_load_from_memory(none.as_ptr(), 1, &mut x, &mut y, &mut channels, 3);
            if !no.is_null() {
                stbi_image_free(no.cast());
            }
            stbi_failure_reason()
        };
        // SAFETY: the buffer is `len` bytes that live through the
        // call, and the three numbers are written to places that do
        let data =
            unsafe { stbi_load_from_memory(image.as_ptr(), len, &mut x, &mut y, &mut channels, 3) };
        let Some(data) = NonNull::new(data) else {
            // SAFETY: the reason is nothing or a text of the library
            // that ends with a zero and is never freed; it is the one
            // of this thread, or of the last picture that was not
            // read where the compiler has no such variable
            let (reason, said) = unsafe {
                let reason = stbi_failure_reason();
                match reason.is_null() {
                    true => (None, false),
                    false => (
                        Some(std::ffi::CStr::from_ptr(reason).to_string_lossy()),
                        reason != unsaid,
                    ),
                }
            };
            // what stb_image says when the system gave it no memory
            // for the points, and what it leaves unsaid: nothing
            // that the bytes alone say. The same file may be a
            // picture when there is memory, so it is no image that
            // cannot be read, and whoever asked is not to take it
            // for one
            if reason.as_deref() == Some("outofmem") {
                // also what it says of a size that it does not
                // compute, which is of the bytes
                return Err(match super::check::unread(image) {
                    Some(why) => unread(&format!("its bytes are no picture that it reads: {why}")),
                    None => Error::Embedding(
                        "llama.cpp could not read an image: there was no memory for its points"
                            .into(),
                    ),
                });
            }
            // a file of JPEG is first tried as one of PNG, which
            // leaves `bad png sig`, and the reader of JPEG says
            // `outofmem` for all the memory it is not given: that
            // reason, still there, is of a file that it gave up
            // without a word, as one whose scan names a part that
            // its frame has not. It is of the bytes
            if image.starts_with(JPEG) && said && reason.as_deref() == Some("bad png sig") {
                return Err(unread(&match super::check::unread(image) {
                    Some(why) => format!("its bytes are no picture that it reads: {why}"),
                    None => "its bytes are no picture that it reads".to_string(),
                }));
            }
            if !said {
                // nothing was said: no memory for what is unpacked,
                // or one of the few files that stb_image gives up
                // without a word, as a stream with a block of a kind
                // that there is not. The bytes say which
                return Err(match super::check::unread(image) {
                    Some(why) => unread(&format!("its bytes are no picture that it reads: {why}")),
                    None => Error::Embedding(
                        "llama.cpp could not read an image: its reader gave no picture and no reason, as it does without memory"
                            .into(),
                    ),
                });
            }
            // a few words of stb_image, as `bad png sig`. The reason
            // of a chunk of PNG that it does not know begins with the
            // four bytes of its name, which are of the file: one
            // that is not letters, digits, blanks and `'` is not said,
            // and neither is the empty one of a file that ends where
            // a chunk would begin, whose name is read as zeros
            let said = |r: &std::borrow::Cow<str>| {
                !r.trim().is_empty()
                    && r.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '\'')
            };
            return Err(unread(&match reason.filter(said) {
                Some(reason) => format!("its bytes are no picture that it reads ({reason})"),
                None => "its bytes are no picture that it reads".to_string(),
            }));
        };
        let points = Points {
            data,
            width: u32::try_from(x).unwrap_or(0),
            height: u32::try_from(y).unwrap_or(0),
        };
        // what the library of the projector takes the length of
        let bytes = u64::from(points.width) * u64::from(points.height) * 3;
        if bytes == 0 || bytes > u64::from(u32::MAX) {
            return Err(unread("it has no point, or more than a picture is read of"));
        }
        Ok(points)
    }

    fn bytes(&self) -> &[u8] {
        let len = self.width as usize * self.height as usize * 3;
        // SAFETY: stb_image gave `width * height * 3` bytes at
        // `data`, three for each point as it was asked, which are
        // freed only when this is dropped
        unsafe { std::slice::from_raw_parts(self.data.as_ptr(), len) }
    }
}

impl Drop for Points {
    fn drop(&mut self) {
        // SAFETY: the memory is what stb_image gave, freed once
        unsafe { stbi_image_free(self.data.as_ptr().cast()) }
    }
}

struct Images {
    projector: MtmdContext,
    /// The form of the chat of the model around an input: what is
    /// before it, with the line of the system, and what is after it,
    /// to where the answer would begin. The vector of an input is
    /// that of the last token of the form.
    before: String,
    after: String,
}

/// A picture as a model is given it: the bitmap, the tokens of the
/// form of the chat with the picture in the place of the input, and
/// how many of them are of the picture.
struct Tokenized {
    /// Kept until the tokens are evaluated.
    _bitmap: MtmdBitmap,
    chunks: MtmdInputChunks,
    of_picture: usize,
}

/// The most times that a picture is made shorter along its longer
/// side for the tokens a model makes it.
const SHORTER: usize = 8;

impl Images {
    /// The points of a picture made the tokens of the model, in the
    /// place the form of the chat has for an input.
    fn tokens(&self, width: u32, height: u32, points: &[u8]) -> Result<Tokenized> {
        let failed = |what: &str, e: &dyn std::fmt::Display| {
            Error::Embedding(format!("llama.cpp could not {what}: {e}"))
        };
        let bitmap = MtmdBitmap::from_image_data(width, height, points)
            .map_err(|e| failed("take the points of an image", &e))?;
        let text = MtmdInputText {
            text: format!(
                "{}{}{}",
                self.before,
                llama_cpp_2::mtmd::mtmd_default_marker(),
                self.after
            ),
            add_special: true,
            parse_special: true,
        };
        let chunks = self
            .projector
            .tokenize(text, &[&bitmap])
            .map_err(|e| failed("make an image the tokens of the model", &e))?;
        let of_picture = (0..chunks.len())
            .filter_map(|i| chunks.get(i))
            .filter(|chunk| chunk.chunk_type() == MtmdInputChunkType::Image)
            .map(|chunk| chunk.n_tokens())
            .sum();
        Ok(Tokenized {
            _bitmap: bitmap,
            chunks,
            of_picture,
        })
    }

    /// The picture that `image` is the file of, made at most `most`
    /// tokens of the model. llama.cpp is told the number when the
    /// projector is loaded and makes a picture of more points
    /// smaller for it, with its sides in the ratio they had; it
    /// keeps each side at one row of patches at least, so a picture
    /// that is much longer than it is high, or the other way, is
    /// more tokens than the number (`calc_size_preserved_ratio` of
    /// `tools/mtmd/mtmd-image.cpp`). The tokens are counted before
    /// the model is asked, and such a picture is made shorter along
    /// its longer side alone and counted again, until it is within
    /// the number. One that is not within it after `SHORTER` times
    /// is not embedded: the model is given no picture of more
    /// tokens than were asked for.
    fn fitted(&self, image: &[u8], most: u32) -> Result<Tokenized> {
        let read = Points::read(image)?;
        let limit = most as usize;
        let mut made = self.tokens(read.width, read.height, read.bytes())?;
        let (mut width, mut height) = (read.width, read.height);
        for _ in 0..SHORTER {
            if made.of_picture <= limit {
                return Ok(made);
            }
            let wide = width >= height;
            let side = if wide { width } else { height };
            let Some(side) = points::shorter(side, made.of_picture, most) else {
                break;
            };
            if wide {
                width = side;
            } else {
                height = side;
            }
            // from the picture as it was read, so that its points
            // are made fewer once
            let fewer = points::shrink(
                read.bytes(),
                read.width as usize,
                read.height as usize,
                width as usize,
                height as usize,
            )
            .ok_or_else(|| Error::Embedding("an image was not made shorter".into()))?;
            made = self.tokens(width, height, &fewer)?;
        }
        if made.of_picture <= limit {
            return Ok(made);
        }
        Err(Error::Image(format!(
            "llama.cpp could not make an image at most {most} tokens of the model: it is {} by {} points, and {} tokens when it is made {width} by {height}",
            read.width, read.height, made.of_picture
        )))
    }
}

impl Llama {
    /// How many tokens of the model the picture that `image` is the
    /// file of is made, as `embed_images` gives it to the model:
    /// those of the picture alone, without the form of the chat
    /// around it, and at most the number the engine was loaded
    /// with (`Options::image_tokens`). The model is not asked. It
    /// is public for the test of that limit, which needs a model of
    /// images.
    pub fn tokens_of_image(&mut self, image: &[u8]) -> Result<usize> {
        let Some(with) = &self.images else {
            return Err(Error::Embedding(
                "the model embeds no image: one that does is a model with its projector".into(),
            ));
        };
        Ok(with.fitted(image, self.image_tokens)?.of_picture)
    }

    pub fn load(path: &Path, options: &Options) -> Result<Llama> {
        let name = path.display();
        // llama.cpp ends the process for some files it cannot read:
        // one that is not there or is no GGUF is refused here
        let mut magic = [0u8; 4];
        std::fs::File::open(path)
            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic))
            .map_err(|e| Error::Embedding(format!("cannot read the model {name}: {e}")))?;
        if &magic != b"GGUF" {
            return Err(Error::Embedding(format!(
                "the model {name} is no file of GGUF"
            )));
        }
        let backend = backend()?;
        let mut params = LlamaModelParams::default();
        let mut layers = options.gpu_layers;
        if let Some(asked) = &options.device {
            let all = devices()?;
            let found = all.iter().position(|d| {
                d.name.eq_ignore_ascii_case(asked) || (d.kind != "unknown" && d.kind == asked)
            });
            match found {
                // the processor is every layer kept from a card
                Some(i) if all[i].kind == "cpu" => layers = Some(0),
                Some(i) => {
                    params = params.with_devices(&[i]).map_err(|e| {
                        Error::Embedding(format!("cannot take the device {asked}: {e}"))
                    })?;
                }
                None if asked == "cpu" => layers = Some(0),
                None => {
                    let names: Vec<&str> = all.iter().map(|d| d.name.as_str()).collect();
                    return Err(Error::Embedding(format!(
                        "this aildb has no device {asked}; it has {}",
                        match names.is_empty() {
                            true => "the processor alone".to_string(),
                            false => names.join(", "),
                        }
                    )));
                }
            }
        }
        if let Some(layers) = layers {
            params = params.with_n_gpu_layers(layers);
        }
        // llama.cpp says only that it gave no model: why is the first
        // error it logged while it read the file
        let loading = LOADING.lock().unwrap_or_else(|e| e.into_inner());
        first_error();
        let loaded = LlamaModel::load_from_file(backend, path, &params);
        let reason = first_error();
        drop(loading);
        let model = loaded.map_err(|e| {
            let reason = reason.unwrap_or_else(|| e.to_string());
            Error::Embedding(format!("cannot load the model {name}: {reason}"))
        })?;
        let threads = match options.threads {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        };
        let context = model.n_ctx_train().clamp(1, 8192);
        let threads = i32::try_from(threads).unwrap_or(i32::MAX);
        let image_tokens = super::image_tokens(options.image_tokens)?;
        let images = match &options.projector {
            Some(file) => Some(Llama::projector(
                &model,
                file,
                threads,
                layers == Some(0),
                image_tokens,
            )?),
            None => None,
        };
        Ok(Llama {
            model,
            threads,
            processor: layers == Some(0),
            context,
            most: context as usize,
            images,
            image_tokens,
        })
    }

    /// The projector of `model` in `file`, which makes an image at
    /// most `tokens` tokens of the model, and the form of its chat.
    fn projector(
        model: &LlamaModel,
        file: &Path,
        threads: i32,
        processor: bool,
        tokens: u32,
    ) -> Result<Images> {
        let name = file.display();
        let failed = |why: &dyn std::fmt::Display| {
            Error::Embedding(format!("cannot load the projector {name}: {why}"))
        };
        let mut magic = [0u8; 4];
        std::fs::File::open(file)
            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic))
            .map_err(|e| failed(&e))?;
        if &magic != b"GGUF" {
            return Err(failed(&"it is no file of GGUF"));
        }
        let path = file
            .to_str()
            .ok_or_else(|| failed(&"its name is not UTF-8"))?;
        let params = MtmdContextParams {
            use_gpu: !processor,
            print_timings: false,
            n_threads: threads,
            // within `IMAGE_TOKENS_MOST`, which an `i32` holds
            image_max_tokens: i32::try_from(tokens).unwrap_or(i32::MAX),
            ..MtmdContextParams::default()
        };
        let loading = LOADING.lock().unwrap_or_else(|e| e.into_inner());
        first_error();
        let loaded = MtmdContext::init_from_file(path, model, &params);
        let reason = first_error();
        drop(loading);
        let projector = loaded.map_err(|e| failed(&reason.unwrap_or_else(|| e.to_string())))?;
        if !projector.support_vision() {
            return Err(failed(&"it is no projector of images"));
        }
        // the form of the chat that the model file has, around
        // an input
        let template = model
            .chat_template(None)
            .map_err(|e| failed(&format!("the model has no form of a chat: {e}")))?;
        let message = |role: &str, content: &str| {
            LlamaChatMessage::new(role.to_string(), content.to_string()).map_err(|e| failed(&e))
        };
        let form = model
            .apply_chat_template(
                &template,
                &[message("system", REPRESENT)?, message("user", INPUT)?],
                true,
            )
            .map_err(|e| {
                failed(&format!(
                    "the form of the chat of the model is not applied: {e}"
                ))
            })?;
        let (before, after) = form
            .split_once(INPUT)
            .ok_or_else(|| failed(&"the form of the chat of the model has not its input"))?;
        Ok(Images {
            projector,
            before: before.to_string(),
            after: after.to_string(),
        })
    }

    /// A context of `model` for runs of at most `size` tokens. It is
    /// given the model and not the engine, which changes what it
    /// asks for while it holds a context that was refused.
    fn context(
        model: &LlamaModel,
        size: usize,
        threads: i32,
        processor: bool,
        last: bool,
    ) -> Result<llama_cpp_2::context::LlamaContext<'_>> {
        // as many tokens as a multiple of the sequences it has:
        // llama.cpp ends the process for a context of fewer tokens
        // than sequences, and for one of a model that takes the mean
        // of its tokens whose sequences do not divide its tokens
        let size = u32::try_from(size.max(1).next_multiple_of(TOGETHER)).unwrap_or(u32::MAX);
        // one buffer for the texts of a run of the model, so that each
        // may be as long as the run
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(size))
            .with_n_batch(size)
            .with_n_ubatch(size)
            .with_n_seq_max(TOGETHER as u32)
            .with_kv_unified(true)
            .with_n_threads(threads)
            .with_n_threads_batch(threads)
            .with_embeddings(true);
        // llama.cpp gives a card operations of a model whose layers
        // are all on the processor, unless it is told not to
        let params = match processor {
            true => params.with_op_offload(false).with_offload_kqv(false),
            false => params,
        };
        // a model of images gives the vector of its last token,
        // whatever its file says of how its tokens are made one
        let params = match last {
            true => params.with_pooling_type(LlamaPoolingType::Last),
            false => params,
        };
        // llama.cpp says only that it gave no context: why is the
        // first error it logged while it made one, as the memory of
        // a card that does not hold it
        let making = LOADING.lock().unwrap_or_else(|e| e.into_inner());
        first_error();
        let made = model.new_context(backend()?, params);
        let reason = first_error();
        drop(making);
        made.map_err(|e| {
            let reason = reason.unwrap_or_else(|| e.to_string());
            Error::Embedding(format!("llama.cpp could not make a context: {reason}"))
        })
    }
}

impl Embedder for Llama {
    fn dimension(&self) -> usize {
        usize::try_from(self.model.n_embd_out()).unwrap_or(0)
    }

    fn embed(&mut self, texts: &[&str], _kind: Kind) -> Result<Vec<Vec<f32>>> {
        let failed = |what: &str, e: &dyn std::fmt::Display| {
            Error::Embedding(format!("llama.cpp could not {what}: {e}"))
        };
        let vocab = self.model.vocab();
        let mut tokens = Vec::with_capacity(texts.len());
        // a model of images takes a text in the form of its chat
        let form = self.images.as_ref().map(|i| {
            (
                vocab.tokenize(i.before.as_bytes(), true, true),
                vocab.tokenize(i.after.as_bytes(), false, true),
            )
        });
        for text in texts {
            let mut t = match &form {
                None => vocab.tokenize(text.as_bytes(), true, false),
                Some((before, after)) => {
                    // what the form takes of the tokens of the model
                    // is not the text's
                    let room = (self.context as usize).saturating_sub(before.len() + after.len());
                    let mut inner = vocab.tokenize(text.as_bytes(), false, false);
                    inner.truncate(room.max(1));
                    [&before[..], &inner[..], &after[..]].concat()
                }
            };
            // a text of more tokens than the model takes is embedded by
            // its start
            if form.is_none() {
                t.truncate(self.context as usize);
            }
            if t.is_empty() {
                return Err(Error::Embedding("a text has no token to embed".into()));
            }
            tokens.push(t);
        }
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let lengths: Vec<usize> = tokens.iter().map(Vec::len).collect();
        let longest = lengths.iter().copied().max().unwrap_or(1);
        // the context is made for the longest run of these texts, not
        // for the longest the model takes: a card holds a context of
        // the texts of an index where it holds none of 8192 tokens.
        // One that is still not made is asked again for runs of half
        // the tokens, down to a text alone
        let (mut context, runs, size) = loop {
            let runs = super::runs(&lengths, self.most);
            let size = runs
                .iter()
                .map(|r| lengths[r.clone()].iter().sum())
                .max()
                .unwrap_or(longest);
            let last = self.images.is_some();
            match Llama::context(&self.model, size, self.threads, self.processor, last) {
                Ok(context) => break (context, runs, size),
                Err(_) if size > longest => self.most = (size / 2).max(longest),
                Err(e) => return Err(e),
            }
        };
        let mut batch = LlamaBatch::new(size, 1);
        let mut out = Vec::with_capacity(texts.len());
        for run in runs {
            batch.clear();
            for (seq, t) in tokens[run.clone()].iter().enumerate() {
                batch
                    .add_sequence(t, seq as i32, false)
                    .map_err(|e| failed("take a text", &e))?;
            }
            context.clear_kv_cache();
            context
                .decode(&mut batch)
                .map_err(|e| failed("embed a text", &e))?;
            for seq in 0..run.len() {
                let vector = context.embeddings_seq_ith(seq as i32).map_err(|e| {
                    failed(
                        "give an embedding; the model may be none for embeddings",
                        &e,
                    )
                })?;
                if vector.iter().any(|x| !x.is_finite()) {
                    return Err(Error::Embedding(
                        "the model gave an embedding with an element that is not finite".into(),
                    ));
                }
                out.push(vector.to_vec());
            }
        }
        Ok(out)
    }

    fn images(&self) -> bool {
        self.images.is_some()
    }

    fn image_tokens(&self) -> u32 {
        self.image_tokens
    }

    fn embed_images(&mut self, images: &[&[u8]]) -> Result<Vec<Vec<f32>>> {
        let failed = |what: &str, e: &dyn std::fmt::Display| {
            Error::Embedding(format!("llama.cpp could not {what}: {e}"))
        };
        let Some(with) = &mut self.images else {
            return Err(Error::Embedding(
                "the model embeds no image: one that does is a model with its projector, --projector FILE"
                    .into(),
            ));
        };
        let mut out = Vec::with_capacity(images.len());
        for image in images {
            // the picture is read and made the tokens of the model,
            // in the place the form of the chat has for an input, at
            // most as many as were asked for. The reader gives
            // nothing for bytes that it cannot make the points of a
            // picture of: the model is not asked before it has
            // them, so this is of the image and no failure of the
            // model
            let made = with.fitted(image, self.image_tokens)?;
            let chunks = &made.chunks;
            let size = chunks.total_tokens().max(1);
            // an image is a run of its own, in a context of its tokens
            let mut context =
                Llama::context(&self.model, size, self.threads, self.processor, true)?;
            let batch = i32::try_from(context.n_batch()).unwrap_or(i32::MAX);
            chunks
                .eval_chunks(&mut with.projector, &mut context, 0, 0, batch, true)
                .map_err(|e| failed("embed an image", &e))?;
            let vector = context
                .embeddings_seq_ith(0)
                .map_err(|e| failed("give the embedding of an image", &e))?;
            if vector.iter().any(|x| !x.is_finite()) {
                return Err(Error::Embedding(
                    "the model gave an embedding with an element that is not finite".into(),
                ));
            }
            out.push(vector.to_vec());
        }
        Ok(out)
    }
}
