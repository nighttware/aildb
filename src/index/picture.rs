//! What a picture of PNG or of JPEG says of itself before it is
//! drawn: its width and its height, read from the head of the file,
//! so that one that is too large or of a kind that is not read is
//! known without its points being made (`docs/index.md`, "Which
//! files").

use super::extract::MAX_POINTS;

/// The width and the height of a picture, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    let b = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

/// The size of a picture of PNG: its first chunk is `IHDR`, of 13
/// bytes, with the width, the height, the bits of a sample and the
/// kind of its colours.
fn png(bytes: &[u8]) -> Result<Size, String> {
    let cut = || "it ends before the head of a PNG file does".to_string();
    if be32(bytes, 8).ok_or_else(cut)? != 13 || bytes.get(12..16).ok_or_else(cut)? != b"IHDR" {
        return Err("it does not begin with the head of a PNG file".to_string());
    }
    let (width, height) = (
        be32(bytes, 16).ok_or_else(cut)?,
        be32(bytes, 20).ok_or_else(cut)?,
    );
    let bits = *bytes.get(24).ok_or_else(cut)?;
    let colours = *bytes.get(25).ok_or_else(cut)?;
    // the bits of a sample that each kind of colours may have
    let known = match colours {
        0 => [1, 2, 4, 8, 16].contains(&bits),
        3 => [1, 2, 4, 8].contains(&bits),
        2 | 4 | 6 => [8, 16].contains(&bits),
        _ => false,
    };
    if !known {
        return Err(format!(
            "it is a PNG file of a kind that is not read: colours of the kind {colours} with {bits} bits"
        ));
    }
    Ok(Size { width, height })
}

/// The size of a picture of JPEG: the segments are passed one by one
/// to the one that begins a frame, which has the bits of a sample,
/// the height and the width. A frame that is not coded by Huffman in
/// the usual or the progressive way, and one of other samples than 8
/// bits, is not read.
fn jpeg(bytes: &[u8]) -> Result<Size, String> {
    let cut = || "it ends before the frame of a JPEG file begins".to_string();
    let mut at = 2;
    loop {
        // a marker is 0xFF and a byte that is neither 0 nor 0xFF,
        // with bytes of 0xFF before it at will
        while *bytes.get(at).ok_or_else(cut)? != 0xFF {
            at += 1;
        }
        while *bytes.get(at).ok_or_else(cut)? == 0xFF {
            at += 1;
        }
        let marker = bytes[at];
        at += 1;
        match marker {
            // markers that have no length
            0x00 | 0x01 | 0xD0..=0xD8 => continue,
            0xD9 | 0xDA => return Err(cut()),
            // the frames: 0xC4, 0xC8 and 0xCC are no frame
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                if !matches!(marker, 0xC0..=0xC2) {
                    return Err(format!(
                        "it is a JPEG file of a kind that is not read: a frame of the kind {marker:#04x}"
                    ));
                }
                let bits = *bytes.get(at + 2).ok_or_else(cut)?;
                if bits != 8 {
                    return Err(format!(
                        "it is a JPEG file of a kind that is not read: samples of {bits} bits"
                    ));
                }
                let height = be16(bytes, at + 3).ok_or_else(cut)?;
                let width = be16(bytes, at + 5).ok_or_else(cut)?;
                return Ok(Size {
                    width: u32::from(width),
                    height: u32::from(height),
                });
            }
            _ => {
                let length = usize::from(be16(bytes, at).ok_or_else(cut)?);
                if length < 2 {
                    return Err("a segment of it has no length".to_string());
                }
                at += length;
            }
        }
    }
}

/// The size of a picture, by what its bytes begin with, or why it is
/// not known: bytes that are no picture of the two kinds, a file that
/// ends before its head does, and a kind of PNG or of JPEG that is
/// not read.
pub fn size(bytes: &[u8]) -> Result<Size, String> {
    if bytes.starts_with(super::extract::PNG) {
        png(bytes)
    } else if bytes.starts_with(super::extract::JPEG) {
        jpeg(bytes)
    } else {
        Err("it is no picture of PNG or of JPEG".to_string())
    }
}

/// Whether a picture of this size is read, or why not: one without a
/// point, and one of more points than `MAX_POINTS`.
pub fn within(size: Size) -> Result<(), String> {
    let points = u64::from(size.width) * u64::from(size.height);
    if points == 0 {
        return Err(format!(
            "it is a picture of {} by {} points",
            size.width, size.height
        ));
    }
    if points > MAX_POINTS {
        return Err(format!(
            "it is a picture of {} by {} points, and one of at most {MAX_POINTS} is read",
            size.width, size.height
        ));
    }
    Ok(())
}

/// A picture as a file of PNG: `width` by `height` points of red,
/// green and blue, three bytes a point, row after row, of 8 bits a
/// sample and with no filter of its rows. `rgb` is of that many
/// bytes; what it lacks is black.
pub fn written(width: usize, height: usize, rgb: &[u8]) -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut hash = crc32fast::Hasher::new();
        hash.update(kind);
        hash.update(body);
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out.extend_from_slice(&hash.finalize().to_be_bytes());
    }
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let black = vec![0u8; width * 3];
    for row in 0..height {
        let points = rgb
            .get(row * width * 3..(row + 1) * width * 3)
            .unwrap_or(&black);
        // nothing fails that is written to memory
        let _ = packed.write_all(&[0]);
        let _ = packed.write_all(points);
    }
    let packed = packed.finish().unwrap_or_default();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::with_capacity(13);
    head.extend_from_slice(&(width as u32).to_be_bytes());
    head.extend_from_slice(&(height as u32).to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}
