//! The index of a directory whose originals are compressed: each has
//! its bytes, from the library and the commands, a run keeps the
//! version, and a search finds what it found and decodes none. It
//! counts what the process decodes, and so its one test is alone.
#![cfg(all(feature = "fake-embedder", feature = "failpoints"))]

mod common;

use std::path::{Path, PathBuf};

use aildb::hook::counted;
use aildb::index::{Options, original, restore::restore, run};
use aildb::store::{Index, compress};
use common::{aildb, docx_file, docx_p, on};

fn found(place: &Path) -> String {
    let args = ["zebra", "giraffe", "elephant"].map(|q| {
        let r = aildb(&[
            "search".as_ref(),
            place.as_os_str(),
            "--text".as_ref(),
            q.as_ref(),
            "--stale".as_ref(),
            "--data".as_ref(),
            "-k".as_ref(),
            "20".as_ref(),
        ]);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
        r.out
    });
    args.concat()
}

fn decoded() -> u64 {
    counted("frame-decoded")
}

#[test]
fn a_directory_whose_originals_are_compressed() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    let long: String = (0..120_000)
        .map(|i| format!("line {i} of a zebra\n"))
        .collect();
    assert!(long.len() > 2 << 20);
    let document = docx_file(&docx_p("a giraffe of the document"));
    let files: [(&str, &[u8]); 5] = [
        ("docs/a.docx", &document),
        ("docs/same.docx", &document),
        ("long.txt", long.as_bytes()),
        ("short.txt", b"an elephant\n"),
        ("tail.txt", &long.as_bytes()[..30_000]),
    ];
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    // an index that was begun without originals is of version 1, and
    // has them as they are once it is told to keep them
    let none = Options {
        store: Some(false),
        ..options.clone()
    };
    run(&dir, &none, &mut |_| {}).unwrap();
    let kept = Options {
        store: Some(true),
        ..options
    };
    run(&dir, &kept, &mut |_| {}).unwrap();
    let file: PathBuf = dir.join(".aildb");
    let plain = top.path().join("plain.aildb");
    std::fs::copy(&file, &plain).unwrap();
    compress(&file).unwrap();
    // the other is compacted too, so that the two have one segment
    assert_eq!(on("compact", &plain).code, Some(0));
    assert!(std::fs::metadata(&file).unwrap().len() < std::fs::metadata(&plain).unwrap().len());

    // a search of the one is that of the other
    assert_eq!(found(&file), found(&plain));
    let before = decoded();
    {
        let index = Index::open(&file).unwrap();
        let query = vec![0.5f32; 8];
        let hits = aildb::search::search(
            &index,
            &aildb::search::Query {
                vector: &query,
                limit: 10,
                filters: &[],
                integers: true,
                probes: None,
                recall: None,
                threads: 0,
            },
        )
        .unwrap();
        assert_eq!(hits.len(), 10);
        assert_eq!(decoded(), before, "a search decoded an original");

        // nor does the server, whose refresh finds the directory as
        // the index has it
        for stale in [false, true] {
            let target = aildb::mcp::Target::Directory {
                dir: dir.clone(),
                stale,
            };
            let mut server = aildb::mcp::Server::new(target, Default::default()).unwrap();
            let said = server
                .answer(&serde_json::json!({
                    "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": "search", "arguments": {"query": "zebra"}}
                }))
                .unwrap()
                .to_string();
            assert!(said.contains("long.txt"), "{said}");
            assert_eq!(decoded(), before, "the server decoded an original");
        }

        // an original that is opened is decoded, to be summed and to
        // be given, and no other
        let bytes = original(&index, "tail.txt").unwrap().bytes().unwrap();
        assert!(bytes.unwrap() == files[4].1);
        assert_eq!(decoded(), before + 2);
    }

    // every file again, from the index alone
    let moved = top.path().join("moved.aildb");
    std::fs::copy(&file, &moved).unwrap();
    let to = top.path().join("restored");
    let done = restore(&Index::open(&moved).unwrap(), &to).unwrap();
    assert_eq!((done.files, done.missing.len()), (5, 0));
    for (name, bytes) in files {
        assert!(std::fs::read(to.join(name)).unwrap() == bytes, "{name}");
        let one = top.path().join("one");
        let r = aildb(&[
            "original".as_ref(),
            moved.as_os_str(),
            name.as_ref(),
            "-o".as_ref(),
            one.as_os_str(),
        ]);
        assert_eq!(r.code, Some(0), "{}", r.err);
        assert!(std::fs::read(&one).unwrap() == bytes, "{name}");
    }

    // a run that finds nothing to do leaves the file, and one that
    // does keeps the version and the bytes
    let bytes = std::fs::read(&file).unwrap();
    let same = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((same.unchanged, same.originals), (5, 5));
    assert!(std::fs::read(&file).unwrap() == bytes);
    let other: String = long.replace("zebra", "okapi");
    std::fs::write(dir.join("long.txt"), &other).unwrap();
    std::fs::remove_file(dir.join("docs/a.docx")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.removed, done.originals), (1, 1, 4));
    let index = Index::open(&file).unwrap();
    assert_eq!(index.verify().unwrap().version, 2);
    for (name, bytes) in [
        ("long.txt", other.as_bytes()),
        ("docs/same.docx", &document),
    ] {
        let kept = original(&index, name).unwrap().bytes().unwrap();
        assert!(kept.unwrap() == bytes, "{name}");
    }
    drop(index);

    // a byte of the last frame is another: the original is refused,
    // and a file that was there stays
    let a = Index::open(&file).unwrap().attachments()["long.txt"];
    let mut bytes = std::fs::read(&file).unwrap();
    bytes[(a.offset + 32 + a.stored) as usize - 20] ^= 1;
    std::fs::write(&moved, bytes).unwrap();
    let one = top.path().join("one");
    std::fs::write(&one, b"mine").unwrap();
    let r = aildb(&[
        "original".as_ref(),
        moved.as_os_str(),
        "long.txt".as_ref(),
        "-o".as_ref(),
        one.as_os_str(),
    ]);
    assert_eq!((r.code, r.out.as_str()), (Some(3), ""), "{}", r.err);
    assert!(r.err.contains("keeps of long.txt"), "{}", r.err);
    assert_eq!(std::fs::read(&one).unwrap(), b"mine");
    assert_eq!(on("check", &moved).code, Some(3));
}
