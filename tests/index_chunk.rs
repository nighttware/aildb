//! How a file is cut into the chunks of an index.

use aildb::index::chunk::{Chunk, Limits, Streamed, cut, language, stream, text};

fn limits(lines: usize, bytes: usize) -> Limits {
    Limits { lines, bytes }
}

#[test]
fn what_is_text() {
    assert_eq!(text(b"a\tb\r\nc\x0c"), Some("a\tb\r\nc\x0c"));
    assert_eq!(text("ação\n".as_bytes()), Some("ação\n"));
    assert_eq!(text(b""), Some(""));
    assert_eq!(text(b"a\x00b"), None);
    assert_eq!(text(b"a\x1bb"), None);
    assert_eq!(text(b"a\x7fb"), None);
    assert_eq!(text(b"a\xffb"), None);
    // a sequence of UTF-8 that is cut
    assert_eq!(text(&"ação".as_bytes()[..2]), None);
}

#[test]
fn whole_lines_up_to_the_limits() {
    let file = "1\n2\n3\n4\n5\n";
    let chunks = cut(file, limits(2, 1500));
    let places: Vec<(usize, usize, &str)> = chunks
        .iter()
        .map(|c| (c.start, c.end, c.text.as_str()))
        .collect();
    assert_eq!(places, [(1, 2, "1\n2\n"), (3, 4, "3\n4\n"), (5, 5, "5\n")]);
    // the limit of bytes ends a chunk before the line that passes it
    let file = format!(
        "{}\n{}\n{}\n",
        "a".repeat(30),
        "b".repeat(30),
        "c".repeat(30)
    );
    let chunks = cut(&file, limits(40, 64));
    assert_eq!(chunks.len(), 2);
    assert_eq!((chunks[0].start, chunks[0].end), (1, 2));
    assert_eq!((chunks[1].start, chunks[1].end), (3, 3));
    // every byte of the file is in one chunk, in order
    let all: String = chunks.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(all, file);
}

#[test]
fn a_blank_line_ends_a_chunk_that_is_half_full() {
    // lines of six words, so that a chunk has its least words soon
    let (a, b, c) = ("a a a a a a\n", "b b b b b b\n", "c c c c c c\n");
    let file = format!("{a}\n{b}{c}\n{a}{b}{c}");
    let chunks = cut(&file, limits(8, 1500));
    // the first blank line comes too early; the second ends a chunk
    assert_eq!(
        chunks,
        [
            Chunk {
                start: 1,
                end: 5,
                text: format!("{a}\n{b}{c}\n")
            },
            Chunk {
                start: 6,
                end: 8,
                text: format!("{a}{b}{c}")
            }
        ]
    );
}

#[test]
fn a_blank_line_ends_no_chunk_of_a_few_words() {
    use aildb::index::chunk::{LEAST_WORDS, cut_with};
    assert_eq!(LEAST_WORDS, 16);
    let places = |chunks: &[Chunk]| -> Vec<(usize, usize)> {
        chunks.iter().map(|c| (c.start, c.end)).collect()
    };
    // two headings and a paragraph: the headings are half of a chunk
    // of six lines and nine words, and are kept with the lines under
    // them, up to the limit
    let file = "# Shift handover, packing hall\n\n## Night shift to morning shift\n\n\
        The shrink wrapper on line 2 stopped twice with a film break. The\n\
        roll was changed at 03:40 and the tension set back to 4.\n\n\
        Conveyor C7 runs with the guard of its tail drum removed.\n";
    let chunks = cut(file, limits(6, 400));
    assert_eq!(places(&chunks), [(1, 6), (7, 8)]);
    assert!(chunks[0].text.starts_with("# Shift"));
    assert!(chunks[0].text.ends_with("set back to 4.\n"));
    // every byte of the file is in one chunk, in order
    let all: String = chunks.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(all, file);
    // as it was cut before, and as a page of a PDF file is
    assert_eq!(
        places(&cut_with(file, limits(6, 400), 0)),
        [(1, 4), (5, 7), (8, 8)]
    );
    // what has neither a letter nor a digit is no word: 15 words and
    // signs are fewer than 16, and one word more is enough
    let few = format!("{}# --- *** |\n\nnext\n", "word ".repeat(15));
    assert_eq!(places(&cut(&few, limits(2, 1500))), [(1, 2), (3, 3)]);
    assert_eq!(places(&cut(&few, limits(4, 1500))), [(1, 3)]);
    let enough = format!("{}\n\nnext\n", "word ".repeat(16));
    assert_eq!(places(&cut(&enough, limits(4, 1500))), [(1, 2), (3, 3)]);
    // the limits end a chunk of a few words as they end any other
    let sparse = "a\n\nb\n\nc\n\nd\n";
    assert_eq!(places(&cut(sparse, limits(4, 1500))), [(1, 4), (5, 7)]);
    assert_eq!(
        places(&cut_with(sparse, limits(4, 1500), 0)),
        [(1, 2), (3, 4), (5, 6), (7, 7)]
    );
}

#[test]
fn a_long_line_is_cut_at_characters() {
    // 100 characters of two bytes each, and a limit that is odd
    let line = "é".repeat(100);
    let file = format!("short\n{line}\nlast");
    let chunks = cut(&file, limits(40, 65));
    assert_eq!(chunks[0].text, "short\n");
    let pieces = &chunks[1..chunks.len() - 1];
    assert!(pieces.len() >= 4);
    for p in pieces {
        assert_eq!((p.start, p.end), (2, 2));
        assert!(p.text.len() <= 65);
    }
    let joined: String = pieces.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(joined, format!("{line}\n"));
    let last = chunks.last().unwrap();
    assert_eq!((last.start, last.end, last.text.as_str()), (3, 3, "last"));
}

#[test]
fn blank_chunks_are_not_kept() {
    assert_eq!(cut("", Limits::default()), []);
    assert_eq!(cut("\n \n\t\r\n", Limits::default()), []);
    let chunks = cut("\n\n\n\nx\n", limits(2, 1500));
    assert_eq!(chunks.len(), 1);
    assert_eq!((chunks[0].start, chunks[0].end), (5, 5));
}

#[test]
fn the_language_of_a_path() {
    assert_eq!(language("src/main.rs"), "rust");
    assert_eq!(language("a/b/README.MD"), "markdown");
    assert_eq!(language("Makefile"), "make");
    assert_eq!(language("docs/Containerfile"), "dockerfile");
    assert_eq!(language("x.aiw"), "ail");
    assert_eq!(language("notes"), "text");
    assert_eq!(language("a.dir/notes"), "text");
    assert_eq!(language("x.unknown"), "text");
}

/// A reader that gives at most `most` bytes at a time.
struct Slow<'a>(&'a [u8], usize);

impl std::io::Read for Slow<'_> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.len().min(self.1).min(to.len());
        to[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Ok(n)
    }
}

fn streamed(bytes: &[u8], most: usize, limits: Limits) -> (Streamed, Vec<Chunk>) {
    let mut chunks = Vec::new();
    let done = stream(
        Slow(bytes, most),
        std::path::Path::new("file"),
        limits,
        &mut |c| {
            chunks.push(c);
            Ok(true)
        },
    )
    .unwrap();
    (done, chunks)
}

#[test]
fn a_text_read_in_parts_is_cut_as_the_whole_of_it() {
    let long = "é".repeat(700);
    let texts = [
        String::new(),
        "one line and no end".to_string(),
        "1\n2\n3\n4\n5\n".to_string(),
        "a\r\n\r\nb\r\n".to_string(),
        "\n\n\n".to_string(),
        format!("before\n{long}\nafter\n"),
        long.clone(),
        format!("x{long}\n\n{long}"),
        // a line of the limit to the byte, and one of a byte more
        format!("{}\n{}\n", "a".repeat(63), "b".repeat(64)),
        (0..3000)
            .map(|i| match i % 7 {
                0 => "\n".to_string(),
                3 => format!("line {i} {}\n", "ação ".repeat(i % 40)),
                _ => format!("line {i}\n"),
            })
            .collect(),
    ];
    for text in &texts {
        for limits in [limits(40, 1500), limits(3, 64), limits(1, 65)] {
            let whole = cut(text, limits);
            for most in [1, 7, 64, 1 << 20] {
                let (done, chunks) = streamed(text.as_bytes(), most, limits);
                assert_eq!(chunks, whole, "{most} bytes at a time, {limits:?}");
                assert!(done.text && done.whole);
                assert_eq!(done.bytes, text.len() as u64);
                assert_eq!(done.chunks, whole.len() as u64);
            }
        }
    }
    // the sum is the SHA-256 of the bytes
    let (done, _) = streamed(b"abc", 2, limits(40, 1500));
    assert_eq!(
        done.sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn what_is_no_text_ends_the_reading() {
    let l = limits(40, 64);
    // a byte no text has, in a line and in a line of many bytes
    for bytes in [
        &b"one\ntwo\x00\nthree\n"[..],
        &[&[b'a'; 500][..], &b"\x1b"[..], &[b'a'; 500][..]].concat(),
        // bytes that are no UTF-8
        b"one\n\xff\n",
        &[&[b'a'; 500][..], &b"\xff"[..], &[b'a'; 500][..]].concat(),
        // a character that is cut by the end
        &"ação".as_bytes()[..2],
    ] {
        for most in [1, 64, 1 << 20] {
            let (done, _) = streamed(bytes, most, l);
            assert!(!done.text, "{bytes:?}");
            assert_eq!(done.sha256, "");
        }
    }
}

#[test]
fn a_reading_that_is_ended() {
    let text = "a\n\n".repeat(100);
    let mut seen = 0;
    let done = stream(
        text.as_bytes(),
        std::path::Path::new("file"),
        limits(1, 64),
        &mut |_| {
            seen += 1;
            Ok(seen < 3)
        },
    )
    .unwrap();
    assert_eq!(seen, 3);
    assert!(done.text && !done.whole);
    assert_eq!(done.sha256, "");
}

#[test]
fn a_long_line_is_looked_through_once() {
    // 32 MiB with no end of a line, at the least limit of a chunk: a
    // reading that looked for the end again after every piece would
    // take minutes here
    let line = vec![b'a'; 32 << 20];
    let started = std::time::Instant::now();
    let (done, chunks) = streamed(&line, 1 << 16, limits(40, 64));
    assert_eq!(chunks.len(), (32 << 20) / 64);
    assert!(chunks.iter().all(|c| (c.start, c.end) == (1, 1)));
    assert!(done.text && done.whole);
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}

#[test]
#[allow(deprecated)]
fn the_limit_of_a_pdf_file_is_still_named() {
    // a program written for aildb 0.3.0 may name it
    assert_eq!(aildb::index::chunk::MAX_PDF, 64 << 20);
}
