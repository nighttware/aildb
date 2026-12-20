//! A directory of a text, a PDF file, a workbook, a document of Word
//! and two pictures, from its files to a result and back to a file:
//! indexed by the command, searched in words by the command and by
//! the MCP server, which say the same path and place of each, kept
//! after a file changed and one went away, compacted, and each file
//! written again from the index when the directory is gone. The
//! engine is the one of the tests, so the file is compiled with the
//! feature `fake-embedder`; it runs on every system the tests run on.
#![cfg(feature = "fake-embedder")]

mod common;

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{Ran, aildb_env, docx_file, docx_h, docx_p, docx_table, pdf_file, xlsx_file};
use serde_json::{Value as Json, json};

fn put(dir: &Path, path: &str, bytes: &[u8]) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

/// `aildb ARGS`, where git finds no work tree above `top`.
fn aildb(top: &Path, args: &[&OsStr]) -> Ran {
    aildb_env(args, &[("GIT_CEILING_DIRECTORIES", top.to_str().unwrap())])
}

fn line(r: &Ran) -> Json {
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    serde_json::from_str(&r.out).unwrap()
}

/// The first result of the tool `search` of `aildb mcp -d DIR` for
/// each of these queries, and its text: a session that is given all
/// its lines and ends when its input does.
fn asked(top: &Path, dir: &Path, queries: &[&str]) -> Vec<(Json, String)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args(["mcp", "--stale", "-d"])
        .arg(dir)
        // what the machine of the test names is not the test's
        .env_remove("AILDB_DEVICE")
        .env("GIT_CEILING_DIRECTORIES", top)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    let mut lines = vec![json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}})];
    for (i, q) in queries.iter().enumerate() {
        lines.push(
            json!({"jsonrpc": "2.0", "id": i + 1, "method": "tools/call",
            "params": {"name": "search", "arguments": {"query": q, "limit": 1}}}),
        );
    }
    for l in lines {
        writeln!(to, "{l}").unwrap();
    }
    drop(to);
    let done = child.wait_with_output().unwrap();
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&done.stderr), "");
    let answers: Vec<Json> = String::from_utf8(done.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(answers.len(), queries.len() + 1);
    answers[1..]
        .iter()
        .map(|a| {
            let r = &a["result"];
            assert_eq!(r["isError"], false, "{a}");
            (
                r["structuredContent"]["results"][0].clone(),
                r["content"][0]["text"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn from_the_files_of_six_formats_to_a_result_and_back_to_a_file() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let text = b"The warehouse of Porto\n\nopens at seven in the morning\n".to_vec();
    let pdf = pdf_file(&[&["contents"], &["pump valve pressure gauge"]]);
    let book = xlsx_file(&[
        ("Cover", &[(1, 0, "Stock"), (2, 0, "Year")]),
        (
            "Prices",
            &[
                (1, 0, "Fruit"),
                (1, 1, "Price"),
                (2, 0, "Apple"),
                (2, 1, "1.5"),
                (3, 0, "Banana"),
                (3, 1, "0.25"),
            ],
        ),
    ]);
    let body = [
        docx_p("An opening line."),
        docx_h("The tools"),
        docx_p("Each tool hangs on the wall:"),
        docx_table(&[&["Tool", "Use"], &["Hammer", "Drives a nail"]]),
    ]
    .concat();
    let document = docx_file(&body);
    let mut png = common::png_head(640, 480);
    png.extend_from_slice(b" sunset beach waves ");
    let mut jpeg = common::jpeg_begun(800, 600, 0xC0, 8);
    jpeg.extend_from_slice(b" mountain snow summit ");
    let files: [(&str, &[u8]); 6] = [
        ("notes/warehouse.txt", &text),
        ("manuals/pump.pdf", &pdf),
        ("books/prices.xlsx", &book),
        ("letters/tools.docx", &document),
        ("photos/sunset.png", &png),
        ("photos/peak.jpg", &jpeg),
    ];
    for (path, bytes) in files {
        put(&dir, path, bytes);
    }
    let projector = top.path().join("projector.gguf");
    std::fs::write(&projector, b"GGUF").unwrap();

    let made = line(&aildb(
        top.path(),
        &[
            "index".as_ref(),
            dir.as_os_str(),
            "-m".as_ref(),
            "fake:512".as_ref(),
            "--projector".as_ref(),
            projector.as_os_str(),
        ],
    ));
    assert_eq!((&made["files"], &made["originals"]), (&6.into(), &6.into()));
    assert_eq!(made["images_skipped"], 0);
    assert_eq!(made["skipped"], json!([]));
    assert_eq!(made["partial"], json!([]));
    let index = dir.join(".aildb");
    let checked = line(&aildb(top.path(), &["check".as_ref(), index.as_os_str()]));
    assert_eq!(checked["records"], made["records"]);
    assert_eq!(checked["attachments"], 6);

    // each query in the words of one file, and the source of the
    // record that has them: the path is written with `/` on every
    // system
    let wanted = [
        (
            "opens at seven in the morning",
            json!({"path": "notes/warehouse.txt", "format": "text", "lines": [1, 3]}),
        ),
        (
            "pump valve pressure gauge",
            json!({"path": "manuals/pump.pdf", "format": "pdf", "page": 2}),
        ),
        (
            "Banana 0.25",
            json!({"path": "books/prices.xlsx", "format": "xlsx", "sheet": "Prices",
                   "cells": "A1:B3", "rows": [1, 3]}),
        ),
        (
            "each tool hangs on the wall",
            json!({"path": "letters/tools.docx", "format": "docx", "blocks": [2, 3],
                   "heading": "The tools"}),
        ),
        (
            "hammer drives a nail",
            json!({"path": "letters/tools.docx", "format": "docx", "blocks": [4, 4],
                   "heading": "The tools", "table": {"number": 1, "rows": [1, 2]}}),
        ),
        (
            "sunset beach waves",
            json!({"path": "photos/sunset.png", "format": "png", "width": 640, "height": 480}),
        ),
        (
            "mountain snow summit",
            json!({"path": "photos/peak.jpg", "format": "jpeg", "width": 800, "height": 600}),
        ),
    ];
    let queries: Vec<&str> = wanted.iter().map(|(q, _)| *q).collect();
    let served = asked(top.path(), &dir, &queries);
    for ((words, source), (result, said)) in wanted.iter().zip(&served) {
        assert_eq!(&result["source"], source, "{words}: {said}");
        let found = line(&aildb(
            top.path(),
            &[
                "search".as_ref(),
                dir.as_os_str(),
                "--text".as_ref(),
                words.as_ref(),
                "--stale".as_ref(),
                "-k".as_ref(),
                "1".as_ref(),
            ],
        ));
        assert_eq!(&found["source"], source, "{words}");
        assert_eq!(found["name"], result["name"], "{words}");
        assert_eq!(found["score"], result["score"], "{words}");
        // what the server says in words names the file
        assert!(
            said.contains(source["path"].as_str().unwrap()),
            "{words}: {said}"
        );
    }

    // a file that changed and one that went away: the others keep
    // their records and their bytes, and nothing of them is embedded
    let book = xlsx_file(&[("Prices", &[(1, 0, "Fruit"), (2, 0, "Cherry")])]);
    put(&dir, "books/prices.xlsx", &book);
    std::fs::remove_file(dir.join("photos/peak.jpg")).unwrap();
    let again = line(&aildb(top.path(), &["index".as_ref(), dir.as_os_str()]));
    assert_eq!(
        (&again["changed"], &again["removed"], &again["unchanged"]),
        (&1.into(), &1.into(), &4.into())
    );
    assert_eq!(
        (&again["embedded"], &again["originals"]),
        (&1.into(), &5.into())
    );
    let served = asked(top.path(), &dir, &["Cherry", "mountain snow summit"]);
    assert_eq!(
        served[0].0["source"],
        json!({"path": "books/prices.xlsx", "format": "xlsx", "sheet": "Prices",
               "cells": "A1:A2", "rows": [1, 2]})
    );
    assert_ne!(served[1].0["source"]["path"], "photos/peak.jpg");

    // the index compacted, moved, and its directory gone: a search by
    // a vector still says the sources, and each file is written again
    // with its bytes
    let compacted = aildb(top.path(), &["compact".as_ref(), index.as_os_str()]);
    assert_eq!(compacted.code, Some(0), "{}", compacted.err);
    let moved = top.path().join("moved.aildb");
    std::fs::rename(&index, &moved).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let checked = line(&aildb(top.path(), &["check".as_ref(), moved.as_os_str()]));
    assert_eq!(
        (&checked["attachments"], &checked["detached"]),
        (&5.into(), &0.into())
    );
    let vector = format!("1{}", ",0".repeat(511));
    let found = aildb(
        top.path(),
        &[
            "search".as_ref(),
            moved.as_os_str(),
            "-x".as_ref(),
            vector.as_ref(),
            "-k".as_ref(),
            "100".as_ref(),
        ],
    );
    assert_eq!(found.code, Some(0), "{}", found.err);
    let mut paths: Vec<String> = found
        .out
        .lines()
        .map(|l| serde_json::from_str::<Json>(l).unwrap())
        .map(|l| l["source"]["path"].as_str().unwrap().to_string())
        .collect();
    paths.sort();
    paths.dedup();
    let kept: [(&str, &[u8]); 5] = [
        ("books/prices.xlsx", &book),
        ("letters/tools.docx", &document),
        ("manuals/pump.pdf", &pdf),
        ("notes/warehouse.txt", &text),
        ("photos/sunset.png", &png),
    ];
    assert_eq!(paths, kept.map(|(path, _)| path.to_string()));
    for (path, bytes) in kept {
        let to = top.path().join("out.bin");
        let got = line(&aildb(
            top.path(),
            &[
                "original".as_ref(),
                moved.as_os_str(),
                path.as_ref(),
                "-o".as_ref(),
                to.as_os_str(),
            ],
        ));
        assert_eq!(got["bytes"], bytes.len(), "{path}");
        assert_eq!(std::fs::read(&to).unwrap(), bytes, "{path}");
    }
    let gone = aildb(
        top.path(),
        &[
            "original".as_ref(),
            moved.as_os_str(),
            "photos/peak.jpg".as_ref(),
            "-o".as_ref(),
            top.path().join("none.bin").as_os_str(),
        ],
    );
    assert_eq!(gone.code, Some(3), "{}", gone.err);
}
