//! `aildb original`: the bytes that the index of a directory keeps
//! of a file, written to a file, also when the index was moved and
//! the directory is gone, and what is said of a file it keeps no
//! bytes of. The engine is the one of the tests, so the file is
//! compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::ffi::OsStr;
use std::path::Path;

use aildb::index::{NotKept, Options, Original, original, run};
use aildb::store::{Index, Writer};
use common::{Ran, aildb, aildb_env, docx_file, docx_p, png_head, xlsx_file};
use sha2::{Digest, Sha256};

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn index(dir: &Path, args: &[&str]) -> Ran {
    let mut all: Vec<&OsStr> = vec!["index".as_ref(), dir.as_os_str()];
    all.extend(args.iter().map(OsStr::new));
    aildb_env(
        &all,
        &[(
            "GIT_CEILING_DIRECTORIES",
            dir.parent().unwrap().to_str().unwrap(),
        )],
    )
}

fn get(file: &Path, path: &str, to: &Path) -> Ran {
    aildb(&[
        "original".as_ref(),
        file.as_os_str(),
        path.as_ref(),
        "-o".as_ref(),
        to.as_os_str(),
    ])
}

#[test]
fn the_bytes_of_a_file_after_the_index_moved_and_the_directory_went() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("books")).unwrap();
    let workbook = xlsx_file(&[("S", &[(1, 0, "name"), (2, 0, "zebra")])]);
    let document = docx_file(&docx_p("a paragraph of the document"));
    let text: String = (0..500).map(|i| format!("line {i} of a text\n")).collect();
    let files: [(&str, &[u8]); 3] = [
        ("books/2026 é.xlsx", &workbook),
        ("report.docx", &document),
        ("notes.txt", text.as_bytes()),
    ];
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    assert_eq!(index(&dir, &["-m", "fake:8"]).code, Some(0));
    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();

    // by the directory, with its files there
    let before: Vec<String> = files
        .iter()
        .map(|(name, bytes)| {
            let to = out.join("before");
            let r = get(&dir, name, &to);
            assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{name}");
            let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
            assert_eq!(line["path"], *name);
            assert_eq!(line["bytes"], bytes.len());
            assert_eq!(std::fs::read(&to).unwrap(), *bytes, "{name}");
            let sum = sha256(&std::fs::read(&to).unwrap());
            assert_eq!(line["sha256"], sum.as_str());
            // the sum of the file as the directory has it
            assert_eq!(sum, sha256(&std::fs::read(dir.join(name)).unwrap()));
            sum
        })
        .collect();

    // the index moved, alone, and the directory removed
    let moved = top.path().join("elsewhere").join("kept.aildb");
    std::fs::create_dir(moved.parent().unwrap()).unwrap();
    std::fs::rename(dir.join(".aildb"), &moved).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    for ((name, bytes), sum) in files.iter().zip(&before) {
        let to = out.join("after");
        let r = get(&moved, name, &to);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{name}");
        let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
        assert_eq!(line["sha256"], sum.as_str());
        assert_eq!(sha256(&std::fs::read(&to).unwrap()), *sum, "{name}");
        assert_eq!(std::fs::read(&to).unwrap(), *bytes);
    }
    // a file that was there is written over, whole
    let to = out.join("over");
    std::fs::write(&to, vec![b'x'; 100_000]).unwrap();
    assert_eq!(get(&moved, "report.docx", &to).code, Some(0));
    assert_eq!(std::fs::read(&to).unwrap(), document);

    // what is not written: over the index, and where no file can be
    let r = get(&moved, "report.docx", &moved);
    assert_eq!(r.code, Some(2), "{}", r.err);
    assert!(r.err.contains("is the index"), "{}", r.err);
    Index::open(&moved).unwrap().verify().unwrap();
    let r = get(&moved, "report.docx", &out.join("none").join("x"));
    assert_eq!(r.code, Some(4), "{}", r.err);
    // the command needs the file to write
    let r = aildb(&[
        "original".as_ref(),
        moved.as_os_str(),
        "report.docx".as_ref(),
    ]);
    assert_eq!(r.code, Some(2));
}

#[test]
fn what_is_said_of_a_file_the_index_keeps_no_bytes_of() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.txt"), b"a hammer drives a nail\n").unwrap();
    std::fs::write(dir.join("picture.png"), png_head(640, 480)).unwrap();
    assert_eq!(index(&dir, &["-m", "fake:8"]).code, Some(0));
    let to = top.path().join("out");
    let file = dir.join(".aildb");
    let says = |path: &str, why: &str| {
        let r = get(&dir, path, &to);
        assert_eq!(r.code, Some(3), "{path}: {}", r.err);
        assert_eq!(r.out, "");
        assert_eq!(
            r.err,
            format!(
                "aildb: {} keeps no original of {path}: {why}\n",
                file.display()
            )
        );
        // nothing was written
        assert!(!to.exists(), "{path}");
    };
    says("c.txt", "the index has no file of that path");
    says("./a.txt", "the index has no file of that path");
    says(
        "picture.png",
        "the file gave no record, and the bytes of such a file are not kept",
    );
    let index_of = || Index::open(&file).unwrap();
    assert_eq!(
        original(&index_of(), "a.txt").unwrap(),
        Original::Kept(b"a zebra has stripes\n")
    );
    assert_eq!(
        original(&index_of(), "c.txt").unwrap(),
        Original::NotKept(NotKept::NoFile)
    );

    // an index that has the records of a file and not its bytes, as
    // one that an aildb before 0.4.0 made
    let mut w = Writer::append(&file).unwrap();
    assert!(w.detach("a.txt"));
    // and one that has bytes the file had before, as a run of such
    // an aildb leaves it
    let old = b"a hammer drove a nail\n";
    w.attach("b.txt", old.len() as u64, &mut &old[..]).unwrap();
    w.publish().unwrap();
    drop(w);
    let not_yet =
        "the index has its records and not its bytes, which the next run of aildb index keeps";
    says("a.txt", not_yet);
    says("b.txt", not_yet);
    assert_eq!(
        original(&index_of(), "b.txt").unwrap(),
        Original::NotKept(NotKept::NotYet)
    );
    // the next run keeps them
    let r = index(&dir, &[]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    for (path, bytes) in [
        ("a.txt", &b"a zebra has stripes\n"[..]),
        ("b.txt", b"a hammer drives a nail\n"),
    ] {
        let r = get(&dir, path, &to);
        assert_eq!(r.code, Some(0), "{}", r.err);
        assert_eq!(std::fs::read(&to).unwrap(), bytes);
        std::fs::remove_file(&to).unwrap();
    }

    // bytes that are not those the root has the sum of are an error
    let at = index_of().attachments()["a.txt"].offset as usize + 32;
    let mut bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[at..at + 7], b"a zebra");
    bytes[at + 2] = b'Z';
    let spoiled = top.path().join("spoiled");
    std::fs::write(&spoiled, bytes).unwrap();
    let r = get(&spoiled, "a.txt", &to);
    assert_eq!(r.code, Some(3));
    assert!(r.err.contains("another CRC-32"), "{}", r.err);
    assert!(!to.exists());

    // an index made to keep nothing
    assert_eq!(index(&dir, &["--store", "off"]).code, Some(0));
    says("a.txt", "the index was made with --store off");
    assert_eq!(
        original(&index_of(), "picture.png").unwrap(),
        Original::NotKept(NotKept::StoreOff)
    );

    // a file that is no index of a directory, and one that is none
    let mut made = common::Maker::new();
    made.segment("a", 2, false).root();
    let plain = made.write(top.path(), "plain");
    let r = get(&plain, "a.txt", &to);
    assert_eq!(r.code, Some(3));
    assert!(r.err.contains("is no index of a directory"), "{}", r.err);
    assert_eq!(get(&top.path().join("none"), "a.txt", &to).code, Some(4));
    assert!(!to.exists());
    // the library, for a directory that was never run
    let options = Options::default();
    let empty = top.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert!(run(&empty, &options, &mut |_| {}).is_err());
}
