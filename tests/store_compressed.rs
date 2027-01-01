//! What a writer stores of an attachment in a file of version 2: the
//! frames where they are fewer bytes, the bytes where not, and from
//! a source that it reads once.

mod common;

use std::io::Read;
use std::path::Path;

use aildb::error::Error;
use aildb::format::attachment::Form;
use aildb::format::frames::FRAME;
use aildb::format::{Header, Measure};
use aildb::store::{Index, Writer};

const F: usize = FRAME as usize;

fn header() -> Header {
    Header::new(3, Measure::Dot).unwrap().compressed()
}

fn text(len: usize) -> Vec<u8> {
    (0..)
        .flat_map(|i: u32| format!("line {i} of a text\n").into_bytes())
        .take(len)
        .collect()
}

/// Bytes that no compression makes fewer.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 88172645463325252u64;
    std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state.to_le_bytes()
    })
    .flatten()
    .take(len)
    .collect()
}

/// A source that gives few bytes at a time, each once, and counts them.
struct Once<'a> {
    bytes: &'a [u8],
    given: usize,
}

impl Read for Once<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = out.len().min(70_001).min(self.bytes.len() - self.given);
        out[..n].copy_from_slice(&self.bytes[self.given..self.given + n]);
        self.given += n;
        Ok(n)
    }
}

fn kept(path: &Path, name: &str) -> Vec<u8> {
    let index = Index::open(path).unwrap();
    index.verify().unwrap();
    let payload = index.attachment(name).unwrap().unwrap();
    payload.bytes().unwrap().into_owned()
}

#[test]
fn the_form_is_the_smaller_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let join = |parts: &[Vec<u8>]| parts.concat();
    let cases = [
        ("nothing", Vec::new(), Form::Raw),
        ("a byte", vec![1], Form::Raw),
        ("a text", text(3000), Form::Frames),
        ("a frame", text(F), Form::Frames),
        ("a frame and a byte", text(F + 1), Form::Frames),
        ("many", text(6 * F + 9), Form::Frames),
        ("noise", noise(3000), Form::Raw),
        // smaller, and by less than is worth it
        ("hardly", join(&[noise(20_000), vec![0; 300]]), Form::Raw),
        ("just", join(&[noise(20_000), vec![0; 600]]), Form::Frames),
        ("frames of noise", noise(2 * F + 1), Form::Raw),
        // given up after four frames, with more to read and without
        ("much noise", noise(6 * F + 3), Form::Raw),
        ("four of noise", noise(4 * F), Form::Raw),
        ("noise first", join(&[noise(4 * F), text(3 * F)]), Form::Raw),
        // not given up, and smaller as a whole
        (
            "noise last",
            join(&[text(4 * F), noise(2 * F)]),
            Form::Frames,
        ),
    ];
    let mut w = Writer::create(&path, header()).unwrap();
    for (name, bytes, _) in &cases {
        // more after it, of which nothing is read
        let more = [&bytes[..], b"more"].concat();
        let mut from = Once {
            bytes: &more,
            given: 0,
        };
        w.attach(name, bytes.len() as u64, &mut from).unwrap();
        assert_eq!(from.given, bytes.len(), "{name}");
    }
    w.publish().unwrap();
    drop(w);
    assert_eq!(common::temporary(dir.path()), Vec::<String>::new());
    let index = Index::open(&path).unwrap();
    for (name, bytes, form) in &cases {
        let a = index.attachments()[*name];
        assert_eq!(a.form, *form, "{name}");
        assert_eq!(a.len, bytes.len() as u64, "{name}");
        match form {
            Form::Raw => assert_eq!(a.stored, a.len),
            Form::Frames => assert!(a.stored < a.len),
        }
        assert!(kept(&path, name) == *bytes, "{name}");
    }
}

#[test]
fn a_source_that_ends_or_fails_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    let first = text(5000);
    w.attach("a", 5000, &mut &first[..]).unwrap();
    w.publish().unwrap();
    let before = std::fs::read(&path).unwrap();
    for (bytes, len) in [
        (text(100), 101),
        (text(2 * F), 2 * F + 1),
        // after the frames were given up
        (noise(5 * F), 5 * F + 1),
    ] {
        let e = w.attach("a", len as u64, &mut &bytes[..]).unwrap_err();
        assert!(matches!(e, Error::Invalid(_)), "{e}");
        assert!(e.to_string().contains("ended 1 bytes before"), "{e}");
    }
    struct Fails;
    impl Read for Fails {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("a test says so"))
        }
    }
    for bytes in [text(2 * F), noise(5 * F)] {
        let mut from = (&bytes[..]).chain(Fails);
        let e = w.attach("a", 9 * F as u64, &mut from).unwrap_err();
        // an error of the system, and none of bytes that changed
        assert!(matches!(e, Error::Io(..)), "{e}");
    }
    // what was there is, and the next one follows it
    let other = text(F + 7);
    w.attach("b", other.len() as u64, &mut &other[..]).unwrap();
    w.publish().unwrap();
    drop(w);
    let after = std::fs::read(&path).unwrap();
    assert_eq!(after[..before.len()], before);
    assert_eq!(kept(&path, "a"), first);
    assert!(kept(&path, "b") == other);
    assert_eq!(common::temporary(dir.path()), Vec::<String>::new());
}

#[test]
fn a_writer_goes_back_over_frames_and_appends_after_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let (one, two) = (text(F + 1), text(9000));
    let mut w = Writer::create(&path, header()).unwrap();
    w.attach("a", one.len() as u64, &mut &one[..]).unwrap();
    let mark = w.mark();
    w.attach("a", two.len() as u64, &mut &two[..]).unwrap();
    w.attach("b", two.len() as u64, &mut &two[..]).unwrap();
    w.back_to(&mark).unwrap();
    w.publish().unwrap();
    drop(w);
    assert!(kept(&path, "a") == one);
    assert_eq!(Index::open(&path).unwrap().attachments().len(), 1);

    // a writer of the file has its version, and names what it had
    let mut w = Writer::append(&path).unwrap();
    assert_eq!(w.header(), header());
    w.attach("b", two.len() as u64, &mut &two[..]).unwrap();
    w.publish().unwrap();
    drop(w);
    assert!(kept(&path, "a") == one);
    assert_eq!(kept(&path, "b"), two);
}

#[test]
fn what_was_written_is_looked_at_before_it_is_published() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    w.attach("a", 3, &mut &b"abc"[..]).unwrap();
    w.publish().unwrap();
    let bytes = text(F + 1);
    w.attach("b", bytes.len() as u64, &mut &bytes[..]).unwrap();
    // another program has a byte of its frames be another
    let at = w.attachments()["b"].offset + 32 + w.attachments()["b"].stored - 1;
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(at)).unwrap();
    std::io::Write::write_all(&mut file, b"!").unwrap();
    drop(file);
    assert!(matches!(w.publish(), Err(Error::Busy(_))));
}
