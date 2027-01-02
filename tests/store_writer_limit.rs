//! A writer whose write was not whole: the next one cuts what was
//! left of it, and what is published then is what a reader finds.
//! The write is ended by the limit of the length of a file, which is
//! of the whole process: the file has one test, and is of Unix.
#![cfg(unix)]

use std::path::Path;

use aildb::error::Error;
use aildb::format::bytes::put_f32s;
use aildb::format::record::Record;
use aildb::format::{Header, Measure};
use aildb::store::{Index, NewSegment, Writer};

fn add(w: &mut Writer, tag: &str, n: usize) -> aildb::error::Result<()> {
    let mut vectors = Vec::new();
    let mut records = Vec::new();
    for i in 0..n {
        put_f32s(&mut vectors, &[i as f32, 1.0, -1.0]);
        records.push(Record::new(format!("{tag}{i}")));
    }
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &records,
        data: None,
        integers: false,
        groups: None,
    })
}

fn names(path: &Path) -> Vec<String> {
    let index = Index::open(path).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            out.push(records.get(i).unwrap().name.to_string());
        }
    }
    out
}

/// The limit of the length of a file that the process was started
/// with, which a write may reach and which is put back.
fn inherited() -> libc::rlim_t {
    // the call reads what the system keeps for this process into a
    // value of the stack
    unsafe {
        let mut now = std::mem::zeroed::<libc::rlimit>();
        assert_eq!(libc::getrlimit(libc::RLIMIT_FSIZE, &mut now), 0);
        now.rlim_cur
    }
}

/// No file of the process is written beyond `most`. A write that
/// would go further is ended with an error where it is, and not with
/// the signal that ends the process.
fn limit(most: libc::rlim_t) {
    // the calls change what the system keeps for this process and
    // touch no memory of it: the limit that cannot be raised again
    // is left as it is
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        let mut now = std::mem::zeroed::<libc::rlimit>();
        assert_eq!(libc::getrlimit(libc::RLIMIT_FSIZE, &mut now), 0);
        now.rlim_cur = most;
        assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &now), 0);
    }
}

/// The bytes that the files of the test have at most.
const FILES: u64 = 1 << 16;

#[test]
fn a_write_that_was_not_whole_is_cut_by_the_next() {
    // the limit the process was started with is put back after each
    // write that is to fail, and one that is below what the test
    // writes leaves nothing to show
    let before = inherited();
    if before < FILES as libc::rlim_t {
        eprintln!("the limit of the length of a file is {before} bytes: the test is not run");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut w = Writer::create(&path, Header::new(3, Measure::Dot).unwrap()).unwrap();
    add(&mut w, "a", 1).unwrap();
    let first = w.publish().unwrap();

    // a segment of which some bytes are written
    limit((first + 40) as libc::rlim_t);
    let failed = add(&mut w, "b", 200);
    limit(before);
    assert!(matches!(failed, Err(Error::Io(..))), "{failed:?}");
    assert!(std::fs::metadata(&path).unwrap().len() > first);
    // another in its place, and a root of which seven bytes are
    // written
    add(&mut w, "c", 2).unwrap();
    let staged = std::fs::metadata(&path).unwrap().len();
    limit((staged + 7) as libc::rlim_t);
    let failed = w.publish();
    limit(before);
    assert!(matches!(failed, Err(Error::Io(..))), "{failed:?}");
    assert_eq!(std::fs::metadata(&path).unwrap().len(), staged + 7);
    assert_eq!(names(&path), ["a0"]);

    // the writer publishes again: the file is as long as it says, and
    // a reader finds what was published
    let second = w.publish().unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().len(), second);
    assert_eq!(names(&path), ["a0", "c0", "c1"]);
    let index = Index::open(&path).unwrap();
    assert_eq!((index.root().sequence, index.tail()), (2, 0));
    assert!(second < FILES);

    // a root of which some bytes are written over zeros that could not
    // be cut: the file is as long as the root says, and it is not whole
    #[cfg(feature = "failpoints")]
    {
        drop(index);
        drop(w);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.resize(bytes.len() + 4096, 0);
        std::fs::write(&path, &bytes).unwrap();
        aildb::hook::fail(Some("cut"));
        let mut w = Writer::append(&path).unwrap();
        aildb::hook::fail(None);
        limit((second + 40) as libc::rlim_t);
        let failed = w.publish();
        limit(before);
        assert!(matches!(failed, Err(Error::Io(..))), "{failed:?}");
        assert_eq!(names(&path), ["a0", "c0", "c1"]);
        w.publish().unwrap();
        assert_eq!(names(&path), ["a0", "c0", "c1"]);
        assert_eq!(Index::open(&path).unwrap().root().sequence, 3);
    }
}
