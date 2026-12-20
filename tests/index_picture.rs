//! What a picture says of itself before it is drawn: its size, read
//! from the head of the file, and whether it is one that is read.

mod common;

use aildb::index::chunk::Limits;
use aildb::index::extract::{self, MAX_POINTS};
use aildb::index::picture::{self, Size};
use common::{jpeg_head, png_head};

fn why(result: Result<Size, String>) -> String {
    result.unwrap_err()
}

#[test]
fn the_size_of_a_picture_of_png() {
    assert_eq!(
        picture::size(&png_head(640, 480)),
        Ok(Size {
            width: 640,
            height: 480
        })
    );
    // one that ends before its head does, and one that begins with
    // another chunk
    let head = png_head(640, 480);
    for end in 8..26 {
        assert!(why(picture::size(&head[..end])).contains("ends before"));
    }
    assert!(picture::size(&head[..26]).is_ok());
    let mut other = head.clone();
    other[12..16].copy_from_slice(b"IDAT");
    assert!(why(picture::size(&other)).contains("does not begin with the head"));
    // colours and bits that PNG has not together
    let mut odd = head.clone();
    odd[24] = 3;
    assert!(why(picture::size(&odd)).contains("of a kind that is not read"));
    let mut odd = head;
    odd[25] = 5;
    assert!(why(picture::size(&odd)).contains("colours of the kind 5"));
}

#[test]
fn the_size_of_a_picture_of_jpeg() {
    let size = Size {
        width: 1024,
        height: 768,
    };
    // the usual frame, one with more of the same marker bytes before
    // it, and the progressive one
    assert_eq!(picture::size(&jpeg_head(1024, 768, 0xC0, 8)), Ok(size));
    assert_eq!(picture::size(&jpeg_head(1024, 768, 0xC2, 8)), Ok(size));
    let mut padded = jpeg_head(1024, 768, 0xC0, 8);
    let frame = padded.len() - 19;
    assert_eq!(padded[frame..frame + 2], [0xFF, 0xC0]);
    padded.insert(frame, 0xFF);
    assert_eq!(picture::size(&padded), Ok(size));
    // frames that are not read: without loss, and by arithmetic
    for frame in [0xC3, 0xC9, 0xCF] {
        let said = why(picture::size(&jpeg_head(8, 8, frame, 8)));
        assert!(said.contains("of a kind that is not read"), "{said}");
    }
    assert!(why(picture::size(&jpeg_head(8, 8, 0xC0, 12))).contains("samples of 12 bits"));
    // one that ends before its frame, at every byte of it
    let head = jpeg_head(1024, 768, 0xC0, 8);
    for end in 3..head.len() - 10 {
        assert!(
            why(picture::size(&head[..end])).contains("ends before"),
            "{end}"
        );
    }
    // the picture begins and no frame came, and a segment of no length
    let mut none = vec![0xFF, 0xD8, 0xFF, 0xDA, 0, 2];
    assert!(why(picture::size(&none)).contains("ends before"));
    none[3] = 0xE1;
    none[5] = 1;
    assert!(why(picture::size(&none)).contains("has no length"));
    assert!(why(picture::size(b"GIF89a")).contains("no picture of PNG or of JPEG"));
}

#[test]
fn a_picture_of_too_many_points_is_not_read() {
    let within = |width, height| picture::within(Size { width, height });
    assert!(within(1, 1).is_ok());
    assert!(within(16384, 16384).is_ok());
    assert_eq!(16384u64 * 16384, MAX_POINTS);
    assert!(
        within(16385, 16384)
            .unwrap_err()
            .contains("16385 by 16384 points")
    );
    assert!(within(u32::MAX, u32::MAX).is_err());
    assert!(within(0, 480).unwrap_err().contains("0 by 480"));

    // the reader of a picture says as much of a file, and gives no
    // chunk of one that is read
    let limits = Limits::default();
    let read = extract::extract("a.png", &png_head(640, 480), limits)
        .unwrap()
        .unwrap();
    assert_eq!((read.format, read.chunks.len()), ("png", 0));
    let read = extract::extract("a.jpg", &jpeg_head(640, 480, 0xC0, 8), limits)
        .unwrap()
        .unwrap();
    assert_eq!((read.format, read.chunks.len()), ("jpeg", 0));
    let said = extract::extract("a.png", &png_head(70000, 70000), limits).unwrap_err();
    assert!(said.contains("70000 by 70000 points"), "{said}");
    let said = extract::extract("a.jpg", &jpeg_head(8, 8, 0xC3, 8), limits).unwrap_err();
    assert!(said.contains("of a kind that is not read"), "{said}");
    let said = extract::extract("a.png", b"\x89PNG\r\n\x1a\n", limits).unwrap_err();
    assert!(said.contains("ends before"), "{said}");
}
