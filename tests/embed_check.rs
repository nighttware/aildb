//! What the bytes of a file say against a picture where the reader
//! of pictures of the engine says nothing (`embed::check`): the few
//! files that it gives up without a reason, which are told from a
//! picture that it had no memory for, and the files of JPEG of
//! which it gives points that it read of no scan. No model is
//! needed.

mod common;

use aildb::embed::check::unread;

fn picture() -> Vec<u8> {
    common::png_file(64, 48, |x, y| [x as u8 * 4, y as u8 * 5, 90])
}

/// A chunk of PNG: its length, its name, its bytes and its sum.
fn chunk(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    let mut summed = name.to_vec();
    summed.extend_from_slice(body);
    out.extend_from_slice(&summed);
    out.extend_from_slice(&aildb::format::bytes::crc(&summed).to_be_bytes());
    out
}

#[test]
fn a_stream_with_a_block_of_no_kind_is_no_picture() {
    let whole = picture();
    assert_eq!(unread(&whole), None);
    // the block of the kind 3, for which the reader of llama.cpp
    // gives no picture and no reason
    let bad = common::png_of_no_block(&whole);
    assert_eq!(bad.len(), whole.len());
    let why = unread(&bad).unwrap();
    assert!(why.contains("no stream of DEFLATE"), "{why}");
    // and as many chunks `IDAT` as there are bytes, the two that
    // begin the stream in two chunks
    let at = 8 + 25;
    let length = u32::from_be_bytes([bad[at], bad[at + 1], bad[at + 2], bad[at + 3]]) as usize;
    let stream = &bad[at + 8..at + 8 + length];
    let mut pieces = bad[..at].to_vec();
    for byte in &stream[..4] {
        pieces.extend_from_slice(&chunk(b"IDAT", &[*byte]));
    }
    pieces.extend_from_slice(&chunk(b"tEXt", b"note\0between"));
    pieces.extend_from_slice(&chunk(b"IDAT", &stream[4..]));
    pieces.extend_from_slice(&chunk(b"IEND", &[]));
    assert!(unread(&pieces).is_some());
    // what follows the chunk `IEND` is not of the picture
    let mut after = whole.clone();
    after.extend_from_slice(&chunk(b"IDAT", stream));
    assert_eq!(unread(&after), None);
}

/// A picture of PNG of this size, bits and kind of colours whose
/// packed points are those of `stream`, with a chunk `tRNS` before
/// them if `clear`.
fn headed(width: u32, height: u32, bits: u8, colours: u8, clear: bool, stream: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = width.to_be_bytes().to_vec();
    head.extend_from_slice(&height.to_be_bytes());
    head.extend_from_slice(&[bits, colours, 0, 0, 0]);
    out.extend_from_slice(&chunk(b"IHDR", &head));
    if clear {
        out.extend_from_slice(&chunk(b"tRNS", &[0; 6]));
    }
    out.extend_from_slice(&chunk(b"IDAT", stream));
    out.extend_from_slice(&chunk(b"IEND", &[]));
    out
}

#[test]
fn points_that_the_reader_asks_no_memory_for_are_no_picture() {
    // a stream of one stored block of no byte
    let stream = [0x78, 0x01, 0x01, 0, 0, 0xFF, 0xFF, 0, 0, 0, 1];
    // 16384 by 16384 points are 268435456: of four samples of two
    // bytes they are 2 GiB, one byte more than the reader counts
    let side = 16384;
    let why = unread(&headed(side, side, 16, 6, false, &stream)).unwrap();
    assert!(why.contains("more bytes than a reader lays out"), "{why}");
    // three samples of two bytes and a colour that is clear
    assert!(unread(&headed(side, side, 16, 2, true, &stream)).is_some());
    // and what it does lay out: a point fewer, a sample fewer, one
    // byte a sample, and a palette
    assert_eq!(unread(&headed(side, side - 1, 16, 6, false, &stream)), None);
    assert_eq!(unread(&headed(side, side, 16, 2, false, &stream)), None);
    assert_eq!(unread(&headed(side, side, 8, 6, false, &stream)), None);
    assert_eq!(unread(&headed(side, side, 8, 3, true, &stream)), None);
    assert_eq!(unread(&headed(64, 48, 16, 6, true, &stream)), None);
}

#[test]
fn what_the_reader_says_itself_is_not_said_here() {
    let whole = picture();
    // a file that ends early: in its points, in a chunk, after its
    // head, and one with words where its points would be, as the
    // pictures of the tests of the engine of the tests are
    for end in [whole.len() - 12, whole.len() - 500, 40, 33, 8] {
        assert_eq!(unread(&whole[..end]), None, "{end}");
    }
    let mut words = common::png_head(64, 48);
    words.extend_from_slice(b" zebra stripes savanna ");
    assert_eq!(unread(&words), None);
    // a stream whose sum is another: the reader does not look at it
    let at = 8 + 25;
    let length = u32::from_be_bytes([whole[at], whole[at + 1], whole[at + 2], whole[at + 3]]);
    let mut summed = whole.clone();
    summed[at + 8 + length as usize - 1] ^= 0xFF;
    assert_eq!(unread(&summed), None);
    // a stream that has no points at all
    let mut none = whole[..at].to_vec();
    none.extend_from_slice(&chunk(b"IDAT", &[]));
    none.extend_from_slice(&chunk(b"IEND", &[]));
    assert_eq!(unread(&none), None);
    // and bytes that are no file of the two kinds
    assert_eq!(unread(b"no picture"), None);
    assert_eq!(unread(b""), None);
}

#[test]
fn a_scan_of_a_part_that_the_frame_has_not_is_no_picture() {
    // a frame of three parts, named 1, 2 and 3
    let head = common::jpeg_head(64, 48, 0xC0, 8);
    let scan = |names: &[u8]| {
        let mut out = head.clone();
        out.extend_from_slice(&[0xFF, 0xDA, 0, 6 + 2 * names.len() as u8, names.len() as u8]);
        for name in names {
            out.extend_from_slice(&[*name, 0x00]);
        }
        out.extend_from_slice(&[0, 63, 0]);
        out
    };
    assert_eq!(unread(&scan(&[1, 2, 3])), None);
    assert_eq!(unread(&scan(&[2])), None);
    let why = unread(&scan(&[1, 2, 9])).unwrap();
    assert!(why.contains("its frame has not"), "{why}");
    assert!(unread(&scan(&[7])).is_some());
    // the head of a scan that the reader says itself: of more parts
    // than the frame, of another length, and before any frame
    assert_eq!(unread(&scan(&[1, 2, 3, 9])), None);
    let mut long = scan(&[1, 2, 9]);
    let at = head.len() + 3;
    long[at] += 1;
    assert_eq!(unread(&long), None);
    let mut first = vec![0xFF, 0xD8, 0xFF, 0xDA, 0, 8, 1, 9, 0, 0, 63, 0];
    first.extend_from_slice(&head[2..]);
    assert!(unread(&first).unwrap().contains("before its frame"));
    // and the head as the engine of the tests is given it, with
    // words where the scan would be
    let mut words = common::jpeg_begun(64, 48, 0xC0, 8);
    words.extend_from_slice(b" hammer nail workshop ");
    assert_eq!(unread(&words), None);
}

/// The files of the two orders of the tables: before the frame, as
/// most files have them, and between the frame and the scan.
fn orders(quantization: &[u8], huffman: &[u8]) -> [Vec<u8>; 2] {
    let p = common::jpeg_parts();
    [
        common::jpeg_of(&[&p.application, quantization, huffman, &p.frame, &p.scan]),
        common::jpeg_of(&[&p.application, &p.frame, quantization, huffman, &p.scan]),
    ]
}

#[test]
fn tables_of_another_length_than_they_say_are_no_picture_after_the_frame() {
    let p = common::jpeg_parts();
    assert_eq!((p.quantization[3], p.huffman[3]), (67, 39));
    let [before, after] = orders(&p.quantization, &p.huffman);
    assert_eq!((unread(&before), unread(&after)), (None, None));
    // one byte less is said by each segment, with every byte of the
    // file where it was. Before the frame the reader gives no
    // picture; after the frame it gives the points of no scan. Both
    // are said here
    let less = [
        orders(&common::jpeg_shorter(&p.quantization, 1), &p.huffman),
        orders(&p.quantization, &common::jpeg_shorter(&p.huffman, 1)),
    ];
    for [before, after] in &less {
        let why = unread(before).unwrap();
        assert!(
            why.contains("another length than its segment says"),
            "{why}"
        );
        assert!(why.contains("before its frame"), "{why}");
        let why = unread(after).unwrap();
        assert!(
            why.contains("another length than its segment says"),
            "{why}"
        );
        assert!(why.contains("before a scan"), "{why}");
    }
    // and one byte more, and the tables of Huffman codes cut between
    // the two
    let mut more = p.quantization.clone();
    more[3] += 1;
    assert!(unread(&orders(&more, &p.huffman)[1]).is_some());
    assert!(unread(&orders(&p.quantization, &common::jpeg_shorter(&p.huffman, 10))[1]).is_some());
}

/// A segment with its marker and its length.
fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, marker];
    out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
    out
}

#[test]
fn what_a_reader_takes_between_the_frame_and_the_scan_is_a_picture() {
    let p = common::jpeg_parts();
    let between = |segments: &[&[u8]]| {
        let mut all: Vec<&[u8]> = vec![&p.application, &p.frame];
        all.extend_from_slice(segments);
        all.push(&p.scan);
        common::jpeg_of(&all)
    };
    // numbers of two bytes in a table of quantization, with one of
    // a byte in the same segment
    let mut wide = vec![0x11];
    wide.extend_from_slice(&[0, 8].repeat(64));
    wide.push(0x02);
    wide.extend_from_slice(&[8; 64]);
    let wide = segment(0xDB, &wide);
    // each table of Huffman codes in a segment of its own
    let (dc, ac) = (
        segment(0xC4, &p.huffman[4..23]),
        segment(0xC4, &p.huffman[23..]),
    );
    // an interval, a comment, what an application wrote, also as
    // Adobe does and with no byte at all, the number of the lines,
    // and bytes of 0xFF before a marker
    let interval = segment(0xDD, &[0, 0]);
    let comment = segment(0xFE, b"a comment");
    let adobe = segment(0xEE, b"Adobe\0\x64\0\0\0\0\x01");
    let empty = segment(0xE5, &[]);
    let lines = segment(0xDC, &[0, 48]);
    let mut filled = vec![0xFF, 0xFF, 0xFF];
    filled.extend_from_slice(&p.huffman);
    for segments in [
        &[&p.quantization[..], &p.huffman[..]][..],
        &[&p.quantization, &wide, &dc, &ac],
        &[
            &interval,
            &p.quantization,
            &comment,
            &adobe,
            &empty,
            &filled,
        ],
        &[&p.quantization, &p.huffman, &lines],
        &[],
    ] {
        assert_eq!(unread(&between(segments)), None);
    }
    // a frame of the kind that is read in several scans
    let mut several = p.frame.clone();
    several[1] = 0xC2;
    let file = common::jpeg_of(&[
        &p.application,
        &several,
        &p.quantization,
        &p.huffman,
        &p.scan,
    ]);
    assert_eq!(unread(&file), None);
    // bytes that are no segment between two of them before the
    // frame, which the reader passes
    let file = common::jpeg_of(&[
        &p.application,
        &[0, 0, 7],
        &p.quantization,
        &p.huffman,
        &p.frame,
        &p.scan,
    ]);
    assert_eq!(unread(&file), None);
    // whatever follows the head of the first scan is not looked at:
    // a scan that ends early, and a file without its end
    let whole = between(&[&p.quantization, &p.huffman]);
    assert_eq!(unread(&whole[..whole.len() - 8]), None);
}

#[test]
fn a_file_that_the_reader_ends_before_any_scan_is_no_picture() {
    let p = common::jpeg_parts();
    let between = |segments: &[&[u8]]| {
        let mut all: Vec<&[u8]> = vec![&p.application, &p.quantization, &p.huffman, &p.frame];
        all.extend_from_slice(segments);
        all.push(&p.scan);
        common::jpeg_of(&all)
    };
    assert_eq!(unread(&between(&[])), None);
    // segments that the reader does not take: a table of
    // quantization of a kind and of a number that there is not,
    // tables of Huffman codes of a kind that there is not, of more
    // codes than a table has and of more codes of a length than the
    // length has, an interval of another length, a comment of no
    // length, a second frame, a marker that it does not know, and
    // bytes that are no segment
    let mut kind = p.quantization.clone();
    kind[4] = 0x20;
    let mut number = p.quantization.clone();
    number[4] = 0x04;
    let mut class = p.huffman.clone();
    class[4] = 0x20;
    let mut many = vec![0x00];
    many.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 255, 2, 0, 0, 0, 0, 0, 0]);
    many.extend_from_slice(&[0; 257]);
    let many = segment(0xC4, &many);
    let codes = segment(
        0xC4,
        &[
            0x00, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2,
        ],
    );
    let interval = segment(0xDD, &[0, 0, 0]);
    let comment = [0xFF, 0xFE, 0, 1];
    let unknown = segment(0xC8, &[0, 0]);
    for bad in [
        &kind[..],
        &number,
        &class,
        &many,
        &codes,
        &interval,
        &comment,
        &p.frame,
        &unknown,
        &[0, 0, 7],
    ] {
        let why = unread(&between(&[bad])).unwrap();
        assert!(why.contains("before a scan of it begins"), "{why}");
    }
    // a file that ends after its frame, with its end and without
    let none = common::jpeg_of(&[&p.application, &p.quantization, &p.huffman, &p.frame]);
    let why = unread(&none).unwrap();
    assert!(why.contains("it ends before a scan"), "{why}");
    assert!(unread(&none[..none.len() - 2]).is_some());
    assert!(unread(&common::jpeg_head(64, 48, 0xC0, 8)).is_some());
    // a file that ends in its frame, of which the reader reads the
    // byte that is not there as 0 and gives the points of no scan,
    // and one that ends at each byte of the head of its first scan
    let head = common::jpeg_head(64, 48, 0xC0, 8);
    for less in 1..=6 {
        let why = unread(&head[..head.len() - less]).unwrap();
        assert!(why.contains("it ends in its frame"), "{less}: {why}");
    }
    let begun = common::jpeg_begun(64, 48, 0xC0, 8);
    assert_eq!(unread(&begun), None);
    for less in 1..=9 {
        let why = unread(&begun[..begun.len() - less]).unwrap();
        assert!(why.contains("the head of its first scan"), "{less}: {why}");
    }
    // a scan with its whole head and none of its bytes, at the end
    // of the file and before the marker that ends a picture: the
    // walk ends at the head, so it is a picture here, and the
    // reader gives the points of a scan of no bytes, as it does of
    // a scan that ends early. With one byte less of the head it is
    // none, whatever follows
    let headed = common::jpeg_of(&[
        &p.application,
        &p.quantization,
        &p.huffman,
        &p.frame,
        &p.scan[..10],
    ]);
    assert_eq!(unread(&headed), None);
    assert_eq!(unread(&headed[..headed.len() - 2]), None);
    let less = common::jpeg_of(&[
        &p.application,
        &p.quantization,
        &p.huffman,
        &p.frame,
        &p.scan[..9],
    ]);
    let why = unread(&less[..less.len() - 2]).unwrap();
    assert!(why.contains("the head of its first scan"), "{why}");
    // the same segments before the frame, for which the reader
    // gives no picture
    for bad in [&kind[..], &many, &interval, &unknown] {
        let file = common::jpeg_of(&[
            &p.application,
            bad,
            &p.quantization,
            &p.huffman,
            &p.frame,
            &p.scan,
        ]);
        assert!(unread(&file).unwrap().contains("before its frame"));
    }
    // a number of lines that is another than the height, which the
    // reader says
    let lines = segment(0xDC, &[0, 47]);
    assert_eq!(unread(&between(&[&lines])), None);
}
