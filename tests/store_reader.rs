//! An index opened from a file: which root is taken, what of it is
//! checked at once and what by `verify`.

mod common;

use aildb::error::Error;
use aildb::format::bytes::{crc, f32s};
use aildb::format::record::ValueRef;
use aildb::store::Index;
use common::{Maker, write};

fn open_err(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    match Index::open(&write(dir.path(), "x", bytes)) {
        Err(Error::Invalid(t)) => t,
        Err(e) => panic!("another error: {e}"),
        Ok(_) => String::new(),
    }
}

fn verify_err(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let index = Index::open(&write(dir.path(), "x", bytes)).unwrap();
    match index.verify() {
        Err(Error::Invalid(t)) => t,
        Err(e) => panic!("another error: {e}"),
        Ok(_) => String::new(),
    }
}

#[test]
fn reads_what_was_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, true).segment("b", 2, false).root();
    let index = Index::open(&m.write(dir.path(), "i")).unwrap();
    assert_eq!(index.header().dimension, 2);
    assert_eq!(index.root().sequence, 1);
    assert_eq!(index.segments().len(), 2);
    let a = &index.segments()[0];
    let v: Vec<f32> = f32s(index.vectors(a)).collect();
    assert_eq!(v, [0.0, 1.0, 1.0, 1.0, 2.0, 1.0]);
    let r = index.records(a).unwrap().get(2).unwrap();
    assert_eq!(r.name, "a2");
    assert_eq!(r.field("n"), Some(ValueRef::Integer(2)));
    let d = index.data(a).unwrap().unwrap();
    assert_eq!(d.get(1).unwrap(), b"data of a1");
    let b = &index.segments()[1];
    assert!(index.data(b).unwrap().is_none());
    assert_eq!(index.records(b).unwrap().get(1).unwrap().name, "b1");
    let report = index.verify().unwrap();
    assert_eq!(
        (report.records, report.removed, report.segments, report.tail),
        (5, 0, 2, 0)
    );
    assert_eq!(report.bytes, m.bytes.len() as u64);
    assert_eq!(report.measure, "l2");
}

#[test]
fn an_index_of_no_records() {
    let mut m = Maker::new();
    m.root();
    assert_eq!(m.bytes.len(), 32 + 32 + 24);
    assert_eq!(verify_err(&m.bytes), "");
}

#[test]
fn the_last_whole_root_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, false).root();
    let first = m.bytes.len();
    m.segment("b", 2, false).root();
    let whole = m.bytes.clone();
    let index = Index::open(&m.write(dir.path(), "two")).unwrap();
    assert_eq!((index.root().sequence, index.root().live()), (2, 5));
    assert_eq!(index.verify().unwrap().tail, 0);

    // an append cut short anywhere leaves the first root in use, and
    // check accepts the file and counts what is after that root
    for cut in first..whole.len() {
        let index = Index::open(&write(dir.path(), "cut", &whole[..cut])).unwrap();
        assert_eq!(
            (index.root().sequence, index.root().live()),
            (1, 3),
            "{cut}"
        );
        assert_eq!(index.end(), first as u64);
        assert_eq!(index.verify().unwrap().tail, (cut - first) as u64);
    }
    // a segment that no root names, and bytes that are no block
    let mut b = whole[..first].to_vec();
    b.extend_from_slice(&common::segment("c", 4, true));
    b.extend_from_slice(&[0xAB; 100]);
    let index = Index::open(&write(dir.path(), "tail", &b)).unwrap();
    assert_eq!(index.root().live(), 3);
    assert_eq!(index.tail(), (b.len() - first) as u64);
    // a last root whose body was damaged: the one before it is in use
    let mut b = whole.clone();
    let n = b.len();
    b[n - 1] ^= 1;
    let index = Index::open(&write(dir.path(), "bad", &b)).unwrap();
    assert_eq!(index.root().sequence, 1);
}

#[test]
fn files_that_are_no_index() {
    let mut m = Maker::new();
    m.segment("a", 3, true).root();
    let good = m.bytes.clone();
    assert_eq!(open_err(&good), "");
    assert_eq!(open_err(&good[..10]), "the file is shorter than a header");
    assert_eq!(open_err(&good[..32]), "the file has no root");
    assert_eq!(
        open_err(b"this file is some text and not an index"),
        "the file does not start as an index of aildb"
    );
    // the only root damaged
    let mut b = good.clone();
    let n = b.len();
    b[n - 1] ^= 1;
    assert_eq!(open_err(&b), "the file has no root");
    // the head of the segment damaged: the count of its records
    let mut b = good.clone();
    b[64] ^= 1;
    assert_eq!(
        open_err(&b),
        "the head of a segment has another CRC-32 than its block says"
    );
    let dir = tempfile::tempdir().unwrap();
    match Index::open(&dir.path().join("none")) {
        Err(Error::Io(t, _)) => assert!(t.starts_with("cannot open ")),
        _ => panic!("a file that is not there was opened"),
    }
    match Index::open(dir.path()) {
        Err(Error::Invalid(t)) => assert!(t.ends_with(" is not a regular file"), "{t}"),
        Err(Error::Io(..)) => {} // Windows refuses to open a directory
        _ => panic!("a directory was opened"),
    }
}

#[test]
fn a_root_that_names_what_the_file_has_not() {
    // a root that names a segment at the place of another root
    let mut m = Maker::new();
    m.segment("a", 3, false).root();
    let root_at = m.bytes.len() as u64 - 32 - 48;
    m.segments[0].offset = root_at;
    m.root();
    assert_eq!(
        open_err(&m.bytes),
        "the root names a segment where the file has none"
    );
    // and one that says another number of records than the segment
    let mut m = Maker::new();
    m.segment("a", 3, false);
    m.segments[0].records = 4;
    m.root();
    assert_eq!(
        open_err(&m.bytes),
        "a segment has another number of records than the root says"
    );
}

#[test]
fn verify_sums_the_parts() {
    let mut m = Maker::new();
    m.segment("a", 3, true).root();
    let good = m.bytes.clone();
    assert_eq!(verify_err(&good), "");
    // the body of the segment starts at 64 and its head is 16 + 3 * 24
    let vectors = 64 + 88;
    let mut b = good.clone();
    b[vectors] ^= 1;
    assert_eq!(open_err(&b), "");
    assert_eq!(
        verify_err(&b),
        "a part of the segment 0 has another CRC-32 than its head says"
    );
    // every byte of every part is summed, and the zeros are checked
    let end = good.len() - 32 - 48;
    for at in vectors..end {
        let mut b = good.clone();
        b[at] ^= 0x10;
        let e = verify_err(&b);
        assert!(
            e == "a part of the segment 0 has another CRC-32 than its head says"
                || e == "the segment 0 has bytes that are not zeros after a part",
            "{at}: {e}"
        );
    }
    // an element that is not finite, with the sum of its part made right
    let mut b = good.clone();
    b[vectors..vectors + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    let sum = crc(&b[vectors..vectors + 24]);
    b[64 + 16 + 4..64 + 16 + 8].copy_from_slice(&sum.to_le_bytes());
    let head = crc(&b[64..64 + 88]);
    b[32 + 24..32 + 28].copy_from_slice(&head.to_le_bytes());
    let block = crc(&b[32..32 + 28]);
    b[32 + 28..64].copy_from_slice(&block.to_le_bytes());
    assert_eq!(
        verify_err(&b),
        "the segment 0 has a vector with an element that is not finite"
    );
}

#[test]
fn verify_follows_the_sequences() {
    let mut m = Maker::new();
    m.segment("a", 1, false).root();
    m.sequence = 5;
    m.root();
    assert_eq!(open_err(&m.bytes), "");
    assert_eq!(
        verify_err(&m.bytes),
        "the roots of the file have sequences that do not rise by 1"
    );
    let mut m = Maker::new();
    m.sequence = 1;
    m.root();
    assert_eq!(
        verify_err(&m.bytes),
        "the roots of the file have sequences that do not rise by 1"
    );
}

#[test]
fn records_taken_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 10, false);
    m.segments[0].removed = vec![(0, 2), (5, 1), (8, 2)];
    m.root();
    let index = Index::open(&m.write(dir.path(), "r")).unwrap();
    let s = &index.segments()[0];
    let out: Vec<u64> = (0..10).filter(|&i| s.is_removed(i)).collect();
    assert_eq!(out, [0, 1, 5, 8, 9]);
    let report = index.verify().unwrap();
    assert_eq!((report.records, report.removed), (5, 5));
}

#[test]
fn the_records_left_within_some_of_a_segment() {
    use aildb::store::{NewSegment, Writer};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let header = aildb::format::Header::new(1, aildb::format::Measure::Dot).unwrap();
    let mut w = Writer::create(&path, header).unwrap();
    let records = vec![aildb::format::record::Record::new("r"); 10];
    w.add(&NewSegment {
        vectors: &[&[0; 40]],
        records: &records,
        data: None,
        integers: false,
        groups: None,
    })
    .unwrap();
    w.remove(0, 3, 2).unwrap();
    w.publish().unwrap();
    drop(w);
    let index = aildb::store::Index::open(&path).unwrap();
    let within = |first, count| index.segments()[0].live_within(first, count);
    assert_eq!(within(0, 10), [(0, 3), (5, 5)]);
    assert_eq!(within(2, 2), [(2, 1)]);
    // before the records that are left after the removed ones, and
    // after those that are left before them
    assert_eq!(within(0, 2), [(0, 2)]);
    assert_eq!(within(6, 4), [(6, 4)]);
    assert_eq!(within(3, 2), []);
}
