//! A compaction into a file of version 2: an index of version 1 is
//! written in it when that is asked for, what is compressed is copied
//! as it is, and attachments of the same bytes are one block.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use aildb::format::attachment::Form;
use aildb::format::bytes::crc;
use aildb::format::{Header, Measure};
use aildb::store::{Index, Report, Writer, compact, compress};

fn text(seed: usize, len: usize) -> Vec<u8> {
    (seed..)
        .flat_map(|i| format!("line {i} of a text\n").into_bytes())
        .take(len)
        .collect()
}

fn attach(w: &mut Writer, name: &str, bytes: &[u8]) {
    w.attach(name, bytes.len() as u64, &mut &bytes[..]).unwrap();
}

fn made(path: &Path, all: &[(&str, &[u8])]) {
    let header = Header::new(3, Measure::Dot).unwrap();
    let mut w = Writer::create(path, header).unwrap();
    for (name, bytes) in all {
        attach(&mut w, name, bytes);
    }
    w.sections().insert("other".into(), b"kept".to_vec());
    w.publish().unwrap();
}

/// What `check` says of the index, which has these attachments.
fn has(path: &Path, all: &[(&str, &[u8])]) -> Report {
    let index = Index::open(path).unwrap();
    let report = index.verify().unwrap();
    let names: Vec<&str> = index.attachments().keys().map(|k| k.as_str()).collect();
    assert_eq!(names, all.iter().map(|a| a.0).collect::<Vec<_>>());
    for (name, bytes) in all {
        let payload = index.attachment(name).unwrap().unwrap();
        assert!(payload.bytes().unwrap() == *bytes, "{name}");
    }
    let attached: u64 = all.iter().map(|a| a.1.len() as u64).sum();
    assert_eq!(report.attached, attached);
    report
}

fn blocks(path: &Path) -> usize {
    let index = Index::open(path).unwrap();
    let all: BTreeSet<u64> = index.attachments().values().map(|a| a.offset).collect();
    all.len()
}

#[test]
fn an_index_of_the_first_version_is_written_in_the_second_when_it_is_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let long = text(0, 3 << 20);
    let all: [(&str, &[u8]); 4] = [
        ("a", &long),
        ("b", b"short"),
        ("c", b""),
        ("d", &long[..9000]),
    ];
    made(&path, &all);
    let before = has(&path, &all);
    assert_eq!((before.version, before.stored), (1, before.attached));
    // a compaction that is not asked for it leaves the version
    compact(&path).unwrap();
    let same = has(&path, &all);
    assert_eq!((same.version, same.stored), (1, same.attached));

    let done = compress(&path).unwrap();
    assert_eq!(done.bytes_after, std::fs::metadata(&path).unwrap().len());
    assert!(done.bytes_after < done.bytes_before / 2);
    let after = has(&path, &all);
    assert_eq!((after.version, after.detached), (2, 0));
    assert!(after.stored < after.attached / 2);
    {
        let index = Index::open(&path).unwrap();
        assert_eq!(index.root().sections["other"], b"kept");
        assert_eq!(index.attachments()["a"].form, Form::Frames);
        assert_eq!(index.attachments()["b"].form, Form::Raw);
    }

    // again, asked for or not, it is the same file: what is
    // compressed is copied
    let bytes = std::fs::read(&path).unwrap();
    compact(&path).unwrap();
    assert!(std::fs::read(&path).unwrap() == bytes);
    compress(&path).unwrap();
    assert!(std::fs::read(&path).unwrap() == bytes);
    assert_eq!(common::temporary(dir.path()), Vec::<String>::new());
}

#[test]
fn equal_attachments_are_one_block_until_the_last_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let (one, raw) = (text(0, 50_000), b"raw".to_vec());
    made(
        &path,
        &[
            ("a", &one),
            ("b", &raw),
            ("c", &one),
            ("d", &raw),
            ("e", &one),
            ("f", b""),
            ("g", b""),
        ],
    );
    // in the first version each has a block of its own
    compact(&path).unwrap();
    assert_eq!(blocks(&path), 7);
    compress(&path).unwrap();
    assert_eq!(blocks(&path), 3);
    let report = has(
        &path,
        &[
            ("a", &one),
            ("b", &raw),
            ("c", &one),
            ("d", &raw),
            ("e", &one),
            ("f", b""),
            ("g", b""),
        ],
    );
    assert_eq!((report.attachments, report.detached), (7, 0));

    // one is replaced, and one taken away: nothing is let go
    let other = text(7, 40_000);
    let mut w = Writer::append(&path).unwrap();
    attach(&mut w, "a", &other);
    for name in ["d", "f", "g"] {
        assert!(w.detach(name));
    }
    w.publish().unwrap();
    drop(w);
    let report = has(
        &path,
        &[("a", &other), ("b", &raw), ("c", &one), ("e", &one)],
    );
    // the block of the two that had no byte
    assert_eq!(report.detached, 32);

    // what was taken back names the block again
    let mut w = Writer::append(&path).unwrap();
    let mark = w.mark();
    w.detach("c");
    w.detach("e");
    w.back_to(&mark).unwrap();
    w.detach("c");
    w.publish().unwrap();
    drop(w);
    let report = has(&path, &[("a", &other), ("b", &raw), ("e", &one)]);
    assert_eq!(report.detached, 32);

    // the last name of a block is taken away, and it is no more in use
    let stored = Index::open(&path).unwrap().attachments()["e"].stored;
    let mut w = Writer::append(&path).unwrap();
    w.detach("e");
    w.publish().unwrap();
    drop(w);
    let left: [(&str, &[u8]); 2] = [("a", &other), ("b", &raw)];
    let report = has(&path, &left);
    assert_eq!(report.detached, 32 + 32 + stored.next_multiple_of(8));
    compact(&path).unwrap();
    assert_eq!(has(&path, &left).detached, 0);
    compact(&path).unwrap();
    assert_eq!(has(&path, &left).version, 2);
}

#[test]
fn an_attachment_that_was_appended_becomes_one_with_its_equal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let one = text(0, 50_000);
    made(&path, &[("a", &one)]);
    compress(&path).unwrap();
    let mut w = Writer::append(&path).unwrap();
    attach(&mut w, "b", &one);
    w.publish().unwrap();
    drop(w);
    assert_eq!(blocks(&path), 2);
    compact(&path).unwrap();
    assert_eq!(blocks(&path), 1);
    has(&path, &[("a", &one), ("b", &one)]);
}

#[test]
fn the_same_length_and_sum_are_not_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    // bytes that end with their own CRC-32 have one sum, whatever
    // they are
    let with_sum = |seed: usize| {
        let mut b = text(seed, 5000);
        let sum = crc(&b);
        b.extend_from_slice(&sum.to_le_bytes());
        b
    };
    let (one, other) = (with_sum(1), with_sum(2));
    assert_eq!(crc(&one), crc(&other));
    let all: [(&str, &[u8]); 4] = [("a", &one), ("b", &other), ("c", &one), ("d", &other)];
    made(&path, &all);
    compress(&path).unwrap();
    assert_eq!(blocks(&path), 2);
    has(&path, &all);
}

/// The members of a header are anyone's to set.
#[test]
fn a_header_that_no_reader_takes_writes_over_nothing() {
    use aildb::store::writer::lock;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    made(&path, &[("a", b"a")]);
    let before = std::fs::read(&path).unwrap();
    let good = Header::new(3, Measure::Dot).unwrap();
    for header in [
        Header { version: 0, ..good },
        Header { version: 3, ..good },
        Header {
            dimension: 0,
            ..good
        },
    ] {
        let one = Writer::create(&path, header).err().unwrap();
        let other = Writer::create_held(&path, header, lock(&path).unwrap());
        for e in [one, other.err().unwrap()] {
            assert!(matches!(e, aildb::error::Error::Invalid(_)), "{e}");
        }
    }
    assert!(std::fs::read(&path).unwrap() == before);
    assert_eq!(common::temporary(dir.path()), Vec::<String>::new());
}

/// What was found is the file that was opened, and not another that
/// was put in its place.
#[test]
fn what_was_found_is_not_the_file_that_replaced_it() {
    use aildb::store::Found;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    made(&path, &[("a", b"a")]);
    let (found, index) = Found::open(&path).unwrap();
    assert!(found.is(&std::fs::File::open(&path).unwrap()));
    drop(index);
    compress(&path).unwrap();
    assert!(!found.is(&std::fs::File::open(&path).unwrap()));
}
