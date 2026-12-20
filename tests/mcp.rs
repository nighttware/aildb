//! `aildb mcp`: a session of the protocol on the standard input and
//! output of the command. The model is the engine of the tests.
#![cfg(feature = "fake-embedder")]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value as Json, json};

fn put(dir: &Path, path: &str, bytes: &[u8]) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

fn aildb(top: &Path, args: &[&str]) -> common::Ran {
    let all: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
    common::aildb_env(&all, &[("GIT_CEILING_DIRECTORIES", top.to_str().unwrap())])
}

/// A server that was started, and its two pipes.
struct Session {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    next: u64,
}

impl Session {
    fn start(top: &Path, args: &[&str]) -> Session {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aildb"))
            .arg("mcp")
            .args(args)
            .env("GIT_CEILING_DIRECTORIES", top)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let to = child.stdin.take();
        let from = BufReader::new(child.stdout.take().unwrap());
        Session {
            child,
            to,
            from,
            next: 0,
        }
    }

    fn send(&mut self, line: &str) {
        let to = self.to.as_mut().unwrap();
        writeln!(to, "{line}").unwrap();
        to.flush().unwrap();
    }

    fn read(&mut self) -> Json {
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("no answer of JSON: {line:?}"))
    }

    /// A request sent and its result.
    fn ask(&mut self, method: &str, params: Json) -> Json {
        self.next += 1;
        let id = self.next;
        self.send(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string(),
        );
        let answer = self.read();
        assert_eq!(answer["jsonrpc"], "2.0");
        assert_eq!(answer["id"], id);
        answer
    }

    fn search(&mut self, arguments: Json) -> Json {
        self.ask(
            "tools/call",
            json!({"name": "search", "arguments": arguments}),
        )["result"]
            .clone()
    }

    /// The names of the records that a search found.
    fn names(&mut self, arguments: Json) -> Vec<String> {
        let r = self.search(arguments);
        assert_eq!(r["isError"], false, "{r}");
        r["structuredContent"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["name"].as_str().unwrap().to_string())
            .collect()
    }

    /// The input closed: the server ends with status 0.
    fn end(mut self) {
        self.to = None;
        assert_eq!(self.child.wait().unwrap().code(), Some(0));
    }
}

fn directory() -> (tempfile::TempDir, std::path::PathBuf) {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "animals.txt", b"zebra giraffe elephant\n");
    put(&dir, "src/tools.rs", b"hammer wrench pliers\n");
    put(&dir, "fruit.md", b"apple banana cherry\n");
    let r = aildb(
        top.path(),
        &["index", dir.to_str().unwrap(), "-m", "fake:64"],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    (top, dir)
}

#[test]
fn a_session_of_a_directory() {
    let (top, dir) = directory();
    let mut s = Session::start(top.path(), &["-d", dir.to_str().unwrap()]);
    let hello = s.ask(
        "initialize",
        json!({"protocolVersion": "2025-03-26", "capabilities": {},
               "clientInfo": {"name": "test", "version": "0"}}),
    );
    assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(hello["result"]["serverInfo"]["name"], "aildb");
    assert_eq!(hello["result"]["capabilities"], json!({"tools": {}}));
    // a notification has no answer: the next line is that of the ping
    s.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert_eq!(s.ask("ping", json!({}))["result"], json!({}));
    let tools = s.ask("tools/list", json!({}));
    let tool = &tools["result"]["tools"][0];
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(tool["name"], "search");
    assert_eq!(tool["inputSchema"]["required"], json!(["query"]));
    assert!(
        tool["description"]
            .as_str()
            .unwrap()
            .contains(dir.to_str().unwrap())
    );

    let r = s.search(json!({"query": "elephant giraffe zebra", "limit": 2}));
    assert_eq!(r["isError"], false);
    let results = r["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(
        results[0],
        json!({"rank": 1, "score": 1, "name": "animals.txt:1-1",
               "fields": {"end": 1, "language": "text", "path": "animals.txt", "start": 1},
               "text": "zebra giraffe elephant\n",
               "source": {"path": "animals.txt", "format": "text", "lines": [1, 1]}})
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("1. animals.txt:1-1 (score 1)\nzebra giraffe elephant\n\n2. "),
        "{text}"
    );
    assert_eq!(
        s.names(json!({"query": "zebra", "filters": ["language=rust"]})),
        ["src/tools.rs:1-1"]
    );
    assert_eq!(
        s.names(json!({"query": "zebra", "filters": ["path^=nowhere/"]}))
            .len(),
        0
    );
    assert_eq!(s.names(json!({"query": "zebra", "recall": 0.9})).len(), 3);
    // only the results of at least a score, which may be none
    assert!(
        tool["inputSchema"]["properties"]["min_score"]["description"]
            .as_str()
            .unwrap()
            .contains("not a probability")
    );
    let all = json!({"query": "elephant giraffe zebra"});
    assert_eq!(s.names(all).len(), 3);
    assert_eq!(
        s.names(json!({"query": "elephant giraffe zebra", "min_score": 0.99})),
        ["animals.txt:1-1"]
    );
    let none = s.search(json!({"query": "elephant giraffe zebra", "min_score": 1.5}));
    assert_eq!(none["isError"], false);
    assert_eq!(none["structuredContent"]["results"], json!([]));
    assert_eq!(none["content"][0]["text"], "No record was found.\n");
    s.end();
}

#[test]
fn a_result_of_a_pdf_file_of_which_pages_were_not_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "animals.txt", b"zebra giraffe elephant\n");
    let pages: &[&[&str]] = &[&["hammer wrench"], &["pliers"], &["saw drill"]];
    let holed = common::pdf_without_page(common::pdf_file(pages), 2);
    put(&dir, "tools.pdf", &holed);
    let r = aildb(
        top.path(),
        &["index", dir.to_str().unwrap(), "-m", "fake:64"],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    let mut s = Session::start(top.path(), &["-d", dir.to_str().unwrap()]);
    // a search that finds a record of the file says which pages the
    // index has not, beside the results and in the text
    let r = s.search(json!({"query": "hammer wrench", "limit": 1}));
    assert_eq!(r["isError"], false, "{r}");
    assert_eq!(
        r["structuredContent"]["results"][0]["name"],
        "tools.pdf:1-1"
    );
    assert_eq!(
        r["structuredContent"]["partial"],
        json!([{"path": "tools.pdf", "pages": [2]}])
    );
    let text = r["content"][0]["text"].as_str().unwrap();
    assert!(
        text.ends_with("Of tools.pdf the index has not the page 2, which could not be read.\n"),
        "{text}"
    );
    // one that finds none of it says nothing of the file
    let r = s.search(json!({"query": "zebra", "filters": ["language=text"]}));
    assert_eq!(
        r["structuredContent"]["results"][0]["name"],
        "animals.txt:1-1"
    );
    assert_eq!(r["structuredContent"]["partial"], Json::Null);
    assert!(
        !r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("tools.pdf")
    );
    s.end();
}

#[test]
fn the_index_read_again_after_an_append_and_a_compaction() {
    let (top, dir) = directory();
    let mut s = Session::start(top.path(), &["-d", dir.to_str().unwrap()]);
    let sea = json!({"query": "submarine periscope", "limit": 1});
    assert_ne!(s.names(sea.clone()), ["sea.txt:1-1"]);
    // a file written between two calls is found by the second: the
    // server refreshed the index with the model it has
    put(&dir, "sea.txt", b"submarine periscope\n");
    assert_eq!(s.names(sea.clone()), ["sea.txt:1-1"]);
    // another process appends, and then puts a new file in the place
    put(&dir, "sky.txt", b"comet nebula\n");
    let r = aildb(top.path(), &["index", dir.to_str().unwrap()]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert_eq!(
        s.names(json!({"query": "comet nebula", "limit": 1})),
        ["sky.txt:1-1"]
    );
    std::fs::remove_file(dir.join("sea.txt")).unwrap();
    assert_eq!(s.names(json!({"query": "zebra", "limit": 9})).len(), 4);
    let r = aildb(
        top.path(),
        &["compact", dir.join(".aildb").to_str().unwrap()],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert_eq!(s.names(sea.clone()).len(), 1);
    assert_eq!(
        s.names(json!({"query": "comet nebula", "limit": 1})),
        ["sky.txt:1-1"]
    );
    // the index made anew with another model: the server loads it
    let r = aildb(
        top.path(),
        &["index", dir.to_str().unwrap(), "-m", "fake:32"],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    // with a file that is new, which the refresh of the next call
    // embeds: by the model of the index, not by the one the server
    // had loaded
    put(&dir, "moon.txt", b"crater regolith\n");
    assert_eq!(
        s.names(json!({"query": "crater regolith", "limit": 1})),
        ["moon.txt:1-1"]
    );
    assert_eq!(
        s.names(json!({"query": "comet nebula", "limit": 1})),
        ["sky.txt:1-1"]
    );
    s.end();
}

#[test]
fn a_directory_as_it_is() {
    let (top, dir) = directory();
    let mut s = Session::start(top.path(), &["-d", dir.to_str().unwrap(), "--stale"]);
    put(&dir, "sea.txt", b"submarine periscope\n");
    let sea = json!({"query": "submarine periscope", "limit": 1});
    assert_ne!(s.names(sea.clone()), ["sea.txt:1-1"]);
    let r = aildb(top.path(), &["index", dir.to_str().unwrap()]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    assert_eq!(s.names(sea), ["sea.txt:1-1"]);
    s.end();
}

#[test]
fn what_a_client_gets_wrong() {
    let (top, dir) = directory();
    let mut s = Session::start(top.path(), &["-d", dir.to_str().unwrap()]);
    s.send("this is no json");
    let a = s.read();
    assert_eq!(a["error"]["code"], -32700);
    assert_eq!(a["id"], Json::Null);
    s.send("[1,2]");
    assert_eq!(s.read()["error"]["code"], -32600);
    assert_eq!(s.ask("resources/list", json!({}))["error"]["code"], -32601);
    let a = s.ask("tools/call", json!({"name": "delete", "arguments": {}}));
    assert_eq!(a["error"]["code"], -32602);
    // a search that cannot be made is a result that says why
    for (arguments, why) in [
        (json!({}), "query is a string with words in it"),
        (json!({"query": "  "}), "query is a string with words in it"),
        (
            json!({"query": "x", "limit": 0}),
            "limit is a whole number from 1 to 100",
        ),
        (
            json!({"query": "x", "limit": 101}),
            "limit is a whole number from 1 to 100",
        ),
        (
            json!({"query": "x", "filters": "a=b"}),
            "filters is an array of strings",
        ),
        (
            json!({"query": "x", "recall": 2}),
            "the share of the nearest records",
        ),
        (
            json!({"query": "x", "min_score": "high"}),
            "min_score is a number",
        ),
        (
            json!({"query": "fail-embedding"}),
            "the fake engine was asked to fail",
        ),
    ] {
        let r = s.search(arguments.clone());
        assert_eq!(r["isError"], true, "{arguments}");
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("The search failed: "), "{text}");
        assert!(text.contains(why), "{arguments}: {text}");
    }
    // and the server goes on
    assert_eq!(
        s.names(json!({"query": "zebra", "limit": 1})),
        ["animals.txt:1-1"]
    );
    // a version of the protocol it does not know is answered with its own
    let hello = s.ask("initialize", json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    s.end();
}

#[test]
fn the_file_of_an_index() {
    let top = tempfile::tempdir().unwrap();
    let records = common::write(
        top.path(),
        "r.jsonl",
        b"{\"name\":\"east\",\"vector\":[1,0],\"fields\":{\"n\":1},\"data\":\"the east\"}\n{\"name\":\"north\",\"vector\":[0,1],\"fields\":{\"n\":2}}\n",
    );
    let file = top.path().join("i.aildb");
    let r = aildb(
        top.path(),
        &[
            "build",
            file.to_str().unwrap(),
            "-r",
            records.to_str().unwrap(),
        ],
    );
    assert_eq!(r.code, Some(0), "{}", r.err);
    // without a model a query is a vector
    let mut s = Session::start(top.path(), &["-s", file.to_str().unwrap()]);
    let tools = s.ask("tools/list", json!({}));
    assert_eq!(
        tools["result"]["tools"][0]["inputSchema"]["required"],
        json!(["vector"])
    );
    let r = s.search(json!({"vector": [0.1, 0.9]}));
    let results = r["structuredContent"]["results"].as_array().unwrap();
    assert_eq!(results[0]["name"], "north");
    // an index that keeps data has them for every record
    assert_eq!(results[0]["text"], "");
    assert_eq!(results[1]["text"], "the east");
    assert_eq!(
        s.names(json!({"vector": [0, 1], "filters": ["n<2"]})),
        ["east"]
    );
    let r = s.search(json!({"vector": [1, 2, 3]}));
    assert_eq!(r["isError"], true);
    let r = s.search(json!({"query": "east"}));
    assert_eq!(r["isError"], true);
    s.end();
    // with one it is words
    let mut s = Session::start(top.path(), &["-s", file.to_str().unwrap(), "-m", "fake:2"]);
    let tools = s.ask("tools/list", json!({}));
    assert_eq!(
        tools["result"]["tools"][0]["inputSchema"]["required"],
        json!(["query"])
    );
    assert_eq!(s.names(json!({"query": "anything"})).len(), 2);
    s.end();
}

#[test]
fn a_server_that_does_not_start() {
    let (top, dir) = directory();
    let run = |args: &[&str]| {
        let mut all = vec!["mcp"];
        all.extend_from_slice(args);
        aildb(top.path(), &all)
    };
    let d = dir.to_str().unwrap();
    let file = dir.join(".aildb");
    let f = file.to_str().unwrap();
    assert_eq!(run(&[]).code, Some(2));
    assert_eq!(run(&["-d", d, "-s", f]).code, Some(2));
    assert_eq!(run(&["-d", d, "-m", "fake:64"]).code, Some(2));
    assert_eq!(run(&["-s", f, "--stale"]).code, Some(2));
    assert_eq!(run(&["-s", f, "--query-prefix", "q: "]).code, Some(2));
    assert_eq!(run(&["-d", f]).code, Some(2));
    let bare = top.path().join("bare");
    std::fs::create_dir(&bare).unwrap();
    let r = run(&["-d", bare.to_str().unwrap()]);
    assert_eq!(r.code, Some(3));
    assert_eq!(r.out, "");
    assert_eq!(
        run(&["-s", top.path().join("none").to_str().unwrap()]).code,
        Some(4)
    );
    // a model of another dimension than the index
    let r = run(&["-s", f, "-m", "fake:8"]);
    assert_eq!(r.code, Some(3));
    assert!(
        r.err.contains("the index has the dimension 64"),
        "{}",
        r.err
    );
}

#[test]
fn the_source_of_a_result_is_what_the_command_says() {
    use common::{docx_h, docx_p, docx_table};
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(
        &dir,
        "notes/animals.txt",
        b"first\n\nzebra giraffe elephant\n",
    );
    put(
        &dir,
        "manual.pdf",
        &common::pdf_file(&[&["cover sheet title"], &["pump valve pressure"]]),
    );
    let book = common::xlsx_file(&[(
        "Prices",
        &[
            (1, 0, "Fruit"),
            (1, 1, "Price"),
            (2, 0, "Apple"),
            (2, 1, "1.5"),
        ],
    )]);
    put(&dir, "prices.xlsx", &book);
    let body = [
        docx_h("The tools"),
        docx_p("A list of them:"),
        docx_table(&[&["Tool", "Use"], &["Hammer", "Drives a nail"]]),
    ]
    .concat();
    put(&dir, "tools.docx", &common::docx_file(&body));
    let mut picture = common::png_head(640, 480);
    picture.extend_from_slice(b" sunset beach ");
    put(&dir, "photos/sunset.png", &picture);
    let mut other = common::jpeg_begun(800, 600, 0xC0, 8);
    other.extend_from_slice(b" mountain snow ");
    put(&dir, "photos/peak.jpg", &other);
    let given = dir.to_str().unwrap();
    let r = aildb(top.path(), &["index", given, "-m", "fake-images:512"]);
    assert_eq!(r.code, Some(0), "{}", r.err);

    let mut session = Session::start(top.path(), &["-d", given, "--stale"]);
    session.ask("initialize", json!({}));
    let wanted = [
        (
            "zebra giraffe elephant",
            json!({"path": "notes/animals.txt", "format": "text", "lines": [1, 3]}),
            // the name of the record says the lines of a text
            "1. notes/animals.txt:1-3 (score 0.8660254)\nfirst\n",
        ),
        (
            "pump valve pressure",
            json!({"path": "manual.pdf", "format": "pdf", "page": 2}),
            "manual.pdf (pdf): page 2\n",
        ),
        (
            "apple price",
            json!({"path": "prices.xlsx", "format": "xlsx", "sheet": "Prices",
                   "cells": "A1:B2", "rows": [1, 2]}),
            "prices.xlsx (xlsx): sheet \"Prices\", cells A1:B2\n",
        ),
        (
            "a list of them",
            json!({"path": "tools.docx", "format": "docx", "blocks": [1, 2],
                   "heading": "The tools"}),
            "tools.docx (docx): blocks 1 to 2, under the heading \"The tools\"\n",
        ),
        (
            "hammer drives a nail",
            json!({"path": "tools.docx", "format": "docx", "blocks": [3, 3],
                   "heading": "The tools", "table": {"number": 1, "rows": [1, 2]}}),
            "tools.docx (docx): rows 1 to 2 of the table 1, under the heading \"The tools\"\n",
        ),
        (
            "sunset beach",
            json!({"path": "photos/sunset.png", "format": "png", "width": 640, "height": 480}),
            "photos/sunset.png (png): a picture of 640 by 480 points\n",
        ),
        (
            "mountain snow",
            json!({"path": "photos/peak.jpg", "format": "jpeg", "width": 800, "height": 600}),
            "photos/peak.jpg (jpeg): a picture of 800 by 600 points\n",
        ),
    ];
    for (words, source, said) in &wanted {
        // the tool of the server
        let r = session.search(json!({"query": words, "limit": 1}));
        assert_eq!(r["isError"], false, "{r}");
        let result = &r["structuredContent"]["results"][0];
        assert_eq!(&result["source"], source, "{words}");
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(said), "{words}: {text}");
        // the command, which says the same of the same record
        let line = aildb(
            top.path(),
            &[
                "search", given, "--text", words, "--stale", "-k", "1", "--data",
            ],
        );
        assert_eq!(line.code, Some(0), "{}", line.err);
        let line: Json = serde_json::from_str(&line.out).unwrap();
        assert_eq!(line["name"], result["name"], "{words}");
        assert_eq!(&line["source"], source, "{words}");
        assert_eq!(line["fields"], result["fields"], "{words}");
        // a picture has no text, and no byte of its file is in a
        // result: the original is asked of the index by the path
        if source.get("width").is_some() {
            assert_eq!(result["text"], Json::Null);
            assert_eq!(line["data"], "");
            assert!(!text.contains("sunset beach") && !text.contains("mountain snow"));
        } else {
            assert_eq!(result["text"], line["data"], "{words}");
        }
    }
    // a search by a vector of the same index says the source too
    let zeros = vec!["0"; 511].join(",");
    let line = aildb(
        top.path(),
        &["search", given, "-x", &format!("1,{zeros}"), "-k", "1"],
    );
    let line: Json = serde_json::from_str(&line.out).unwrap();
    assert!(line["source"]["path"].is_string(), "{line}");
    session.end();

    // a record of an index that is of no directory has no source,
    // whatever its fields are
    let records = common::write(
        top.path(),
        "r.jsonl",
        b"{\"name\":\"east\",\"vector\":[1,0],\"fields\":{\"path\":\"a.txt\",\"language\":\"text\",\"start\":1,\"end\":2}}\n",
    );
    let file = top.path().join("i.aildb");
    let built = aildb(
        top.path(),
        &[
            "build",
            file.to_str().unwrap(),
            "-r",
            records.to_str().unwrap(),
        ],
    );
    assert_eq!(built.code, Some(0), "{}", built.err);
    let line = aildb(top.path(), &["search", file.to_str().unwrap(), "-x", "1,0"]);
    let line: Json = serde_json::from_str(&line.out).unwrap();
    assert!(line.get("source").is_none(), "{line}");
    let mut session = Session::start(top.path(), &["-s", file.to_str().unwrap()]);
    session.ask("initialize", json!({}));
    let r = session.search(json!({"vector": [1, 0]}));
    assert!(
        r["structuredContent"]["results"][0].get("source").is_none(),
        "{r}"
    );
    session.end();
}

#[test]
fn a_text_that_has_the_name_of_a_pdf_file_has_lines_and_no_page() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    // two texts under the name of a PDF file, of two lines and of
    // one, beside a PDF file
    put(&dir, "notes.pdf", b"first text\nsecond zebra\n");
    put(&dir, "one.pdf", b"a lonely giraffe\n");
    put(
        &dir,
        "manual.pdf",
        &common::pdf_file(&[&["cover sheet title"], &["pump valve pressure"]]),
    );
    let given = dir.to_str().unwrap();
    let r = aildb(top.path(), &["index", given, "-m", "fake:64"]);
    assert_eq!(r.code, Some(0), "{}", r.err);

    let mut session = Session::start(top.path(), &["-d", given, "--stale"]);
    session.ask("initialize", json!({}));
    let wanted = [
        (
            "second zebra",
            json!({"path": "notes.pdf", "format": "text", "lines": [1, 2]}),
            "text",
        ),
        (
            "lonely giraffe",
            json!({"path": "one.pdf", "format": "text", "lines": [1, 1]}),
            "text",
        ),
        (
            "pump valve pressure",
            json!({"path": "manual.pdf", "format": "pdf", "page": 2}),
            "pdf",
        ),
    ];
    for (words, source, language) in &wanted {
        let r = session.search(json!({"query": words, "limit": 1}));
        assert_eq!(r["isError"], false, "{r}");
        let result = &r["structuredContent"]["results"][0];
        assert_eq!(&result["source"], source, "{words}");
        assert_eq!(&result["fields"]["language"], language, "{words}");
        // the words of the tool name a page only for the PDF file
        let text = r["content"][0]["text"].as_str().unwrap();
        assert_eq!(text.contains("page"), *language == "pdf", "{text}");
        let line = aildb(
            top.path(),
            &["search", given, "--text", words, "--stale", "-k", "1"],
        );
        assert_eq!(line.code, Some(0), "{}", line.err);
        let line: Json = serde_json::from_str(&line.out).unwrap();
        assert_eq!(&line["source"], source, "{words}");
        assert_eq!(line["name"], result["name"], "{words}");
    }
    session.end();
}
