//! A run that is ended while it keeps again the originals of an
//! index that an aildb before 0.4.0 wrote last: the originals it did
//! not come to are those of no root it published, and the next run
//! keeps them. The run publishes after each original, where it would
//! after 256 MiB of them, by a point that the test says is to fail,
//! and is told to end at its first root by what the test has done
//! there: both are of the whole process, so the file has one test.
//! With the stop points and the engine of the tests.
#![cfg(all(feature = "failpoints", feature = "fake-embedder"))]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aildb::index::state::MANIFEST;
use aildb::index::{NotKept, Options, Original, original, run};
use aildb::store::{Index, Writer};

fn kept(dir: &Path, path: &str) -> Result<Vec<u8>, NotKept> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    match original(&index, path).unwrap() {
        Original::Kept(bytes) => Ok(bytes.bytes().unwrap().to_vec()),
        Original::NotKept(why) => Err(why),
    }
}

#[test]
fn an_original_of_other_bytes_is_kept_again_after_a_run_that_was_ended() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("recover");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"first\n").unwrap();
    std::fs::write(dir.join("b.txt"), b"blue\n").unwrap();
    let fake = Options {
        model: Some("fake:16".into()),
        ..Default::default()
    };
    run(&dir, &fake, &mut |_| {}).unwrap();
    std::fs::write(dir.join("b.txt"), b"pink\n").unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.originals), (1, 2));
    // the index as a run of aildb 0.3.2 leaves it that found b.txt
    // changed: the records and the list are of the new bytes, the
    // list is of the rules 2 and names no reader, and the section of
    // the originals is as that run found it, with the old bytes,
    // which are as many as the new
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    w.attach("b.txt", 5, &mut &b"blue\n"[..]).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v.as_object_mut().unwrap().remove("readers");
    v["rules"] = serde_json::json!(2);
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
    drop(w);
    assert_eq!(kept(&dir, "b.txt"), Err(NotKept::NotYet));

    // a run that publishes after the original of a.txt and is told
    // to end there, before it comes to b.txt
    let stop = Arc::new(AtomicBool::new(false));
    let told = stop.clone();
    aildb::hook::fail(Some("originals-held"));
    aildb::hook::then("root-written", move || told.store(true, Ordering::Relaxed));
    let ended = Options {
        stop: Some(stop),
        ..Default::default()
    };
    let done = run(&dir, &ended, &mut |_| {}).unwrap();
    aildb::hook::fail(None);
    assert!(done.stopped);
    assert_eq!((done.files, done.records, done.embedded), (2, 2, 0));
    // the root it published names the original it kept, and not the
    // one it did not come to
    assert_eq!(done.originals, 1);
    assert_eq!(kept(&dir, "a.txt"), Ok(b"first\n".to_vec()));
    assert_eq!(kept(&dir, "b.txt"), Err(NotKept::NotYet));
    {
        let index = Index::open(&path).unwrap();
        let names: Vec<&String> = index.attachments().keys().collect();
        assert_eq!(names, ["a.txt"]);
    }

    // the next run keeps it, and embeds nothing
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert!(!done.stopped);
    assert_eq!((done.unchanged, done.embedded, done.originals), (2, 0, 2));
    assert_eq!(kept(&dir, "a.txt"), Ok(b"first\n".to_vec()));
    assert_eq!(kept(&dir, "b.txt"), Ok(b"pink\n".to_vec()));
    // the command writes the bytes that the file has
    let to = top.path().join("returned.txt");
    let r = common::aildb(&[
        "original".as_ref(),
        dir.as_os_str(),
        "b.txt".as_ref(),
        "-o".as_ref(),
        to.as_os_str(),
    ]);
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(
        std::fs::read(&to).unwrap(),
        std::fs::read(dir.join("b.txt")).unwrap()
    );
    // and the run after it has no work: it writes nothing
    let bytes = std::fs::read(&path).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!(
        (done.unchanged, done.changed, done.embedded, done.originals),
        (2, 0, 0, 2)
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
