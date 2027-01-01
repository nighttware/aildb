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
