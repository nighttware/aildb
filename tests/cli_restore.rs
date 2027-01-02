//! `aildb restore`: every file that an index keeps, written to a
//! directory again with the bytes it had, and what is refused.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::store::Writer;
use common::{Ran, aildb, aildb_env};
use serde_json::{Value, json};

fn index(dir: &Path, args: &[&str]) {
    let mut all = vec!["index".as_ref(), dir.as_os_str()];
    all.extend(args.iter().map(std::ffi::OsStr::new));
    let above = dir.parent().unwrap().to_str().unwrap();
    let r = aildb_env(&all, &[("GIT_CEILING_DIRECTORIES", above)]);
    assert_eq!(r.code, Some(0), "{}", r.err);
}

fn restore(file: &Path, to: &Path) -> Ran {
    aildb(&[
        "restore".as_ref(),
        file.as_os_str(),
        "-o".as_ref(),
        to.as_os_str(),
    ])
}

/// The names below `dir`, in their order.
fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    all.sort();
    all
}

#[test]
fn every_file_with_its_bytes_and_what_is_missing() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("a/b é")).unwrap();
    let long: String = (0..3000).map(|i| format!("line {i}\r\n")).collect();
    let kept: [(&str, &[u8]); 3] = [
        ("a/b é/long.txt", long.as_bytes()),
        ("a/one.rs", b"fn one() {}"),
        ("top.md", b"# A heading\n\nand a text\n"),
    ];
    for (name, bytes) in kept {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    std::fs::write(dir.join("a/program.bin"), [0u8, 1, 2, 3]).unwrap();
    std::fs::write(dir.join("empty.txt"), b"").unwrap();
    index(&dir, &["-m", "fake:8"]);
    let moved = top.path().join("kept.aildb");
    std::fs::rename(dir.join(".aildb"), &moved).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    // to a directory that is not there, and to one that is empty
    for to in ["new", "there"] {
        let to = top.path().join(to);
        if to.ends_with("there") {
            std::fs::create_dir(&to).unwrap();
        }
        let r = restore(&moved, &to);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
        let line: Value = serde_json::from_str(&r.out).unwrap();
        let why = "the file gave no record, and the bytes of such a file are not kept";
        let bytes: usize = kept.iter().map(|k| k.1.len()).sum();
        assert_eq!(
            line,
            json!({"files": 3, "bytes": bytes, "missing": [
                {"path": "a/program.bin", "reason": why},
                {"path": "empty.txt", "reason": why},
            ]})
        );
        for (name, bytes) in kept {
            assert_eq!(std::fs::read(to.join(name)).unwrap(), bytes, "{name}");
        }
        assert_eq!(names(&to), ["a", "top.md"]);
        assert_eq!(names(&to.join("a")), ["b é", "one.rs"]);
    }

    // what is there is never written over
    let to = top.path().join("new");
    std::fs::write(to.join("top.md"), b"mine").unwrap();
    let r = restore(&moved, &to);
    assert_eq!(r.code, Some(2), "{}", r.err);
    assert!(r.err.contains("is not empty"), "{}", r.err);
    assert_eq!(std::fs::read(to.join("top.md")).unwrap(), b"mine");
}

#[test]
fn an_index_that_keeps_nothing_says_so() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a text").unwrap();
    index(&dir, &["-m", "fake:8", "--store", "off"]);
    let r = restore(&dir, &top.path().join("out"));
    assert_eq!(r.code, Some(0), "{}", r.err);
    let line: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(line["files"], 0);
    assert_eq!(
        line["missing"],
        json!([{"path": "a.txt", "reason": "the index was made with --store off"}])
    );
}

/// An index may come from anyone: a path in it that leaves the
/// directory writes nothing, neither there nor in the directory.
#[test]
fn a_path_that_leaves_the_directory_is_refused() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("aa.txt"), b"a text").unwrap();
    std::fs::write(dir.join("zz.txt"), b"another text").unwrap();
    index(&dir, &["-m", "fake:8"]);
    let file = dir.join(".aildb");
    for path in [
        "../out.txt",
        "/out.txt",
        "a/../../o.txt",
        "./a",
        "a//b",
        ".git/config",
        "a/.GIT/x",
        "",
    ] {
        let mut w = Writer::append(&file).unwrap();
        let sections = w.sections();
        let manifest = String::from_utf8(sections["manifest"].clone()).unwrap();
        let mut list: Value = serde_json::from_str(&manifest).unwrap();
        list["files"][0][0] = json!(path);
        sections.insert("manifest".into(), list.to_string().into_bytes());
        w.publish().unwrap();
        let to = top.path().join("out");
        let r = restore(&file, &to);
        assert_eq!(r.code, Some(3), "{path:?}: {}{}", r.out, r.err);
        assert!(r.err.contains("is not written"), "{}", r.err);
        assert_eq!(names(top.path()), ["d"], "{path:?}");
    }
}

/// An original whose bytes are not those the index says ends the
/// command, and leaves no part of the files.
#[test]
fn bytes_that_were_changed_leave_no_part() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a text that is whole").unwrap();
    std::fs::write(dir.join("b.txt"), b"some words to be changed").unwrap();
    index(&dir, &["-m", "fake:8"]);
    let file = dir.join(".aildb");
    let mut bytes = std::fs::read(&file).unwrap();
    let what = b"some words to be changed";
    for at in 0..bytes.len() - what.len() {
        if bytes[at..].starts_with(what) {
            bytes[at] = b'S';
        }
    }
    std::fs::write(&file, bytes).unwrap();
    let r = restore(&file, &top.path().join("out"));
    assert_eq!(r.code, Some(3), "{}", r.err);
    assert_eq!(names(top.path()), ["d"]);
}

/// The line that says what was written may not be: the files are there,
/// and the error says so.
#[cfg(target_os = "linux")]
#[test]
fn an_output_that_is_full_says_that_the_files_are_there() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a text").unwrap();
    index(&dir, &["-m", "fake:8"]);
    let to = top.path().join("out");
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let r = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"))
        .arg("restore")
        .args([&dir, Path::new("-o"), &to])
        .stdout(full)
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(4));
    let said = String::from_utf8(r.stderr).unwrap();
    assert!(said.contains("every file is in"), "{said}");
    assert_eq!(names(&to), ["a.txt"]);
}

/// Files that the user may not read once they are made, for the mask of
/// their modes, are not said to be others, and none is left.
#[cfg(unix)]
#[test]
fn files_that_cannot_be_read_again_are_not_left() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a text").unwrap();
    std::fs::write(dir.join("b.txt"), b"another text").unwrap();
    index(&dir, &["-m", "fake:8"]);
    let to = top.path().join("out");
    std::fs::create_dir(&to).unwrap();
    let r = std::process::Command::new("sh")
        .args([
            "-c",
            "umask 0400 && exec \"$1\" restore \"$2\" -o \"$3\"",
            "sh",
        ])
        .arg(env!("CARGO_BIN_EXE_aildb"))
        .args([&dir, &to])
        .output()
        .unwrap();
    let said = String::from_utf8(r.stderr).unwrap();
    // a user whom no mode stops, as in a container, has both files
    if r.status.success() {
        assert_eq!(names(&to), ["a.txt", "b.txt"]);
        return;
    }
    assert_eq!(r.status.code(), Some(4));
    assert!(said.contains("cannot read"), "{said}");
    assert!(names(&to).is_empty(), "{said}");
}
