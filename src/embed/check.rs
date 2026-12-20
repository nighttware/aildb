//! What the bytes of a file of PNG or of JPEG say against a picture
//! where the reader of pictures of the engine says nothing. stb_image
//! gives no picture and no reason when the system gives it no memory
//! for what it unpacks, and also for a few files that are no picture
//! whatever the machine has: the engine asks here which of the two
//! it was, so that a file that is none is left out of an index and
//! a run that had no memory ends (`docs/embedding.md`, "A model of
//! images"). It says `outofmem` too for a size that it does not
//! compute, whatever memory there is, which is asked here as well.
//! Nothing here calls llama.cpp, and no point of a picture is kept.

use flate2::{Decompress, FlushDecompress, Status};

use crate::index::extract::{JPEG, PNG};

/// Why the bytes are no picture, for the files that the reader of
/// pictures gives up without a reason or with the one of memory
/// that was not given, and for those of which it gives points that
/// it read of no scan, or nothing: nothing says that the bytes are
/// a picture, only that none of those reasons was found.
///
/// Of a file of PNG: its packed points, the chunks `IDAT` up to the
/// chunk `IEND`, are no stream of DEFLATE that can be unpacked, as
/// one with a block of the kind 3, which no stream has; they are
/// 2 GiB or more; or its points, as the reader lays them out, are
/// 2 GiB or more, which it asks no memory for. They are unpacked a
/// piece at a time and what comes of them is not kept.
///
/// Of a file of JPEG: its first scan names a part of the picture
/// that its frame has not; or, before its first scan, it has a
/// segment that the reader does not take, as tables of quantization
/// or of Huffman codes that are longer or shorter than their
/// segment says, or it ends in its frame, after it, or in the head
/// of its first scan. Before the frame the
/// reader gives no picture for such a segment. After it the reader
/// ends there without a failure and gives the points of a picture
/// of which it read no scan, so the engine asks this of every file
/// of JPEG, before it has the reader make points.
///
/// It says no more than the reader refuses or cannot have read, so
/// that a picture which the reader makes with memory is never said
/// to be none: a chunk that ends after the file, a stream that ends
/// early, the sums of a stream and whatever follows the beginning
/// of the first scan of a file of JPEG are not looked at, which the
/// reader says itself or does not mind.
pub fn unread(image: &[u8]) -> Option<String> {
    if image.starts_with(PNG) {
        png(image)
    } else if image.starts_with(JPEG) {
        jpeg(image)
    } else {
        None
    }
}

fn png(image: &[u8]) -> Option<String> {
    let mut packed: Vec<&[u8]> = Vec::new();
    let mut bytes = 0u64;
    // a file as an iPhone writes it has a chunk `CgBI`, and its
    // stream has not the two bytes that begin one of zlib
    let mut begun = 2;
    // what the first chunk says: the points, the bits of a sample
    // and the kind of the colours; and whether one colour is said
    // to be clear, which is one sample more of each point
    let mut head: Option<(u64, u8, u8)> = None;
    let mut clear = false;
    let mut at = PNG.len();
    while let Some(chunk) = image.get(at..at + 8) {
        let length = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as usize;
        let Some(body) = at
            .checked_add(8 + length)
            .and_then(|end| image.get(at + 8..end))
        else {
            break;
        };
        match &chunk[4..8] {
            b"IHDR" if at == PNG.len() && length == 13 => {
                let side = |i: usize| {
                    u64::from(u32::from_be_bytes([
                        body[i],
                        body[i + 1],
                        body[i + 2],
                        body[i + 3],
                    ]))
                };
                head = Some((side(0) * side(4), body[8], body[9]));
            }
            b"tRNS" => clear = true,
            b"IDAT" => {
                bytes += length as u64;
                packed.push(body);
            }
            b"CgBI" => begun = 0,
            b"IEND" => break,
            _ => {}
        }
        // the sum of the chunk, which the reader does not look at
        at += 12 + length;
    }
    if bytes > i32::MAX as u64 {
        return Some("its packed points are more bytes than a reader takes".to_string());
    }
    // the samples of a point as the reader lays them out, of one
    // byte or of two: a picture with a palette is laid out as one
    // sample of a byte
    if let Some((points, bits, colours)) = head {
        let samples = match colours {
            0 => Some(1),
            2 => Some(3),
            4 => Some(2),
            6 => Some(4),
            _ => None,
        };
        let wide = if bits == 16 { 2 } else { 1 };
        if let Some(samples) = samples
            && points
                .saturating_mul(samples + u64::from(clear))
                .saturating_mul(wide)
                > i32::MAX as u64
        {
            return Some("its points are more bytes than a reader lays out".to_string());
        }
    }
    let mut unpack = Decompress::new(false);
    let mut out = vec![0u8; 1 << 16];
    for mut part in packed {
        let skip = begun.min(part.len());
        part = &part[skip..];
        begun -= skip;
        while !part.is_empty() {
            let (read, written) = (unpack.total_in(), unpack.total_out());
            match unpack.decompress(part, &mut out, FlushDecompress::None) {
                Err(_) => {
                    return Some(
                        "its packed points are no stream of DEFLATE that can be unpacked"
                            .to_string(),
                    );
                }
                Ok(Status::StreamEnd) => return None,
                Ok(_) => {}
            }
            let taken = (unpack.total_in() - read) as usize;
            // what is neither read nor written goes no further
            if taken == 0 && unpack.total_out() == written {
                return None;
            }
            part = &part[taken.min(part.len())..];
        }
    }
    None
}

/// The bytes of a file as the reader of JPEG of stb_image reads
/// them: a byte after the last one is 0, and nothing fails.
struct Bytes<'a> {
    image: &'a [u8],
    at: usize,
}

/// What `stbi__get_marker` gives where no marker is.
const NONE: u8 = 0xFF;

impl Bytes<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.image.get(self.at).copied().unwrap_or(0);
        self.at = self.at.saturating_add(1);
        byte
    }

    fn two(&mut self) -> i64 {
        let high = i64::from(self.byte());
        (high << 8) + i64::from(self.byte())
    }

    fn ended(&self) -> bool {
        self.at >= self.image.len()
    }

    /// The marker that is next (`stbi__get_marker`): a byte of 0xFF,
    /// as many more of them as there are, and the byte after them.
    fn marker(&mut self) -> u8 {
        if self.byte() != 0xFF {
            return NONE;
        }
        loop {
            let byte = self.byte();
            if byte != 0xFF {
                return byte;
            }
        }
    }

    /// A segment that is no frame and no scan, read as
    /// `stbi__process_marker` reads it: why the reader does not
    /// take it, or nothing.
    fn segment(&mut self, marker: u8) -> Result<(), &'static str> {
        const SEGMENT: &str = "a segment of it is none that a reader takes";
        const TABLE: &str = "a table of it has another length than its segment says";
        match marker {
            NONE => Err("it has bytes that are no segment where one is to begin"),
            // the interval between two marks of a scan
            0xDD => {
                if self.two() != 4 {
                    return Err(SEGMENT);
                }
                self.two();
                Ok(())
            }
            // tables of quantization: of each its kind and number in
            // a byte, and 64 numbers of one byte or of two
            0xDB => {
                let mut left = self.two() - 2;
                while left > 0 {
                    let head = self.byte();
                    let wide = head >> 4;
                    if wide > 1 || head & 15 > 3 {
                        return Err(SEGMENT);
                    }
                    let numbers = if wide == 1 { 128 } else { 64 };
                    self.at = self.at.saturating_add(numbers);
                    left -= numbers as i64 + 1;
                }
                match left {
                    0 => Ok(()),
                    _ => Err(TABLE),
                }
            }
            // tables of Huffman codes: of each its kind and number
            // in a byte, how many codes there are of each of the 16
            // lengths, and a byte for each code
            0xC4 => {
                let mut left = self.two() - 2;
                while left > 0 {
                    let head = self.byte();
                    if head >> 4 > 1 || head & 15 > 3 {
                        return Err(SEGMENT);
                    }
                    let mut codes = 0usize;
                    // the codes of each length are numbered on from
                    // those of the length before, and are no more
                    // than the length has (`stbi__build_huffman`)
                    let mut code = 0u64;
                    let mut fit = true;
                    for length in 1..=16u32 {
                        let count = u64::from(self.byte());
                        codes += count as usize;
                        if count > 0 {
                            code += count;
                            fit &= code - 1 < 1 << length;
                        }
                        code <<= 1;
                    }
                    if codes > 256 || !fit {
                        return Err(SEGMENT);
                    }
                    self.at = self.at.saturating_add(codes);
                    left -= 17 + codes as i64;
                }
                match left {
                    0 => Ok(()),
                    _ => Err(TABLE),
                }
            }
            // what an application wrote, and a comment, which are
            // passed by their length
            0xE0..=0xEF | 0xFE => {
                let length = self.two();
                if length < 2 {
                    return Err(SEGMENT);
                }
                self.at = self.at.saturating_add(length as usize - 2);
                Ok(())
            }
            _ => Err(SEGMENT),
        }
    }
}

/// A file of JPEG, walked as `stbi__decode_jpeg_image` of stb_image
/// walks it up to its first scan. Before the frame the reader gives
/// no picture for a segment that it does not take, with a reason or
/// without. After the frame it ends there and gives the points it
/// has, which before the first scan are of no scan at all. Both are
/// said here, so that the two are one answer.
fn jpeg(image: &[u8]) -> Option<String> {
    let mut bytes = Bytes { image, at: 0 };
    if bytes.marker() != 0xD8 {
        return None;
    }
    let mut marker = bytes.marker();
    // the frames that the reader takes
    while !matches!(marker, 0xC0..=0xC2) {
        if let Err(why) = bytes.segment(marker) {
            return Some(format!("{why}, before its frame"));
        }
        marker = bytes.marker();
        // bytes that are no segment after one are passed
        while marker == NONE {
            if bytes.ended() {
                return None;
            }
            marker = bytes.marker();
        }
    }
    // the frame: its length, the bits of a sample, the height, the
    // width, how many parts, and three bytes of each, of which the
    // first is its name. What is wrong in it the reader says
    let length = bytes.two();
    bytes.byte();
    let height = bytes.two();
    bytes.two();
    let count = bytes.byte();
    if !matches!(count, 1 | 3 | 4) || length != 8 + 3 * i64::from(count) {
        return None;
    }
    let mut parts = [0u8; 4];
    for part in parts.iter_mut().take(usize::from(count)) {
        *part = bytes.byte();
        bytes.two();
    }
    let parts = &parts[..usize::from(count)];
    // a file that ends in its frame has no scan. The reader reads
    // each byte after the last one as 0, which the last byte of a
    // frame may be, and then gives the points of no scan
    if bytes.at > image.len() {
        return Some("it ends in its frame, before a scan of it begins".to_string());
    }
    loop {
        match bytes.marker() {
            // the first scan: how many parts, and two bytes of each
            0xDA => {
                let length = bytes.two();
                let count = bytes.byte();
                if count < 1 || usize::from(count) > parts.len() {
                    return None;
                }
                if length != 6 + 2 * i64::from(count) {
                    return None;
                }
                // a file that ends in the head of its first scan,
                // which is the parts and three bytes after them, has
                // no bytes of a scan: the reader reads what is not
                // there as 0 and may make points of it
                if bytes.at + 2 * usize::from(count) + 3 > image.len() {
                    return Some("it ends in the head of its first scan".to_string());
                }
                for _ in 0..count {
                    let name = bytes.byte();
                    let tables = bytes.byte();
                    if !parts.contains(&name) {
                        return Some(
                            "a scan of it names a part of the picture that its frame has not"
                                .to_string(),
                        );
                    }
                    if tables >> 4 > 3 || tables & 15 > 3 {
                        return None;
                    }
                }
                return None;
            }
            // the end of the picture
            0xD9 => return Some("it ends before a scan of it begins".to_string()),
            // the number of lines, which the reader says if it is
            // another than the height
            0xDC => {
                if bytes.two() != 4 || bytes.two() != height {
                    return None;
                }
            }
            marker => {
                if let Err(why) = bytes.segment(marker) {
                    return Some(format!("{why}, before a scan of it begins"));
                }
            }
        }
    }
}
