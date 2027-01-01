//! The writer of a file: what a publication makes the index, what is
//! left when there is none, and the lock.

mod common;

use std::path::Path;

use aildb::error::Error;
use aildb::format::bytes::put_f32s;
use aildb::format::record::{Record, Value};
use aildb::format::{Header, Measure};
use aildb::store::{Index, NewSegment, Writer};

fn records(tag: &str, n: usize) -> (Vec<u8>, Vec<Record>) {
    let mut vectors = Vec::new();
    let mut records = Vec::new();
    for i in 0..n {
        put_f32s(&mut vectors, &[i as f32, 1.0, -1.0]);
        records.push(Record::new(format!("{tag}{i}")).with("n", Value::Integer(i as i64)));
    }
    (vectors, records)
}

fn add(w: &mut Writer, tag: &str, n: usize) {
    let (vectors, records) = records(tag, n);
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &records,
        data: None,
        integers: false,
        groups: None,
    })
    .unwrap();
}

fn header() -> Header {
    Header::new(3, Measure::Dot).unwrap()
}

/// The names of the records of an index that were not taken out.
fn names(path: &Path) -> Vec<String> {
    let index = Index::open(path).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let r = index.records(s).unwrap();
        for i in 0..r.len() {
            if !s.is_removed(i as u64) {
                out.push(r.get(i).unwrap().name.to_string());
            }
        }
    }
    out
}

#[test]
fn create_then_append() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 3);
    w.sections().insert("config".into(), b"one".to_vec());
    // nothing has the name until the publication
    assert!(!path.exists());
    w.publish().unwrap();
    drop(w);
    assert!(common::temporary(dir.path()).is_empty());
    assert_eq!(names(&path), ["a0", "a1", "a2"]);
    let first = std::fs::read(&path).unwrap();

    let mut w = Writer::append(&path).unwrap();
    assert_eq!(w.header(), header());
    add(&mut w, "b", 2);
    w.remove(0, 1, 1).unwrap();
    w.sections().insert("config".into(), b"two".to_vec());
    w.publish().unwrap();
    drop(w);
    assert_eq!(names(&path), ["a0", "a2", "b0", "b1"]);
    let index = Index::open(&path).unwrap();
    assert_eq!(index.root().sequence, 2);
    assert_eq!(index.root().sections["config"], b"two");
    // what was written is not changed: the file starts as it was
    let second = std::fs::read(&path).unwrap();
    assert_eq!(&second[..first.len()], &first[..]);
}

#[test]
fn data_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d");
    let (vectors, recs) = records("a", 2);
    let data: [&[u8]; 2] = [b"first text", b""];
    let mut w = Writer::create(&path, header()).unwrap();
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &recs,
        data: Some(&data),
        integers: false,
        groups: None,
    })
    .unwrap();
    w.publish().unwrap();
    drop(w);
    let index = Index::open(&path).unwrap();
    index.verify().unwrap();
    let d = index.data(&index.segments()[0]).unwrap().unwrap();
    assert_eq!(d.get(0).unwrap(), b"first text");
    assert_eq!(d.get(1).unwrap(), b"");
}

#[test]
fn an_index_of_no_records() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("e");
    Writer::create(&path, header()).unwrap().publish().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 32 + 32 + 24);
    assert!(names(&path).is_empty());
}

#[test]
fn a_writer_that_does_not_publish_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    // a new file: the name stays free and the temporary file goes
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 3);
    drop(w);
    assert!(!path.exists());
    assert!(common::temporary(dir.path()).is_empty());

    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 3);
    w.publish().unwrap();
    drop(w);
    let len = std::fs::metadata(&path).unwrap().len();
    // an append: the segment is in the file and not in the index
    let mut w = Writer::append(&path).unwrap();
    add(&mut w, "b", 2);
    w.remove(0, 0, 3).unwrap();
    drop(w);
    assert!(std::fs::metadata(&path).unwrap().len() > len);
    assert_eq!(names(&path), ["a0", "a1", "a2"]);
    // and the next writer cuts it away
    let mut w = Writer::append(&path).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    add(&mut w, "c", 1);
    w.publish().unwrap();
    drop(w);
    assert_eq!(names(&path), ["a0", "a1", "a2", "c0"]);
    // a new file in the place of one: the old one is whole until then
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "z", 1);
    assert_eq!(names(&path), ["a0", "a1", "a2", "c0"]);
    w.publish().unwrap();
    drop(w);
    assert_eq!(names(&path), ["z0"]);
}

#[test]
fn records_taken_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 6);
    add(&mut w, "b", 2);
    w.publish().unwrap();
    drop(w);

    let mut w = Writer::append(&path).unwrap();
    // ranges that touch and overlap become one
    w.remove(0, 4, 1).unwrap();
    w.remove(0, 0, 2).unwrap();
    w.remove(0, 2, 1).unwrap();
    w.remove(0, 1, 3).unwrap();
    assert_eq!(w.root().segments[0].removed, [(0, 5)]);
    for (seg, first, count) in [(0, 6, 1), (0, 5, 2), (0, 0, 0), (2, 0, 1), (0, u64::MAX, 2)] {
        assert!(matches!(
            w.remove(seg, first, count),
            Err(Error::Invalid(_))
        ));
    }
    // a segment of which nothing is left leaves the root
    w.remove(1, 0, 2).unwrap();
    w.publish().unwrap();
    drop(w);
    let index = Index::open(&path).unwrap();
    assert_eq!(index.segments().len(), 1);
    assert_eq!(names(&path), ["a5"]);
    assert_eq!(index.verify().unwrap().removed, 5);
}

#[test]
fn segments_that_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x");
    let mut w = Writer::create(&path, header()).unwrap();
    let (vectors, recs) = records("a", 2);
    let msg = |w: &mut Writer, s: NewSegment| match w.add(&s) {
        Err(Error::Invalid(t)) => t,
        _ => panic!("a segment that is not valid was written"),
    };
    assert_eq!(
        msg(
            &mut w,
            NewSegment {
                vectors: &[],
                records: &[],
                data: None,
                integers: false,
                groups: None,
            }
        ),
        "a segment of no records cannot be written"
    );
    assert_eq!(
        msg(
            &mut w,
            NewSegment {
                vectors: &[&vectors[..20]],
                records: &recs,
                data: None,
                integers: false,
                groups: None,
            }
        ),
        "20 bytes of vectors are not 2 vectors of the dimension 3"
    );
    assert_eq!(
        msg(
            &mut w,
            NewSegment {
                vectors: &[&vectors],
                records: &recs,
                data: Some(&[b"one"]),
                integers: false,
                groups: None,
            }
        ),
        "the data are not one run of bytes for each record"
    );
    let bad = [Record::new("ok"), Record::new("")];
    assert_eq!(
        msg(
            &mut w,
            NewSegment {
                vectors: &[&vectors],
                records: &bad,
                data: None,
                integers: false,
                groups: None,
            }
        ),
        "a name of 0 bytes is not 1 to 65535"
    );
    // nothing of them reached the file: it publishes as an empty index
    w.publish().unwrap();
    drop(w);
    assert!(names(&path).is_empty());
}

#[test]
fn one_writer_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("l");
    Writer::create(&path, header()).unwrap().publish().unwrap();
    let w = Writer::append(&path).unwrap();
    for second in [Writer::append(&path), Writer::create(&path, header())] {
        match second {
            Err(e @ Error::Busy(_)) => {
                assert_eq!(e.status(), 5);
                assert_eq!(
                    e.to_string(),
                    format!("another process is writing {}", path.display())
                );
            }
            _ => panic!("a second writer was let in"),
        }
    }
    // a reader is not kept out
    assert!(names(&path).is_empty());
    drop(w);
    Writer::append(&path).unwrap().publish().unwrap();
    assert_eq!(Index::open(&path).unwrap().root().sequence, 2);
}

#[test]
fn a_file_that_is_no_index_is_not_appended_to() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t");
    std::fs::write(&path, b"some text that is no index of aildb, long enough").unwrap();
    assert!(matches!(Writer::append(&path), Err(Error::Invalid(_))));
    assert!(matches!(
        Writer::append(&dir.path().join("none")),
        Err(Error::Io(..))
    ));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"some text that is no index of aildb, long enough"
    );
}

#[test]
fn a_writer_publishes_more_than_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 2);
    let first = w.publish().unwrap();
    // the file has its name, and the writer still has the lock
    assert_eq!(names(&path), ["a0", "a1"]);
    assert!(common::temporary(dir.path()).is_empty());
    assert!(matches!(Writer::append(&path), Err(Error::Busy(_))));
    add(&mut w, "b", 1);
    w.remove(0, 0, 1).unwrap();
    // what was added is of the index at the next publication
    assert_eq!(names(&path), ["a0", "a1"]);
    let second = w.publish().unwrap();
    assert!(second > first);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), second);
    assert_eq!(names(&path), ["a1", "b0"]);
    let index = Index::open(&path).unwrap();
    assert_eq!(index.root().sequence, 2);
    assert_eq!(index.tail(), 0);
    drop(index);
    drop(w);
    // a writer that is dropped after a publication removes nothing
    assert_eq!(names(&path), ["a1", "b0"]);
}

#[test]
fn segments_that_are_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    // of a new file, and of one that is appended to
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 2);
    let mark = w.mark();
    add(&mut w, "b", 3);
    add(&mut w, "c", 1);
    w.back_to(&mark).unwrap();
    add(&mut w, "d", 1);
    let first = w.publish().unwrap();
    assert_eq!(names(&path), ["a0", "a1", "d0"]);
    let mark = w.mark();
    add(&mut w, "e", 4);
    w.back_to(&mark).unwrap();
    // nothing since the mark: the file is as it was published
    w.back_to(&mark).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), first);
    add(&mut w, "f", 1);
    let second = w.publish().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), second);
    assert_eq!(names(&path), ["a0", "a1", "d0", "f0"]);
    let index = Index::open(&path).unwrap();
    index.verify().unwrap();
    assert_eq!(index.tail(), 0);
    drop(index);
    // a mark of another writer is refused, and nothing is changed
    let mark = w.mark();
    let other = dir.path().join("j.aildb");
    let mut early = Writer::create(&other, header()).unwrap();
    add(&mut early, "g", 1);
    assert!(matches!(early.back_to(&mark), Err(Error::Invalid(_))));
    early.publish().unwrap();
    assert_eq!(names(&other), ["g0"]);
}

#[test]
fn a_mark_is_of_no_use_after_a_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    // a mark of a new writer, which is at the header of the file
    let mut w = Writer::create(&path, header()).unwrap();
    let mark = w.mark();
    add(&mut w, "a", 1);
    let len = w.publish().unwrap();
    assert!(matches!(w.back_to(&mark), Err(Error::Invalid(_))));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    assert_eq!(names(&path), ["a0"]);
    // and one taken between two publications of a writer that appends
    add(&mut w, "b", 2);
    let mark = w.mark();
    add(&mut w, "c", 1);
    let len = w.publish().unwrap();
    assert!(matches!(w.back_to(&mark), Err(Error::Invalid(_))));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    assert_eq!(names(&path), ["a0", "b0", "b1", "c0"]);
    // the writer goes on, and a mark of now holds
    let mark = w.mark();
    add(&mut w, "d", 1);
    w.back_to(&mark).unwrap();
    add(&mut w, "e", 1);
    w.publish().unwrap();
    assert_eq!(names(&path), ["a0", "b0", "b1", "c0", "e0"]);
    drop(w);
    // a writer that appends to the same file is another writer
    let mut again = Writer::append(&path).unwrap();
    assert!(matches!(again.back_to(&mark), Err(Error::Invalid(_))));
    drop(again);
    assert_eq!(names(&path), ["a0", "b0", "b1", "c0", "e0"]);
    Index::open(&path).unwrap().verify().unwrap();
}

#[test]
fn a_mark_of_what_was_taken_back_is_of_no_use() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut w = Writer::create(&path, header()).unwrap();
    let first = w.mark();
    add(&mut w, "a", 1);
    let second = w.mark();
    w.back_to(&first).unwrap();
    // a segment of more bytes where the small one was: the second
    // mark is a place within it
    add(&mut w, "b", 50);
    assert!(matches!(w.back_to(&second), Err(Error::Invalid(_))));
    let len = w.publish().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    assert_eq!(names(&path).len(), 50);
    Index::open(&path).unwrap().verify().unwrap();

    // the mark that was gone back to holds, and so does one before it
    let outer = w.mark();
    add(&mut w, "c", 1);
    let inner = w.mark();
    add(&mut w, "d", 1);
    w.back_to(&inner).unwrap();
    add(&mut w, "e", 2);
    w.back_to(&inner).unwrap();
    add(&mut w, "f", 1);
    w.back_to(&outer).unwrap();
    // and what was after the outer one does no more
    assert!(matches!(w.back_to(&inner), Err(Error::Invalid(_))));
    add(&mut w, "g", 1);
    w.publish().unwrap();
    assert_eq!(names(&path).len(), 51);
    assert!(names(&path).contains(&"g0".to_string()));
    Index::open(&path).unwrap().verify().unwrap();
}

#[test]
fn a_publication_that_is_refused_keeps_the_marks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 1);
    let len = w.publish().unwrap();
    let mark = w.mark();
    add(&mut w, "b", 1);
    // a section whose name a root does not take
    w.sections().insert("Not A Name".to_string(), vec![1]);
    assert!(matches!(w.publish(), Err(Error::Invalid(_))));
    assert_eq!(names(&path), ["a0"]);
    assert_eq!(Index::open(&path).unwrap().root().sequence, 1);
    // without it, what was added is taken back by the mark of before
    w.sections().remove("Not A Name");
    w.back_to(&mark).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    add(&mut w, "c", 1);
    w.publish().unwrap();
    assert_eq!(names(&path), ["a0", "c0"]);
    let index = Index::open(&path).unwrap();
    index.verify().unwrap();
    // the publication that was refused took no sequence
    assert_eq!(index.root().sequence, 2);
}

#[test]
fn a_new_file_that_does_not_get_its_name_is_not_published() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut w = Writer::create(&path, header()).unwrap();
    let mark = w.mark();
    add(&mut w, "a", 1);
    // a directory where the index is to be: the file is written and
    // cannot take its name
    std::fs::create_dir(&path).unwrap();
    assert!(matches!(w.publish(), Err(Error::Io(..))));
    std::fs::remove_dir(&path).unwrap();
    assert!(!path.exists());
    // the mark of before still holds: another segment in the place
    // of the one that was added
    w.back_to(&mark).unwrap();
    add(&mut w, "b", 2);
    std::fs::create_dir(&path).unwrap();
    assert!(matches!(w.publish(), Err(Error::Io(..))));
    std::fs::remove_dir(&path).unwrap();
    // and the publication that gives the name is the first
    let len = w.publish().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), len);
    assert_eq!(names(&path), ["b0", "b1"]);
    let index = Index::open(&path).unwrap();
    index.verify().unwrap();
    assert_eq!((index.root().sequence, index.tail()), (1, 0));
    drop(index);
    // the writer appends to the file that has its name
    add(&mut w, "c", 1);
    w.publish().unwrap();
    assert_eq!(names(&path), ["b0", "b1", "c0"]);
}

/// An index may have the name that its writer would give to the new
/// file: nothing has it until the index is published.
#[test]
fn the_name_of_an_index_is_not_that_of_its_new_file() {
    for name in [".aildb-new", ".AILDB-new"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("{name}.{}.0", std::process::id()));
        let mut w = Writer::create(&path, header()).unwrap();
        add(&mut w, "a", 2);
        assert!(!path.exists());
        w.publish().unwrap();
        drop(w);
        assert_eq!(names(&path), ["a0", "a1"]);
    }
}
