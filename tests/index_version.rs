//! Which version of the format an index has: a new one that keeps its
//! files has them compressed, and one that was there stays what it was
//! until `aildb compact --compress` is asked for. The engine is the one
//! of the tests.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use aildb::format::attachment::Form;
use aildb::index::{Options, Summary, original, run};
use aildb::store::{Index, compress};

fn options(model: &str, store: Option<bool>) -> Options {
    Options {
        model: Some(model.into()),
        store,
        ..Default::default()
    }
}

fn text(word: &str) -> String {
    (0..400)
        .map(|i| format!("line {i} of a {word}\n"))
        .collect()
}

fn directory(top: &Path) -> PathBuf {
    let dir = top.join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), text("zebra")).unwrap();
    dir
}

fn go(dir: &Path, model: &str, store: Option<bool>) -> Summary {
    run(dir, &options(model, store), &mut |_| {}).unwrap()
}

/// The version of the index of `dir`, which `check` accepts, and the
/// form in which it has `a.txt`, if it keeps it.
fn is(dir: &Path) -> (u32, Option<Form>) {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let version = index.verify().unwrap().version;
    let form = index.attachments().get("a.txt").map(|a| a.form);
    if form.is_some() {
        let kept = original(&index, "a.txt").unwrap().bytes().unwrap();
        let want = std::fs::read(dir.join("a.txt")).unwrap();
        assert!(kept.unwrap() == want);
    }
    (version, form)
}

#[test]
fn a_new_index_has_its_files_compressed() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path());
    go(&dir, "fake:8", None);
    assert_eq!(is(&dir), (2, Some(Form::Frames)));
    // a run that adds to it, and one that makes it anew
    std::fs::write(dir.join("a.txt"), text("okapi")).unwrap();
    assert!(!go(&dir, "fake:8", None).rebuilt);
    assert_eq!(is(&dir), (2, Some(Form::Frames)));
    assert!(go(&dir, "fake:16", None).rebuilt);
    assert_eq!(is(&dir), (2, Some(Form::Frames)));
    // it stays one where it keeps nothing any more
    go(&dir, "fake:16", Some(false));
    assert_eq!(is(&dir), (2, None));
}

#[test]
fn an_index_of_the_first_version_stays_one() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path());
    // one that keeps nothing has nothing to compress
    go(&dir, "fake:8", Some(false));
    assert_eq!(is(&dir), (1, None));
    go(&dir, "fake:8", Some(true));
    assert_eq!(is(&dir), (1, Some(Form::Raw)));
    assert!(go(&dir, "fake:16", None).rebuilt);
    assert_eq!(is(&dir), (1, Some(Form::Raw)));

    compress(&dir.join(".aildb")).unwrap();
    assert_eq!(is(&dir), (2, Some(Form::Frames)));
    assert!(go(&dir, "fake:8", None).rebuilt);
    assert_eq!(is(&dir), (2, Some(Form::Frames)));
}

/// More than 16 segments are compacted by the run that makes them.
#[test]
fn a_run_that_compacts_keeps_the_version() {
    for (store, want) in [
        (false, (1, Some(Form::Raw))),
        (true, (2, Some(Form::Frames))),
    ] {
        let top = tempfile::tempdir().unwrap();
        let dir = directory(top.path());
        go(&dir, "fake:8", Some(store));
        let mut compacted = false;
        for i in 0..20 {
            std::fs::write(dir.join(format!("{i}.txt")), format!("file {i}\n")).unwrap();
            compacted |= go(&dir, "fake:8", Some(true)).compacted;
        }
        assert!(compacted);
        assert_eq!(is(&dir), want);
    }
}

#[test]
fn build_makes_one_of_the_first_version() {
    let top = tempfile::tempdir().unwrap();
    let records = common::write(top.path(), "r", b"{\"name\":\"a\",\"vector\":[1,0]}\n");
    let out = top.path().join("i");
    let r = common::aildb(&[
        "build".as_ref(),
        out.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
    ]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert_eq!(Index::open(&out).unwrap().header().version, 1);
}

#[test]
fn the_index_of_a_repository_has_its_files_compressed() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path());
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &["commit", "-q", "-m", "one"],
    ] {
        let done = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .status()
            .unwrap();
        assert!(done.success(), "{args:?}");
    }
    let path = dir.to_str().unwrap().replace('\\', "/");
    let url = format!(
        "file://{}{path}",
        if path.starts_with('/') { "" } else { "/" }
    );
    let out = top.path().join("r.aildb");
    let done = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .current_dir(top.path())
        .args(["index", "-r", &url, "-m", "fake:8", "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let index = Index::open(&out).unwrap();
    assert_eq!(index.verify().unwrap().version, 2);
    assert_eq!(index.attachments()["a.txt"].form, Form::Frames);
}

/// The table of the frames of a file is damaged: that is said, and is
/// not taken for a file whose bytes were never kept.
#[test]
fn a_damaged_table_is_an_error_and_is_mended_by_a_run() {
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path());
    std::fs::write(dir.join("b.txt"), text("okapi")).unwrap();
    go(&dir, "fake:8", None);
    let file = dir.join(".aildb");
    let good = std::fs::read(&file).unwrap();
    let a = Index::open(&file).unwrap().attachments()["b.txt"];
    assert_eq!(a.form, Form::Frames);
    // the length of a frame
    let mut bad = good;
    bad[a.offset as usize + 32..a.offset as usize + 36].fill(0);
    let copy = top.path().join("bad.aildb");
    std::fs::write(&copy, &bad).unwrap();
    let to = top.path().join("back");
    let r = common::aildb(&[
        "restore".as_ref(),
        copy.as_os_str(),
        "-o".as_ref(),
        to.as_os_str(),
    ]);
    assert_eq!((r.code, r.out.as_str()), (Some(3), ""), "{}", r.err);
    assert!(r.err.contains("keeps of b.txt"), "{}", r.err);
    assert!(!to.exists());
    let left: Vec<_> = std::fs::read_dir(top.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    let r = common::aildb(&[
        "original".as_ref(),
        copy.as_os_str(),
        "b.txt".as_ref(),
        "-o".as_ref(),
        to.as_os_str(),
    ]);
    assert_eq!(r.code, Some(3), "{}", r.err);

    // a run has the file, and keeps it again with no record embedded
    std::fs::write(&file, bad).unwrap();
    let done = go(&dir, "fake:8", None);
    assert_eq!((done.unchanged, done.embedded, done.originals), (2, 0, 2));
    let index = Index::open(&file).unwrap();
    index.verify().unwrap();
    let kept = original(&index, "b.txt").unwrap().bytes().unwrap();
    assert!(*kept.unwrap() == *text("okapi").as_bytes());
}

/// Bytes that are whole and are not those of the records: what an
/// aildb before 0.4.0 leaves, also where its index was compressed
/// then, and damage where no such aildb wrote the list.
#[test]
fn whole_bytes_of_another_file_are_an_error_but_after_an_old_run() {
    use aildb::index::state::MANIFEST;
    use aildb::store::Writer;
    let top = tempfile::tempdir().unwrap();
    let dir = directory(top.path());
    go(&dir, "fake:8", None);
    let file = dir.join(".aildb");
    let mut w = Writer::append(&file).unwrap();
    w.attach("a.txt", 5, &mut &b"other"[..]).unwrap();
    w.publish().unwrap();
    drop(w);
    let of =
        || original(&Index::open(&file).unwrap(), "a.txt").map(|o| o.bytes().unwrap().is_some());
    let said = of().unwrap_err().to_string();
    assert!(said.contains("are not those its records"), "{said}");

    let mut w = Writer::append(&file).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v["rules"] = serde_json::json!(2);
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
    drop(w);
    assert!(!of().unwrap());
}

/// Ends within the table, which a reader that opens the file does not
/// look at, and what two paths share.
#[test]
fn a_table_that_is_damaged_within_is_mended_by_a_run() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let long = "the zebra walks in a field\n".repeat(24_000);
    for (name, bytes) in [
        ("a.txt", long.as_str()),
        ("same.txt", &long),
        ("z.txt", "an okapi\n"),
    ] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    go(&dir, "fake:8", None);
    let file = dir.join(".aildb");
    aildb::store::compact(&file).unwrap();
    let good = std::fs::read(&file).unwrap();
    let index = Index::open(&file).unwrap();
    let a = index.attachments()["a.txt"];
    assert_eq!(index.attachments()["same.txt"], a);
    assert_eq!(index.damaged().len(), 0);
    drop(index);
    let ends = a.offset as usize + 32 + 8;
    let end = |n: usize| u64::from_le_bytes(good[ends + n * 8..][..8].try_into().unwrap());
    assert_eq!(
        u32::from_le_bytes(good[ends - 4..ends].try_into().unwrap()),
        3
    );

    // an end that is moved and still between its neighbours has the
    // shape of one: a run does not see it, and nothing is given of it
    let mut bad = good.clone();
    bad[ends..][..8].copy_from_slice(&(end(0) + 1).to_le_bytes());
    std::fs::write(&file, &bad).unwrap();
    let done = go(&dir, "fake:8", None);
    assert_eq!((done.unchanged, done.embedded), (3, 0));
    assert!(std::fs::read(&file).unwrap() == bad);
    let back = top.path().join("back");
    for args in [
        &["check".as_ref(), file.as_os_str()][..],
        &[
            "restore".as_ref(),
            file.as_os_str(),
            "-o".as_ref(),
            back.as_os_str(),
        ],
    ] {
        let r = common::aildb(args);
        assert_eq!((r.code, r.out.as_str()), (Some(3), ""), "{}", r.err);
    }
    assert!(!back.exists());

    for (n, to) in [(0, 0), (1, end(0)), (0, end(2) + 1), (1, u64::MAX)] {
        let mut bad = good.clone();
        bad[ends + n * 8..][..8].copy_from_slice(&to.to_le_bytes());
        std::fs::write(&file, bad).unwrap();
        let index = Index::open(&file).unwrap();
        assert!(index.verify().is_err());
        assert!(index.damaged().iter().eq(["a.txt", "same.txt"]));
        drop(index);
        let done = go(&dir, "fake:8", None);
        assert_eq!((done.unchanged, done.embedded, done.originals), (3, 0, 3));
        let index = Index::open(&file).unwrap();
        index.verify().unwrap();
        let back = top.path().join(format!("back-{n}-{to}"));
        let done = aildb::index::restore::restore(&index, &back).unwrap();
        assert_eq!((done.files, done.missing.len()), (3, 0));
        for name in ["a.txt", "same.txt", "z.txt"] {
            let bytes = std::fs::read(back.join(name)).unwrap();
            assert!(bytes == std::fs::read(dir.join(name)).unwrap(), "{name}");
        }
    }
}
