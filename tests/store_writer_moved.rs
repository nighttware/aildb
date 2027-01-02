//! A later index is copied over the file of a writer that has something
//! to take back, to do again or to write over: its root stays, and the
//! writer is `Error::Busy`. The same without the copy goes on as ever.
//! The points of the feature `failpoints` are of the whole process: the
//! file has one test.
#![cfg(feature = "failpoints")]

use std::path::Path;

use aildb::error::{Error, Result};
use aildb::format::{Header, Measure};
use aildb::store::{Found, Index, Writer, compact};

/// An index of one attachment and a later one of two, which begins with
/// the same bytes.
fn snapshots(path: &Path) -> (Vec<u8>, Vec<u8>) {
    let mut w = Writer::create(path, Header::new(2, Measure::Cosine).unwrap()).unwrap();
    w.attach("a", 5, &mut &b"first"[..]).unwrap();
    w.publish().unwrap();
    let base = std::fs::read(path).unwrap();
    w.attach("b", 6, &mut &b"second"[..]).unwrap();
    w.publish().unwrap();
    let later = std::fs::read(path).unwrap();
    assert!(later.starts_with(&base));
    (base, later)
}

#[test]
fn a_root_that_came_after_that_of_a_writer_stays() {
    let top = tempfile::tempdir().unwrap();
    let path = top.path().join("x.aildb");
    let (base, later) = snapshots(&path);
    let room = (later.len() - base.len() - 32) as u64;
    type Step<'a> = &'a dyn Fn(&mut Writer) -> Result<()>;
    let none: Step = &|_| Ok(());
    let publish: Step = &|w| w.publish().map(|_| ());
    let attach: Step = &|w| w.attach("c", 5, &mut &b"third"[..]);
    let short: Step = &|w| {
        assert!(w.attach("c", 10, &mut &b"abc"[..]).is_err());
        Ok(())
    };
    let filled: Step = &|w| w.attach("c", room, &mut std::io::repeat(1));
    // what the writer did, what it does next, whether its file is cut,
    // and the bytes that the file has after its root as it begins
    for (what, before, next, uncut, tail) in [
        (
            "published after a write that failed",
            short,
            publish,
            false,
            0,
        ),
        ("written after a write that failed", short, attach, false, 0),
        ("published over zeros", none, publish, true, room + 32),
        ("written over zeros", none, attach, true, room + 32),
        ("written over more zeros", attach, attach, true, 4096),
        ("taken back", filled, none, false, 0),
        ("taken back to zeros", filled, none, true, 0),
    ] {
        for copied in [true, false] {
            let mut bytes = base.clone();
            bytes.resize(base.len() + tail as usize, 0);
            std::fs::write(&path, &bytes).unwrap();
            aildb::hook::fail(uncut.then_some("cut"));
            let mut w = Writer::append(&path).unwrap();
            let mark = w.mark();
            before(&mut w).unwrap();
            let len = std::fs::metadata(&path).unwrap().len();
            // as long as the file is, where it is longer
            let mut other = later.clone();
            other.resize(other.len().max(len as usize), 0);
            if copied {
                std::fs::write(&path, &other).unwrap();
            }
            let done = match what.starts_with("taken") {
                true => w.back_to(&mark),
                false => next(&mut w),
            };
            if copied {
                assert!(matches!(done, Err(Error::Busy(_))), "{what}: {done:?}");
                drop(w);
                assert!(std::fs::read(&path).unwrap() == other, "{what}");
                let index = Index::open(&path).unwrap();
                index.verify().unwrap();
                assert_eq!(index.attachments().len(), 2, "{what}");
            } else {
                done.unwrap();
                w.publish().unwrap();
                drop(w);
                let index = Index::open(&path).unwrap();
                index.verify().unwrap();
                assert_eq!(
                    index.attachment("a").unwrap().unwrap().bytes().unwrap(),
                    &b"first"[..]
                );
            }
        }
    }
    aildb::hook::fail(None);
    inside_an_attachment(&top.path().join("inside.aildb"));
    damaged(&top.path().join("damaged.aildb"));
}

/// Where the writer is to write over zeros, the later index has an
/// attachment, whose bytes are there what the writer wrote last and
/// zeros after it: that it looks like its own does not say that it is.
fn inside_an_attachment(path: &Path) {
    let (base, _) = snapshots(path);
    std::fs::write(path, &base).unwrap();
    let steps = |w: &mut Writer| {
        w.attach("c", 32, &mut &[1; 32][..]).unwrap();
        let at = w.length().unwrap().min(base.len() as u64 + 64) as usize;
        w.attach("d", 5, &mut &b"hello"[..]).unwrap();
        at
    };
    let mut w = Writer::append(path).unwrap();
    let at = steps(&mut w);
    drop(w);
    let mut bytes = vec![0; 32];
    bytes.extend_from_slice(&std::fs::read(path).unwrap()[at..]);
    bytes.resize(512, 0);
    std::fs::write(path, &base).unwrap();
    let mut w = Writer::append(path).unwrap();
    w.attach("b", 512, &mut &bytes[..]).unwrap();
    w.publish().unwrap();
    drop(w);
    let later = std::fs::read(path).unwrap();

    let mut zeros = base.clone();
    zeros.resize(later.len(), 0);
    std::fs::write(path, &zeros).unwrap();
    aildb::hook::fail(Some("cut"));
    let mut w = Writer::append(path).unwrap();
    aildb::hook::fail(None);
    steps(&mut w);
    std::fs::write(path, &later).unwrap();
    let done = w.attach("e", 5, &mut &b"world"[..]);
    assert!(matches!(done, Err(Error::Busy(_))), "{done:?}");
    assert!(std::fs::read(path).unwrap() == later);
    drop(w);
    Index::open(path).unwrap().verify().unwrap();
}

/// A root that has not its CRC-32 is none to a reader, and is no other
/// writer's: the index before it is found, compacted and appended to.
/// Where a whole one is after it, a reader takes that one.
fn damaged(path: &Path) {
    let (base, later) = snapshots(path);
    let mut torn = later.clone();
    *torn.last_mut().unwrap() ^= 1;
    std::fs::write(path, &torn).unwrap();
    let (found, index) = Found::open(path).unwrap();
    assert_eq!(index.end(), base.len() as u64);
    drop(index);
    assert!(found.is_at(path));
    compact(path).unwrap();
    assert_eq!(Index::open(path).unwrap().verify().unwrap().tail, 0);
    std::fs::write(path, &torn).unwrap();
    Writer::append(path).unwrap().publish().unwrap();
    assert_eq!(Index::open(path).unwrap().verify().unwrap().tail, 0);

    // the writer has zeros, and gets the damaged root and a whole one
    let root = Index::open(path).unwrap().root_at() as usize;
    let root = std::fs::read(path).unwrap()[root..].to_vec();
    let mut other = torn.clone();
    other.extend_from_slice(&root);
    let mut zeros = base.clone();
    zeros.resize(other.len(), 0);
    std::fs::write(path, &zeros).unwrap();
    aildb::hook::fail(Some("cut"));
    let mut w = Writer::append(path).unwrap();
    aildb::hook::fail(None);
    std::fs::write(path, &other).unwrap();
    let done = w.attach("c", 5, &mut &b"third"[..]);
    assert!(matches!(done, Err(Error::Busy(_))), "{done:?}");
    assert!(std::fs::read(path).unwrap() == other);
}
