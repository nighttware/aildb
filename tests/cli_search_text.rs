//! `aildb search DIRECTORY --text`: the words embedded by the model of
//! the index, which is refreshed first. With the engine of the tests.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use common::{Ran, aildb_env};
use serde_json::Value as Json;

fn put(dir: &Path, path: &str, bytes: &[u8]) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

fn run(dir: &Path, command: &str, args: &[&str]) -> Ran {
    let mut all: Vec<&std::ffi::OsStr> = vec![command.as_ref(), dir.as_os_str()];
    all.extend(args.iter().map(std::ffi::OsStr::new));
    aildb_env(
        &all,
        &[(
            "GIT_CEILING_DIRECTORIES",
            dir.parent().unwrap().to_str().unwrap(),
        )],
    )
}

fn hits(r: &Ran) -> Vec<Json> {
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    r.out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn directory() -> (tempfile::TempDir, std::path::PathBuf) {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "animals.txt", b"zebra giraffe elephant\n");
    put(&dir, "src/tools.rs", b"hammer wrench pliers\n");
    put(&dir, "fruit.md", b"apple banana cherry\n");
    let r = run(&dir, "index", &["-m", "fake:64"]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    (top, dir)
}

#[test]
fn the_records_nearest_the_words() {
    let (_top, dir) = directory();
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "elephant giraffe zebra", "-k", "2", "--data"],
    ));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["name"], "animals.txt:1-1");
    assert_eq!(found[0]["fields"]["path"], "animals.txt");
    assert_eq!(found[0]["fields"]["start"], 1);
    assert_eq!(found[0]["data"], "zebra giraffe elephant\n");
    assert!(found[0]["score"].as_f64().unwrap() > found[1]["score"].as_f64().unwrap());
    // a filter by a field of a record
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "giraffe zebra", "-f", "language=rust"],
    ));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["name"], "src/tools.rs:1-1");
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "hammer", "-f", "path^=src/"],
    ));
    assert_eq!(found.len(), 1);
    // the index of a directory searched by a vector
    let zeros = vec!["0"; 63].join(",");
    let found = hits(&run(
        &dir,
        "search",
        &["-x", &format!("1,{zeros}"), "-k", "1"],
    ));
    assert_eq!(found.len(), 1);
}

#[test]
fn a_file_written_between_two_searches() {
    let (_top, dir) = directory();
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "submarine periscope", "-k", "1"],
    ));
    assert_ne!(found[0]["name"], "sea.txt:1-1");
    put(&dir, "sea.txt", b"submarine periscope\n");
    // as it is, without a refresh
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "submarine periscope", "-k", "1", "--stale"],
    ));
    assert_ne!(found[0]["name"], "sea.txt:1-1");
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "submarine periscope", "-k", "1"],
    ));
    assert_eq!(found[0]["name"], "sea.txt:1-1");
    std::fs::remove_file(dir.join("sea.txt")).unwrap();
    let found = hits(&run(
        &dir,
        "search",
        &["--text", "submarine periscope", "-k", "9"],
    ));
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|h| h["name"] != "sea.txt:1-1"));
}

#[test]
fn the_prefix_of_a_query_is_of_the_configuration() {
    let (_top, dir) = directory();
    let plain = hits(&run(&dir, "search", &["--text", "banana", "-k", "3"]));
    // a prefix that is the words of another file moves the result
    let r = run(&dir, "index", &["--query-prefix", "hammer wrench pliers "]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    let other = hits(&run(&dir, "search", &["--text", "banana", "-k", "3"]));
    assert_eq!(plain[0]["name"], "fruit.md:1-1");
    assert_eq!(other[0]["name"], "src/tools.rs:1-1");
}

#[test]
fn a_search_while_a_writer_holds_the_lock() {
    let (_top, dir) = directory();
    let held = aildb::store::writer::lock(&dir.join(".aildb")).unwrap();
    put(&dir, "sea.txt", b"submarine\n");
    // what is published is searched
    let found = hits(&run(&dir, "search", &["--text", "zebra", "-k", "1"]));
    assert_eq!(found[0]["name"], "animals.txt:1-1");
    drop(held);
}

/// The file of an index is searched in words as its directory is, also
/// when it was moved from it; it is read as it is.
#[test]
fn the_file_of_an_index_is_searched_as_it_is() {
    let (top, dir) = directory();
    let query = ["--text", "zebra", "-k", "2"];
    let by_directory = hits(&run(&dir, "search", &query));
    let moved = top.path().join("moved.aildb");
    std::fs::copy(dir.join(".aildb"), &moved).unwrap();
    let before = std::fs::read(&moved).unwrap();
    assert_eq!(hits(&run(&moved, "search", &query)), by_directory);
    put(&dir, "sea.txt", b"submarine\n");
    assert_eq!(
        hits(&run(&dir.join(".aildb"), "search", &query)),
        by_directory
    );
    assert_eq!(std::fs::read(&moved).unwrap(), before);
}

#[test]
fn what_is_refused() {
    let (top, dir) = directory();
    // a file that is no index, and one that is not there
    let r = run(&dir.join("animals.txt"), "search", &["--text", "x"]);
    assert_eq!(r.code, Some(3));
    let r = run(&dir.join("none"), "search", &["--text", "x"]);
    assert_eq!(r.code, Some(4));
    let bare = top.path().join("bare");
    std::fs::create_dir(&bare).unwrap();
    let r = run(&bare, "search", &["--text", "x"]);
    assert_eq!(r.code, Some(3));
    assert_eq!(
        r.err,
        format!(
            "aildb: {} has no index: aildb index makes one\n",
            bare.display()
        )
    );
    assert!(!bare.join(".aildb").exists());
    let r = run(&dir, "search", &["--text", "x", "-x", "1,0"]);
    assert_eq!(r.code, Some(2));
    let r = run(&dir, "search", &["--stale", "-x", "1,0"]);
    assert_eq!(r.code, Some(2));
    // the engine fails for the words
    let r = run(&dir, "search", &["--text", "fail-embedding"]);
    assert_eq!(r.code, Some(7));
    assert_eq!(r.out, "");
}
