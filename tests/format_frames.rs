//! The frames of an attachment as bytes: what a writer makes, and what
//! a reader refuses (`docs/format.md`, "The frames of an attachment").

use aildb::format::frames::{
    Encoder, Frames, MAX_FRAME, MIN_FRAME, decode_frame, encode_table, is_worth,
};

/// Bytes that are compressed to fewer, and of which no place is like
/// another.
fn text(len: usize) -> Vec<u8> {
    (0..)
        .flat_map(|i: u32| format!("line {i} of a text\n").into_bytes())
        .take(len)
        .collect()
}

/// `bytes` as they are stored, in frames of `frame` bytes.
fn stored(bytes: &[u8], frame: u32) -> Vec<u8> {
    let mut encoder = Encoder::new().unwrap();
    let (mut frames, mut ends) = (Vec::new(), Vec::new());
    for part in bytes.chunks(frame as usize) {
        frames.extend(encoder.encode(part).unwrap());
        ends.push(frames.len() as u64);
    }
    [encode_table(frame, &ends), frames].concat()
}

fn decoded(stored: &[u8], len: usize) -> Result<Vec<u8>, String> {
    let frames = Frames::open(stored, len as u64).map_err(|e| e.to_string())?;
    frames.validate().map_err(|e| e.to_string())?;
    let (mut all, mut one) = (Vec::new(), Vec::new());
    for n in 0..frames.count() {
        let done = frames.decode(n, &mut one);
        done.map_err(|e| {
            assert!(one.is_empty());
            e.to_string()
        })?;
        all.extend_from_slice(&one);
    }
    Ok(all)
}

const F: usize = MIN_FRAME as usize;

#[test]
fn what_is_cut_is_put_together() {
    for len in [1, 8, F - 1, F, F + 1, 2 * F, 3 * F + 7] {
        let bytes = text(len);
        let stored = stored(&bytes, MIN_FRAME);
        let frames = Frames::open(&stored, len as u64).unwrap();
        assert_eq!(frames.count(), len.div_ceil(F) as u64);
        assert!(decoded(&stored, len).unwrap() == bytes, "{len}");
    }
    // any frame alone
    let bytes = text(3 * F + 7);
    let stored = stored(&bytes, MIN_FRAME);
    let frames = Frames::open(&stored, bytes.len() as u64).unwrap();
    let mut one = vec![9; 12];
    frames.decode(3, &mut one).unwrap();
    assert_eq!(one, bytes[3 * F..]);
    frames.decode(1, &mut one).unwrap();
    assert!(one == bytes[F..2 * F]);
}

#[test]
fn the_table_as_bytes() {
    let want: Vec<u8> = [
        &65536u32.to_le_bytes()[..],
        &2u32.to_le_bytes(),
        &10u64.to_le_bytes(),
        &300u64.to_le_bytes(),
    ]
    .concat();
    assert_eq!(encode_table(65536, &[10, 300]), want);
    // a block that is as long in multiples of 8 is not smaller
    assert!(is_worth(1, 16, 40));
    assert!(!is_worth(1, 17, 40));
    assert!(!is_worth(1, 16, 32));
    assert!(!is_worth(1, u64::MAX, u64::MAX));
    // nor is one that leaves out less than a fiftieth
    assert!(is_worth(1, 9800 - 16, 10_000));
    assert!(!is_worth(1, 9800 - 15, 10_000));
}

#[test]
fn frames_that_are_refused() {
    let len = 2 * F + 100;
    let good = stored(&text(len), MIN_FRAME);
    let why = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut b = good.clone();
        change(&mut b);
        decoded(&b, len).unwrap_err()
    };
    let put = |b: &mut Vec<u8>, at: usize, v: u64| b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    let end = |n: usize| u64::from_le_bytes(good[8 + n * 8..16 + n * 8].try_into().unwrap());

    // cut anywhere, and with more after the last
    for cut in [0, 7, 8, 31, 32, 100, good.len() - 1] {
        assert!(decoded(&good[..cut], len).is_err(), "{cut}");
    }
    assert!(why(&|b| b.push(0)).contains("do not end where"));
    // a length of a frame that none has
    for frame in [0, MIN_FRAME - 1, MAX_FRAME + 1, u32::MAX] {
        let said = why(&|b| b[..4].copy_from_slice(&frame.to_le_bytes()));
        assert!(said.contains("a length that no frame has"), "{said}");
    }
    // another number of them than the bytes need
    for count in [0u32, 2, 4, u32::MAX] {
        let said = why(&|b| b[4..8].copy_from_slice(&count.to_le_bytes()));
        assert!(said.contains("not as many"), "{said}");
    }
    for len in [0, 2 * F, 3 * F + 1, usize::MAX] {
        assert!(decoded(&good, len).unwrap_err().contains("not as many"));
    }
    // ends that do not rise, or are outside of what is stored
    for at in [0, end(1), end(1) + 1, u64::MAX] {
        let said = why(&|b| put(b, 8, at));
        assert!(said.contains("do not follow each other"), "{said}");
    }
    assert!(why(&|b| put(b, 24, u64::MAX)).contains("do not end where"));
    // an end within a frame: neither of the two is one
    assert!(why(&|b| put(b, 8, end(0) + 1)).contains("not whole"));
    assert!(why(&|b| put(b, 8, end(0) - 1)).contains("not whole"));
    // bytes that are no frame
    assert!(why(&|b| b[32] ^= 1).contains("not whole"));

    // a last frame of fewer or of more bytes than are left
    for other in [len - 1, len + 1] {
        let said = decoded(&good, other).unwrap_err();
        assert!(said.contains("cannot be decoded to its bytes"), "{said}");
    }
}

#[test]
fn a_frame_of_other_bytes_than_its_place_asks_for() {
    let mut encoder = Encoder::new().unwrap();
    let one = |frame: &[u8], len: usize| {
        let table = encode_table(MAX_FRAME, &[frame.len() as u64]);
        decoded(&[&table, frame].concat(), len)
    };
    // a small frame that says it has many more bytes: no more than
    // those that are asked for are written
    let many = encoder.encode(&vec![0; 1 << 26]).unwrap();
    assert!(many.len() < 1 << 14);
    assert!(one(&many, 1000).unwrap_err().contains("cannot be decoded"));
    // two frames in the place of one, whose bytes are as many
    let two = [
        encoder.encode(&[7; 500]).unwrap(),
        encoder.encode(&[8; 500]).unwrap(),
    ]
    .concat();
    assert!(one(&two, 1000).unwrap_err().contains("not whole"));
    // a frame that the decoder is to pass over, before a good one
    let skipped = [
        &[0x50, 0x2A, 0x4D, 0x18, 1, 0, 0, 0, 0][..],
        &encoder.encode(&[7; 1000]).unwrap(),
    ]
    .concat();
    assert!(one(&skipped, 1000).unwrap_err().contains("not whole"));
    assert!(one(&skipped[..9], 1000).unwrap_err().contains("cannot be"));
    assert_eq!(
        one(&encoder.encode(&[7; 1000]).unwrap(), 1000),
        Ok(vec![7; 1000])
    );
}

#[test]
fn a_frame_that_is_not_there_is_refused() {
    let bytes = text(F + 9);
    let good = stored(&bytes, MIN_FRAME);
    let frames = Frames::open(&good, bytes.len() as u64).unwrap();
    let mut out = vec![1; 5];
    for n in [frames.count(), frames.count() + 1, u64::MAX] {
        let said = frames.decode(n, &mut out).unwrap_err().to_string();
        assert!(said.contains("not as many as were asked"), "{said}");
        assert!(out.is_empty());
    }
    frames.decode(1, &mut out).unwrap();
    assert!(out == bytes[F..]);
}

/// A buffer that had a longer frame has room for more than is asked.
#[test]
fn a_buffer_that_is_used_again_takes_no_more_than_is_asked_for() {
    let mut encoder = Encoder::new().unwrap();
    let long = encoder.encode(&vec![7; F]).unwrap();
    let mut out = Vec::new();
    decode_frame(&long, F, &mut out).unwrap();
    for want in [0, 9, F - 1] {
        let said = decode_frame(&long, want, &mut out).unwrap_err();
        assert!(said.to_string().contains("cannot be decoded"), "{said}");
        assert!(out.is_empty());
    }
    decode_frame(&long, F, &mut out).unwrap();
    assert!(out == vec![7; F]);
    // more than any frame has is refused before it is asked of memory
    for want in [MAX_FRAME as usize + 1, usize::MAX] {
        let said = decode_frame(&long, want, &mut out).unwrap_err();
        assert!(said.to_string().contains("no frame has"), "{said}");
    }
}
