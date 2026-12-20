//! An engine for the tests, which needs no model file: the vector of a
//! text is made of its words, so texts that share words are near each
//! other. It is compiled only with the feature `fake-embedder`, which
//! the executable that is distributed has not.

use super::{Embedder, Kind};
use crate::error::{Error, Result};

pub struct Fake {
    dimension: usize,
    /// Whether it embeds images: the model `fake-images:<dimension>`.
    images: bool,
    /// The most words of an image that it embeds, which stand for
    /// the tokens of a model.
    image_tokens: u32,
}

impl Fake {
    /// The engine that `fake:<dimension>` names, and the one that
    /// `fake-images:<dimension>` names, which embeds images too.
    pub fn new(dimension: &str, images: bool) -> Result<Fake> {
        match dimension.parse::<usize>() {
            Ok(d) if (1..=4096).contains(&d) => Ok(Fake {
                dimension: d,
                images,
                image_tokens: super::IMAGE_TOKENS,
            }),
            _ => Err(Error::Embedding(format!(
                "fake:{dimension} is no model of the fake engine: the dimension is 1 to 4096"
            ))),
        }
    }
}

impl Fake {
    /// The engine with another number for the most tokens of an
    /// image: it embeds the first words of an image, as many as
    /// that, so an image of more words has another vector for
    /// another number.
    pub fn with_image_tokens(mut self, tokens: u32) -> Fake {
        self.image_tokens = tokens;
        self
    }
}

/// FNV-1a of 64 bits.
fn hash(word: &str) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for b in word.bytes() {
        h = (h ^ u64::from(b.to_ascii_lowercase())).wrapping_mul(0x100000001b3);
    }
    h
}

impl Embedder for Fake {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn embed(&mut self, texts: &[&str], _kind: Kind) -> Result<Vec<Vec<f32>>> {
        let mut out = Vec::with_capacity(texts.len());
        for text in texts {
            // a text that has the word `fail-embedding` is one the
            // engine cannot embed, for the tests of that
            if text.contains("fail-embedding") {
                return Err(Error::Embedding("the fake engine was asked to fail".into()));
            }
            let mut v = vec![0f32; self.dimension];
            for word in text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
            {
                let h = hash(word);
                let at = (h % self.dimension as u64) as usize;
                v[at] += if h >> 63 == 0 { 1.0 } else { -1.0 };
            }
            // a text of no words still has a direction
            if v.iter().all(|x| *x == 0.0) {
                v[0] = 1.0;
            }
            out.push(v);
        }
        Ok(out)
    }

    fn images(&self) -> bool {
        self.images
    }

    fn image_tokens(&self) -> u32 {
        self.image_tokens
    }

    /// The vector of an image is that of the words its bytes have:
    /// the runs of letters and digits of ASCII, of three or more, and
    /// of the first of them alone, as many as the most tokens of an
    /// image. So
    /// a test writes a word after the head of a picture, and a text
    /// with that word is near it. A file of PNG whose points can be
    /// read has the name of its colour as one word more (`colour`),
    /// so that a frame of a video is near the name of what it
    /// shows, beside those words. An image whose bytes have
    /// `unreadable-picture` is one the engine cannot read, as is one
    /// that `check::unread` says is no picture, and one
    /// whose bytes have `fail-embedding` is one the model fails on,
    /// for the tests of the two.
    fn embed_images(&mut self, images: &[&[u8]]) -> Result<Vec<Vec<f32>>> {
        if !self.images {
            return Err(Error::Embedding(
                "the model embeds no image: one that does is a model with its projector".into(),
            ));
        }
        let mut texts = Vec::with_capacity(images.len());
        let has = |image: &[u8], word: &[u8]| image.windows(word.len()).any(|w| w == word);
        for image in images {
            if has(image, b"unreadable-picture") {
                return Err(Error::Image(
                    "the fake engine cannot read the image as a picture".into(),
                ));
            }
            // a file that the reader of pictures of llama.cpp gives
            // up without a reason, for its bytes: the engine of the
            // tests asks what that engine asks then, of every image
            if let Some(why) = super::check::unread(image) {
                return Err(Error::Image(format!(
                    "the fake engine cannot read the image as a picture: {why}"
                )));
            }
            if has(image, b"fail-embedding") {
                return Err(Error::Embedding("the fake engine was asked to fail".into()));
            }
            let mut words: Vec<&str> = image
                .split(|b| !b.is_ascii_alphanumeric())
                .filter(|w| w.len() >= 3)
                .filter_map(|w| std::str::from_utf8(w).ok())
                .take(self.image_tokens as usize)
                .collect();
            words.extend(colour(image));
            texts.push(words.join(" "));
        }
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        self.embed(&texts, Kind::Document)
    }
}

/// The name of the colour of a picture of PNG: of the mean of its
/// points, the nearest of nine. Nothing for bytes that are no such
/// file, or one that is not of 8 bits of red, green and blue with
/// rows that are written as they are, which is what
/// `index::picture::written` and the tests write.
fn colour(png: &[u8]) -> Option<&'static str> {
    use std::io::Read;
    const NAMED: [(&str, [i64; 3]); 9] = [
        ("red", [255, 0, 0]),
        ("green", [0, 255, 0]),
        ("blue", [0, 0, 255]),
        ("yellow", [255, 255, 0]),
        ("cyan", [0, 255, 255]),
        ("magenta", [255, 0, 255]),
        ("white", [255, 255, 255]),
        ("black", [0, 0, 0]),
        ("gray", [128, 128, 128]),
    ];
    let mut at = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut width, mut height) = (0usize, 0usize);
    let mut packed = Vec::new();
    while at.len() >= 12 {
        let length = u32::from_be_bytes([at[0], at[1], at[2], at[3]]) as usize;
        let body = at.get(8..8 + length)?;
        match &at[4..8] {
            b"IHDR" => {
                if body.get(8..10)? != [8, 2] {
                    return None;
                }
                width = u32::from_be_bytes(body[0..4].try_into().ok()?) as usize;
                height = u32::from_be_bytes(body[4..8].try_into().ok()?) as usize;
            }
            b"IDAT" => packed.extend_from_slice(body),
            _ => {}
        }
        at = at.get(12 + length..)?;
    }
    let row = width.checked_mul(3)?.checked_add(1)?;
    let whole = row
        .checked_mul(height)
        .filter(|n| *n > 0 && *n <= 1 << 28)?;
    let mut rows = Vec::with_capacity(whole);
    flate2::read::ZlibDecoder::new(packed.as_slice())
        .take(whole as u64 + 1)
        .read_to_end(&mut rows)
        .ok()?;
    if rows.len() != whole {
        return None;
    }
    let mut sums = [0i64; 3];
    for points in rows.chunks(row) {
        if points[0] != 0 {
            return None;
        }
        for point in points[1..].chunks(3) {
            for (sum, value) in sums.iter_mut().zip(point) {
                *sum += i64::from(*value);
            }
        }
    }
    let mean = sums.map(|sum| sum / (width * height) as i64);
    NAMED
        .iter()
        .min_by_key(|(_, of)| (0..3).map(|i| (of[i] - mean[i]).pow(2)).sum::<i64>())
        .map(|(name, _)| *name)
}
