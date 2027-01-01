//! A run of `aildb index` that is ended while it appends: the index is
//! the one that was published last, whole, and the next run does what
//! was left. With the stop points and the engine of the tests.
#![cfg(all(feature = "failpoints", feature = "fake-embedder"))]

mod common;

use std::path::Path;

use aildb::store::Index;
use common::{Ran, aildb_env};

fn put(dir: &Path, path: &str, bytes: &[u8]) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

fn index(dir: &Path, args: &[&str], stop: &str) -> Ran {
    let mut all: Vec<&std::ffi::OsStr> = vec!["index".as_ref(), dir.as_os_str()];
    all.extend(args.iter().map(std::ffi::OsStr::new));
    aildb_env(
        &all,
        &[
            (
                "GIT_CEILING_DIRECTORIES",
                dir.parent().unwrap().to_str().unwrap(),
            ),
            ("AILDB_STOP", stop),
        ],
    )
}

fn live(dir: &Path) -> u64 {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    index.root().live()
}

#[test]
fn killed_while_it_appends() {
    // a root that is written whole is the root in use, synced or not:
    // a process that ends takes nothing back from the file
    // an original that is written whole is of no index until a root
    // names it
    for (point, published) in [
        ("attachment-written", false),
        ("segments-synced", false),
        ("root-written", true),
    ] {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("d");
        put(&dir, "a.txt", b"alpha\n");
        put(&dir, "b.txt", b"beta\n");
        assert_eq!(index(&dir, &["-m", "fake:8"], "").code, Some(0));
        let before = std::fs::read(dir.join(".aildb")).unwrap();
        put(&dir, "a.txt", b"alpha changed\n");
        put(&dir, "c.txt", b"gamma\n");
        let r = index(&dir, &[], point);
        assert_ne!(r.code, Some(0), "{point}: the command was not ended");
        assert_eq!(r.out, "", "{point}");
        // the bytes that were the index are as they were
        let after = std::fs::read(dir.join(".aildb")).unwrap();
        assert!(after.len() > before.len(), "{point}");
        assert_eq!(&after[..before.len()], &before[..], "{point}");
        let check = common::on("check", &dir.join(".aildb"));
        assert_eq!(check.code, Some(0), "{point}: {}", check.err);
        // the original of the file that changed is the one of the
        // index in use
        let kept = Index::open(&dir.join(".aildb")).unwrap();
        let a: &[u8] = if published {
            b"alpha changed\n"
        } else {
            b"alpha\n"
        };
        assert_eq!(
            kept.attachment("a.txt").unwrap().unwrap().bytes().unwrap(),
            a,
            "{point}"
        );
        assert_eq!(kept.attachments().len(), if published { 3 } else { 2 });
        drop(kept);
        assert_eq!(live(&dir), if published { 3 } else { 2 }, "{point}");
        // a search of it as it is finds the record of the index in use
        let found = aildb_env(
            &[
                "search".as_ref(),
                dir.as_os_str(),
                "--text".as_ref(),
                "alpha".as_ref(),
                "--stale".as_ref(),
                "-k".as_ref(),
                "1".as_ref(),
                "--data".as_ref(),
            ],
            &[],
        );
        let data = if published {
            "alpha changed\\n"
        } else {
            "alpha\\n"
        };
        assert!(
            found.out.contains(&format!("\"data\":\"{data}\"")),
            "{point}: {}",
            found.out
        );
        // the next run does what was left, all of it or nothing
        let r = index(&dir, &[], "");
        assert_eq!(r.code, Some(0), "{point}: {}", r.err);
        let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
        let did = if published { 0 } else { 1 };
        assert_eq!(line["changed"], did, "{point}");
        assert_eq!(line["added"], did, "{point}");
        assert_eq!(line["embedded"], did * 2, "{point}");
        assert_eq!(live(&dir), 3, "{point}");
        // and the index keeps the bytes of each file as it is now
        assert_eq!(line["originals"], 3, "{point}");
        let index = Index::open(&dir.join(".aildb")).unwrap();
        index.verify().unwrap();
        for (name, bytes) in [
            ("a.txt", &b"alpha changed\n"[..]),
            ("b.txt", b"beta\n"),
            ("c.txt", b"gamma\n"),
        ] {
            assert_eq!(
                index.attachment(name).unwrap().unwrap().bytes().unwrap(),
                bytes,
                "{point}"
            );
        }
    }
}

#[test]
fn killed_after_a_part_was_published() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    // three files of 600 chunks each: a batch is one file
    for name in ["a", "b", "c"] {
        let text: String = (0..600).map(|i| format!("{name}{i}\n")).collect();
        put(&dir, &format!("{name}.txt"), text.as_bytes());
    }
    // a new index: the first part gives the file its name
    let r = index(&dir, &["-m", "fake:8", "--lines", "1"], "batch-published");
    assert_ne!(r.code, Some(0));
    assert_eq!(live(&dir), 600);
    assert!(common::temporary(&dir).is_empty());
    // the next run embeds what is left and nothing again
    let r = index(&dir, &[], "batch-published");
    assert_ne!(r.code, Some(0));
    assert_eq!(live(&dir), 1200);
    let r = index(&dir, &[], "");
    assert_eq!(r.code, Some(0), "{}", r.err);
    let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(line["embedded"], 600);
    assert_eq!(line["unchanged"], 2);
    assert_eq!(line["added"], 1);
    assert_eq!(line["records"], 1800);
    assert_eq!(live(&dir), 1800);
}

#[test]
fn killed_before_a_new_index_has_its_name() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "a.txt", b"alpha\n");
    for point in ["segments-synced", "root-written", "file-synced"] {
        let r = index(&dir, &["-m", "fake:8"], point);
        assert_ne!(r.code, Some(0), "{point}");
        assert!(!dir.join(".aildb").exists(), "{point}");
    }
    // what a killed run left is no file of the directory to index
    let r = index(&dir, &["-m", "fake:8"], "");
    assert_eq!(r.code, Some(0), "{}", r.err);
    let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(line["files"], 1);
    assert_eq!(live(&dir), 1);
    assert!(common::temporary(&dir).is_empty());
}
