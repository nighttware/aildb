//! A later index is copied over the file of a writer that has something
//! to take back, to do again or to write over: its root stays, and the
//! writer is `Error::Busy`. The same without the copy goes on as ever.
//! The points of the feature `failpoints` are of the whole process: the
//! file has one test.
#![cfg(feature = "failpoints")]

use std::path::Path;

use aildb::error::{Error, Result};
use aildb::format::{Header, Measure};
use aildb::store::{Index, Writer};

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
                assert_eq!(index.attachment("a").unwrap(), Some(&b"first"[..]));
            }
        }
    }
    aildb::hook::fail(None);
}
