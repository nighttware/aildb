//! `aildb index`: the index of a directory made, refreshed for what
//! changed, and made again for another configuration. The engine is
//! the one of the tests, so the file is compiled with the feature
//! `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::store::Index;
use common::{Ran, aildb_env};
use serde_json::Value as Json;

fn put(dir: &Path, path: &str, bytes: &[u8]) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

/// `aildb index DIR ARGS`, where git finds no work tree above the
/// directory.
fn index(dir: &Path, args: &[&str]) -> Ran {
    let mut all: Vec<&std::ffi::OsStr> = vec!["index".as_ref(), dir.as_os_str()];
    all.extend(args.iter().map(std::ffi::OsStr::new));
    aildb_env(
        &all,
        &[(
            "GIT_CEILING_DIRECTORIES",
            dir.parent().unwrap().to_str().unwrap(),
        )],
    )
}

fn line(r: &Ran) -> Json {
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    serde_json::from_str(&r.out).unwrap()
}

/// The names of the records of the index that were not taken out, in
/// their order.
fn names(dir: &Path) -> Vec<String> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                out.push(records.get(i).unwrap().name.to_string());
            }
        }
    }
    out.sort();
    out
}

/// A directory of three files that are text, one that is not and one
/// that is empty.
fn directory() -> (tempfile::TempDir, std::path::PathBuf) {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "a.txt", b"alpha beta\n");
    put(&dir, "src/b.rs", b"fn main() {}\n\nzebra\n");
    put(&dir, "docs/c.md", b"# gamma\n");
    put(&dir, "image.bin", b"\x00\x01\x02");
    put(&dir, "empty.txt", b"");
    (top, dir)
}

#[test]
fn a_directory_indexed_and_refreshed() {
    let (_top, dir) = directory();
    let first = line(&index(&dir, &["-m", "fake:8"]));
    assert_eq!(first["files"], 5);
    assert_eq!(first["records"], 3);
    assert_eq!(first["added"], 5);
    assert_eq!(first["embedded"], 3);
    assert_eq!(first["passed_over"], 2);
    assert_eq!(first["git"], false);
    assert_eq!(first["rebuilt"], false);
    assert_eq!(names(&dir), ["a.txt:1-1", "docs/c.md:1-1", "src/b.rs:1-3"]);
    // the index is one file, and the lock of its writers beside it
    let mut top: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with(".aildb"))
        .collect();
    top.sort();
    assert_eq!(top, [".aildb", ".aildb.lock"]);

    // nothing changed: nothing is embedded and no byte is written
    let before = std::fs::read(dir.join(".aildb")).unwrap();
    let second = line(&index(&dir, &[]));
    assert_eq!(second["unchanged"], 5);
    assert_eq!(second["embedded"], 0);
    assert_eq!(second["records"], 3);
    assert_eq!(second["passed_over"], 2);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), before);

    // one file changed, one new, one gone
    put(&dir, "a.txt", b"alpha beta\ndelta\n");
    put(&dir, "new.txt", b"epsilon\n");
    std::fs::remove_file(dir.join("docs/c.md")).unwrap();
    let third = line(&index(&dir, &[]));
    assert_eq!(third["changed"], 1);
    assert_eq!(third["added"], 1);
    assert_eq!(third["removed"], 1);
    assert_eq!(third["unchanged"], 3);
    assert_eq!(third["embedded"], 2);
    assert_eq!(third["files"], 5);
    assert_eq!(third["records"], 3);
    assert_eq!(names(&dir), ["a.txt:1-2", "new.txt:1-1", "src/b.rs:1-3"]);
    // the old file is a start of the new one: the run appended
    let after = std::fs::read(dir.join(".aildb")).unwrap();
    assert_eq!(&after[..before.len()], &before[..]);

    // a file written again with the bytes it had is not embedded
    put(&dir, "new.txt", b"epsilon\n");
    let fourth = line(&index(&dir, &[]));
    assert_eq!(fourth["embedded"], 0);
    assert_eq!(fourth["unchanged"], 5);
}

#[test]
fn the_fields_and_the_data_of_a_record() {
    let (_top, dir) = directory();
    line(&index(&dir, &["-m", "fake:8"]));
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let s = &index.segments()[0];
    let records = index.records(s).unwrap();
    let at = (0..records.len())
        .find(|i| records.get(*i).unwrap().name == "src/b.rs:1-3")
        .unwrap();
    let json = format!("{:?}", records.get(at).unwrap().to_owned().fields);
    assert_eq!(
        json,
        "{\"end\": Integer(3), \"language\": Text(\"rust\"), \"path\": Text(\"src/b.rs\"), \"start\": Integer(1)}"
    );
    let data = index.data(s).unwrap().unwrap();
    assert_eq!(data.get(at).unwrap(), b"fn main() {}\n\nzebra\n");
    assert_eq!(index.header().dimension, 8);
}

#[test]
fn a_compaction_between_two_runs() {
    let (_top, dir) = directory();
    line(&index(&dir, &["-m", "fake:8"]));
    put(&dir, "a.txt", b"other words\n");
    line(&index(&dir, &[]));
    let r = common::on("compact", &dir.join(".aildb"));
    assert_eq!(r.code, Some(0), "{}", r.err);
    // the manifest holds after it: nothing is embedded again, and a
    // file that changes still has its old records taken out
    let same = line(&index(&dir, &[]));
    assert_eq!(same["embedded"], 0);
    assert_eq!(same["unchanged"], 5);
    put(&dir, "src/b.rs", b"fn other() {}\n");
    let changed = line(&index(&dir, &[]));
    assert_eq!(changed["changed"], 1);
    assert_eq!(names(&dir), ["a.txt:1-1", "docs/c.md:1-1", "src/b.rs:1-1"]);
}

#[test]
fn another_configuration() {
    let (_top, dir) = directory();
    line(&index(&dir, &["-m", "fake:8", "--query-prefix", "q: "]));
    // what a search or a new segment uses changes without a new index
    let r = line(&index(&dir, &["--query-prefix", "query: ", "--int8", "on"]));
    assert_eq!(r["rebuilt"], false);
    assert_eq!(r["embedded"], 0);
    // the cut of the files makes it anew, and what was not named stays
    let r = line(&index(&dir, &["--lines", "1"]));
    assert_eq!(r["rebuilt"], true);
    assert_eq!(r["added"], 5);
    assert_eq!(r["embedded"], 4);
    assert_eq!(
        names(&dir),
        ["a.txt:1-1", "docs/c.md:1-1", "src/b.rs:1-1", "src/b.rs:3-3"]
    );
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    let config = String::from_utf8(index_file.root().sections["config"].clone()).unwrap();
    assert!(config.contains("\"query_prefix\":\"query: \""), "{config}");
    assert!(config.contains("\"int8\":true"), "{config}");
    assert!(config.contains("\"lines\":1"), "{config}");
    drop(index_file);
    // another model, of another dimension
    let r = line(&index(&dir, &["-m", "fake:4"]));
    assert_eq!(r["rebuilt"], true);
    assert_eq!(
        Index::open(&dir.join(".aildb")).unwrap().header().dimension,
        4
    );
    // the data of the records left out
    let r = line(&index(&dir, &["--store", "off"]));
    assert_eq!(r["rebuilt"], true);
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    assert!(
        index_file
            .data(&index_file.segments()[0])
            .unwrap()
            .is_none()
    );
}

#[test]
fn what_is_refused() {
    let (_top, dir) = directory();
    let r = index(&dir, &[]);
    assert_eq!(r.code, Some(2));
    assert_eq!(
        r.err,
        "aildb: a directory that has no index needs a model: -m FILE\n"
    );
    assert!(!dir.join(".aildb").exists());
    let r = index(&dir.join("a.txt"), &["-m", "fake:8"]);
    assert_eq!(r.code, Some(2));
    let r = index(&dir.join("nowhere"), &["-m", "fake:8"]);
    assert_eq!(r.code, Some(4));
    let r = index(&dir, &["-m", "fake:8", "--bytes", "10"]);
    assert_eq!(r.code, Some(2));
    let r = index(&dir, &["-m", "fake:8", "--store", "yes"]);
    assert_eq!(r.code, Some(2));
    // an index that build wrote is none of a directory
    let records = common::write(
        dir.parent().unwrap(),
        "r.jsonl",
        b"{\"name\":\"a\",\"vector\":[1,0]}\n",
    );
    let built = dir.join(".aildb");
    let r = common::aildb(&[
        "build".as_ref(),
        built.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
    ]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    let before = std::fs::read(&built).unwrap();
    let r = index(&dir, &["-m", "fake:8"]);
    assert_eq!(r.code, Some(3));
    assert!(r.err.contains("is no index of a directory"), "{}", r.err);
    assert_eq!(std::fs::read(&built).unwrap(), before);
}

#[test]
fn an_engine_that_fails_keeps_the_index() {
    let (_top, dir) = directory();
    line(&index(&dir, &["-m", "fake:8"]));
    let before = names(&dir);
    put(&dir, "bad.txt", b"fail-embedding\n");
    put(&dir, "good.txt", b"good\n");
    let r = index(&dir, &[]);
    assert_eq!(r.code, Some(7));
    assert_eq!(r.out, "");
    assert_eq!(r.err, "aildb: the fake engine was asked to fail\n");
    assert_eq!(names(&dir), before);
    std::fs::remove_file(dir.join("bad.txt")).unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!(r["added"], 1);
    assert_eq!(r["records"], 4);
}

/// A file that is there and cannot be read is no file that went away:
/// the run fails, and the index keeps the records it has of it. Only a
/// system with the permissions of Unix takes the reading away, and not
/// from its administrator.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_keeps_its_records() {
    use std::os::unix::fs::PermissionsExt;
    let (_top, dir) = directory();
    line(&index(&dir, &["-m", "fake:8"]));
    let before = names(&dir);
    let file = dir.join("a.txt");
    put(
        &dir,
        "a.txt",
        b"written again, and then closed to its reader\n",
    );
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        // the administrator reads it all the same
        return;
    }
    let r = index(&dir, &[]);
    assert_eq!(r.code, Some(4));
    assert_eq!(r.out, "");
    assert!(
        r.err.starts_with("aildb: cannot read ") && r.err.contains("a.txt"),
        "{}",
        r.err
    );
    assert_eq!(names(&dir), before);
    // read again, it is a file that changed
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!(
        (r["changed"].as_u64(), r["removed"].as_u64()),
        (Some(1), Some(0))
    );
    // and one that went away takes its records with it
    std::fs::remove_file(&file).unwrap();
    assert_eq!(line(&index(&dir, &[]))["removed"], 1);
}

/// A file below a directory that cannot be entered is no file that
/// went away either, whether git lists it still, as one it tracks, or
/// leaves it out, as one it does not, and whether the directory is
/// closed to a name or only to the list of its names: the run fails,
/// and the index keeps its records.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_looked_at_keeps_its_records() {
    use std::os::unix::fs::PermissionsExt;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("repo");
    put(&dir, "nested/tracked.txt", b"a line that git tracks\n");
    put(&dir, "top.txt", b"a line beside it\n");
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .env("GIT_CEILING_DIRECTORIES", top.path())
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !git(&["init", "-q"]) {
        eprintln!("no git: the test did nothing");
        return;
    }
    assert!(git(&["add", "."]));
    assert!(git(&["commit", "-q", "-m", "one"]));
    // one that git does not track, which it leaves out of its list
    // with a warning once it cannot open the directory
    put(
        &dir,
        "apart/untracked.txt",
        b"a line that git does not track\n",
    );
    assert_eq!(line(&index(&dir, &["-m", "fake:8"]))["git"], true);
    let before = names(&dir);
    assert_eq!(before.len(), 3);
    let nested = dir.join("nested");
    std::fs::set_permissions(&nested, std::fs::Permissions::from_mode(0o600)).unwrap();
    if std::fs::symlink_metadata(nested.join("tracked.txt")).is_ok() {
        // the administrator enters it all the same
        return;
    }
    let r = index(&dir, &[]);
    std::fs::set_permissions(&nested, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(r.code, Some(4));
    assert_eq!(r.out, "");
    assert!(
        r.err.starts_with("aildb: cannot look at ") && r.err.contains("tracked.txt"),
        "{}",
        r.err
    );
    assert_eq!(names(&dir), before);
    // closed altogether, and then open to a name and closed to a
    // list of its names, where the file can still be looked at
    let apart = dir.join("apart");
    for mode in [0o000, 0o100] {
        std::fs::set_permissions(&apart, std::fs::Permissions::from_mode(mode)).unwrap();
        let r = index(&dir, &[]);
        // nor does another configuration make the index without it
        let other = index(&dir, &["-m", "fake:16"]);
        std::fs::set_permissions(&apart, std::fs::Permissions::from_mode(0o755)).unwrap();
        for r in [r, other] {
            assert_eq!(r.code, Some(4), "{mode:o}");
            assert_eq!(r.out, "");
            assert!(
                r.err.starts_with("aildb: ") && r.err.contains("apart"),
                "{}",
                r.err
            );
        }
        assert_eq!(names(&dir), before);
    }
    // entered again, nothing of it changed
    let r = line(&index(&dir, &[]));
    assert_eq!(
        (r["changed"].as_u64(), r["removed"].as_u64()),
        (Some(0), Some(0))
    );
    // and a file that is no longer there takes its records with it
    std::fs::remove_file(nested.join("tracked.txt")).unwrap();
    assert_eq!(line(&index(&dir, &[]))["removed"], 1);
    // as does one that is there and that git is told to ignore
    put(&dir, ".gitignore", b"apart/\n");
    let r = line(&index(&dir, &[]));
    assert_eq!(
        (r["added"].as_u64(), r["removed"].as_u64()),
        (Some(1), Some(1))
    );
}

#[test]
fn a_run_while_another_holds_the_lock() {
    let (_top, dir) = directory();
    line(&index(&dir, &["-m", "fake:8"]));
    let held = aildb::store::writer::lock(&dir.join(".aildb")).unwrap();
    put(&dir, "more.txt", b"more\n");
    let r = index(&dir, &[]);
    assert_eq!(r.code, Some(5));
    assert_eq!(r.out, "");
    drop(held);
    assert_eq!(line(&index(&dir, &[]))["added"], 1);
}

#[test]
fn a_segment_that_is_appended_has_the_groups_of_the_index() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let lines = |from: usize, count: usize| -> String {
        (from..from + count)
            .map(|i| format!("word{i} w{}\n", i % 37))
            .collect()
    };
    let groups = || {
        Index::open(&dir.join(".aildb"))
            .unwrap()
            .verify()
            .unwrap()
            .groups
    };
    // a file of 1100 chunks is a segment of its own, in as many
    // groups as the square root of its records
    put(&dir, "one.txt", lines(0, 1100).as_bytes());
    let r = line(&index(&dir, &["-m", "fake:16", "--lines", "1"]));
    assert_eq!(r["records"], 1100);
    let alone = groups();
    assert!((30..=33).contains(&alone), "{alone} groups");
    // a second one of as many chunks joins an index of 4400 records:
    // it has more groups than the first, though no more records
    put(&dir, "two.txt", lines(1100, 3300).as_bytes());
    assert_eq!(line(&index(&dir, &[]))["records"], 4400);
    let two = groups() - alone;
    put(&dir, "three.txt", lines(4400, 1100).as_bytes());
    let r = line(&index(&dir, &[]));
    assert_eq!(
        (r["records"].as_u64(), r["compacted"].as_bool()),
        (Some(5500), Some(false))
    );
    let three = groups() - alone - two;
    assert!(three > alone + 20 && three <= 1100 / 16, "{three} groups");
    assert!(aildb::search::groups::count_within(1100, 5500) == 68);
}

#[test]
fn many_chunks_in_groups_and_integers() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    // 1100 chunks of a line each in one file: one segment, in groups
    let text: String = (0..1100)
        .map(|i| format!("word{i} w{}\n", i % 37))
        .collect();
    put(&dir, "big.txt", text.as_bytes());
    put(&dir, "small.txt", b"small\n");
    let r = line(&index(
        &dir,
        &["-m", "fake:16", "--lines", "1", "--int8", "on"],
    ));
    assert_eq!(r["records"], 1101);
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    let report = index_file.verify().unwrap();
    assert_eq!(report.segments, 2);
    assert!(report.groups > 0);
    assert_eq!(report.integers, 2);
    drop(index_file);
    // with groups off the same records are written as they come
    let r = line(&index(&dir, &["--lines", "2", "--groups", "off"]));
    assert_eq!(r["rebuilt"], true);
    assert_eq!(
        Index::open(&dir.join(".aildb"))
            .unwrap()
            .verify()
            .unwrap()
            .groups,
        0
    );
}

#[test]
fn a_pdf_file_is_indexed_by_its_pages() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let bytes = common::pdf_file(&[
        &["The zebra has stripes."],
        &[],
        &["A hammer drives a nail."],
    ]);
    put(&dir, "papers/animals.pdf", &bytes);
    // a file of that name that is none is taken for what it is
    put(&dir, "notes.pdf", b"only text\n");
    put(&dir, "broken.pdf", b"%PDF-1.4\n\x00\x01 nothing");
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(r["files"], 3);
    assert_eq!(r["passed_over"], 1);
    assert_eq!(
        names(&dir),
        [
            "notes.pdf:1-1",
            "papers/animals.pdf:1-1",
            "papers/animals.pdf:3-3"
        ]
    );
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    let s = &index_file.segments()[0];
    let records = index_file.records(s).unwrap();
    let at = (0..records.len())
        .find(|i| records.get(*i).unwrap().name == "papers/animals.pdf:3-3")
        .unwrap();
    let fields = format!("{:?}", records.get(at).unwrap().to_owned().fields);
    assert!(fields.contains("\"language\": Text(\"pdf\")"), "{fields}");
    let data = index_file.data(s).unwrap().unwrap();
    let text = std::str::from_utf8(data.get(at).unwrap()).unwrap();
    assert!(text.contains("A hammer drives a nail."), "{text:?}");
}

#[test]
fn a_workbook_is_indexed_by_the_rows_of_its_sheets() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let bytes = common::xlsx_file(&[
        (
            "Prices",
            &[
                (1, 0, "Fruit"),
                (1, 1, "Price"),
                (2, 0, "Apple"),
                (2, 1, "1.5"),
            ],
        ),
        ("Notes", &[(2, 1, "Who"), (3, 1, "Ana")]),
    ]);
    put(&dir, "books/prices.xlsx", &bytes);
    // a file of that name that is a text is taken for what it is, and
    // a package that is no workbook gives nothing
    put(&dir, "notes.xlsx", b"only text\n");
    put(
        &dir,
        "other.xlsx",
        &common::zip_file(&[("a.txt", b"a text")]),
    );
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(r["files"], 3);
    assert_eq!(r["records"], 3);
    assert_eq!(r["passed_over"], 1);
    assert_eq!(
        names(&dir),
        [
            "books/prices.xlsx:Notes!B2:B3",
            "books/prices.xlsx:Prices!A1:B2",
            "notes.xlsx:1-1"
        ]
    );
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    let s = &index_file.segments()[0];
    let records = index_file.records(s).unwrap();
    let at = (0..records.len())
        .find(|i| records.get(*i).unwrap().name == "books/prices.xlsx:Prices!A1:B2")
        .unwrap();
    let fields = format!("{:?}", records.get(at).unwrap().to_owned().fields);
    for field in [
        "\"path\": Text(\"books/prices.xlsx\")",
        "\"start\": Integer(1)",
        "\"end\": Integer(2)",
        "\"language\": Text(\"xlsx\")",
        "\"sheet\": Text(\"Prices\")",
        "\"cells\": Text(\"A1:B2\")",
    ] {
        assert!(fields.contains(field), "{field} in {fields}");
    }
    let data = index_file.data(s).unwrap().unwrap();
    assert_eq!(
        data.get(at).unwrap(),
        b"Prices\nFruit | Price\nApple | 1.5\n"
    );

    // a run that reads nothing again, and the file with a row more
    let r = line(&index(&dir, &[]));
    assert_eq!(r["unchanged"], 3);
    assert_eq!(r["embedded"], 0);
    let bytes = common::xlsx_file(&[(
        "Prices",
        &[
            (1, 0, "Fruit"),
            (1, 1, "Price"),
            (2, 0, "Apple"),
            (2, 1, "1.5"),
            (3, 0, "Pear"),
            (3, 1, "2"),
        ],
    )]);
    put(&dir, "books/prices.xlsx", &bytes);
    let r = line(&index(&dir, &[]));
    assert_eq!(r["changed"], 1);
    assert_eq!(r["records"], 2);
    assert_eq!(
        names(&dir),
        ["books/prices.xlsx:Prices!A1:B3", "notes.xlsx:1-1"]
    );
}

#[test]
fn a_document_is_indexed_by_its_headings_and_its_tables() {
    use common::{docx_h, docx_p, docx_table};
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let body = [
        docx_h("The tools"),
        docx_p("A list of them:"),
        docx_table(&[&["Tool", "Use"], &["Hammer", "Drives a nail"]]),
    ]
    .concat();
    put(&dir, "letters/tools.docx", &common::docx_file(&body));
    // a file of that name that is a text is taken for what it is
    put(&dir, "notes.docx", b"only text\n");
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(r["files"], 2);
    assert_eq!(r["records"], 3);
    assert_eq!(r["passed_over"], 0);
    assert_eq!(
        names(&dir),
        [
            "letters/tools.docx:1-2",
            "letters/tools.docx:3-3:1-2",
            "notes.docx:1-1"
        ]
    );
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    let s = &index_file.segments()[0];
    let records = index_file.records(s).unwrap();
    let at = |name: &str| {
        (0..records.len())
            .find(|i| records.get(*i).unwrap().name == name)
            .unwrap()
    };
    let table = at("letters/tools.docx:3-3:1-2");
    let fields = format!("{:?}", records.get(table).unwrap().to_owned().fields);
    for field in [
        "\"path\": Text(\"letters/tools.docx\")",
        "\"start\": Integer(3)",
        "\"end\": Integer(3)",
        "\"language\": Text(\"docx\")",
        "\"heading\": Text(\"The tools\")",
        "\"table\": Integer(1)",
        "\"first_row\": Integer(1)",
        "\"last_row\": Integer(2)",
    ] {
        assert!(fields.contains(field), "{field} in {fields}");
    }
    let text = at("letters/tools.docx:1-2");
    let fields = format!("{:?}", records.get(text).unwrap().to_owned().fields);
    assert!(
        fields.contains("\"heading\": Text(\"The tools\")"),
        "{fields}"
    );
    assert!(!fields.contains("table"), "{fields}");
    let data = index_file.data(s).unwrap().unwrap();
    assert_eq!(data.get(text).unwrap(), b"The tools\nA list of them:\n");
    assert_eq!(
        data.get(table).unwrap(),
        b"The tools\nTool | Use\nHammer | Drives a nail\n"
    );
}

#[test]
fn the_line_says_the_files_that_a_reader_could_not_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "a.txt", b"a zebra has stripes\n");
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(r["skipped"], serde_json::json!([]));
    // a file of Word that is encrypted, or of the older format
    put(&dir, "old.docx", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0");
    put(&dir, "huge.png", &common::png_head(70000, 70000));
    let said = serde_json::json!([
        {"path": "huge.png", "reason": "it is a picture of 70000 by 70000 points, and one of at most 268435456 is read"},
        {"path": "old.docx", "reason": "it is encrypted with a password, or of the format of Office before 2007"},
    ]);
    let r = line(&index(&dir, &[]));
    assert_eq!(r["skipped"], said);
    assert_eq!(r["passed_over"], 2);
    assert_eq!(r["records"], 1);
    // a run that reads no file says them still
    let r = line(&index(&dir, &[]));
    assert_eq!(r["unchanged"], 3);
    assert_eq!(r["skipped"], said);
}

#[test]
fn a_run_that_leaves_many_segments_compacts() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let text = |n: usize| -> Vec<u8> {
        (0..70)
            .flat_map(|i| format!("file {n} line {i} words\n").into_bytes())
            .collect()
    };
    let segments = || Index::open(&dir.join(".aildb")).unwrap().segments().len();
    put(&dir, "f0.txt", &text(0));
    let first = line(&index(&dir, &["-m", "fake:8", "--lines", "1"]));
    assert_eq!(first["compacted"], false);
    // each run appends a segment, and the sixteenth leaves sixteen
    for n in 1..16 {
        put(&dir, &format!("f{n}.txt"), &text(n));
        assert_eq!(line(&index(&dir, &[]))["compacted"], false, "run {n}");
    }
    assert_eq!(segments(), 16);
    let before = names(&dir);
    put(&dir, "f16.txt", &text(16));
    let r = line(&index(&dir, &[]));
    assert_eq!(r["compacted"], true);
    assert_eq!(r["records"], 17 * 70);
    assert_eq!(
        r["bytes"],
        std::fs::metadata(dir.join(".aildb")).unwrap().len()
    );
    let index_now = Index::open(&dir.join(".aildb")).unwrap();
    let report = index_now.verify().unwrap();
    // one segment, and in groups, which no segment of 70 records had
    assert_eq!((report.segments, report.removed), (1, 0));
    assert!(report.groups > 1);
    drop(index_now);
    let after = names(&dir);
    assert_eq!(after.len(), 17 * 70);
    assert!(before.iter().all(|n| after.binary_search(n).is_ok()));
    // the list of the files holds after it
    let same = line(&index(&dir, &[]));
    assert_eq!(
        (&same["embedded"], &same["unchanged"]),
        (&0.into(), &17.into())
    );
    assert_eq!(same["compacted"], false);
}

#[test]
fn a_run_that_leaves_more_taken_out_than_kept_compacts() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    for name in ["a.txt", "b.txt", "c.txt"] {
        put(&dir, name, format!("words of {name}\n").as_bytes());
    }
    assert_eq!(line(&index(&dir, &["-m", "fake:8"]))["compacted"], false);
    // one of three taken out is fewer than are kept
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!(r["compacted"], false);
    let long = r["bytes"].as_u64().unwrap();
    std::fs::remove_file(dir.join("b.txt")).unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!(r["compacted"], true);
    assert!(r["bytes"].as_u64().unwrap() < long);
    let report = Index::open(&dir.join(".aildb")).unwrap().verify().unwrap();
    assert_eq!((report.records, report.removed, report.segments), (1, 0, 1));
    assert_eq!(names(&dir), ["c.txt:1-1"]);
}

#[test]
fn a_file_of_any_length_is_indexed() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    // more bytes than a run reads at once, and more chunks than it
    // embeds before it writes a segment
    let mut long = String::new();
    let mut n = 0;
    while long.len() < 3 << 20 {
        n += 1;
        long.push_str(&format!("line {n} of a long file {}\n", "word ".repeat(60)));
    }
    put(&dir, "long.txt", long.as_bytes());
    put(&dir, "short.txt", b"alpha\n");
    // a long file that is no text, by a byte far from its start
    let mut image = vec![b'a'; 2 << 20];
    image[(1 << 20) + 5] = 0;
    put(&dir, "image.bin", &image);
    let limits = aildb::index::chunk::Limits {
        lines: 4,
        bytes: 1500,
    };
    let whole = aildb::index::chunk::cut(&long, limits);
    assert!(whole.len() > 2 * aildb::index::BATCH);
    let mut expected: Vec<String> = whole
        .iter()
        .map(|c| format!("long.txt:{}-{}", c.start, c.end))
        .collect();
    expected.push("short.txt:1-1".to_string());
    expected.sort();

    let r = line(&index(&dir, &["-m", "fake:8", "--lines", "4"]));
    assert_eq!(r["files"], 3);
    assert_eq!(r["added"], 3);
    assert_eq!(r["passed_over"], 1);
    assert_eq!(r["records"], expected.len());
    assert_eq!(r["embedded"], expected.len());
    assert_eq!(names(&dir), expected);
    // the data of a record are the lines of its chunk
    let by_name: std::collections::BTreeMap<String, &aildb::index::chunk::Chunk> = whole
        .iter()
        .map(|c| (format!("long.txt:{}-{}", c.start, c.end), c))
        .collect();
    let index_file = Index::open(&dir.join(".aildb")).unwrap();
    let mut seen = 0;
    for s in index_file.segments() {
        let records = index_file.records(s).unwrap();
        let data = index_file.data(s).unwrap().unwrap();
        for i in 0..records.len() {
            let name = records.get(i).unwrap().name.to_string();
            if let Some(c) = by_name.get(&name) {
                assert_eq!(data.get(i).unwrap(), c.text.as_bytes());
                seen += 1;
            }
        }
    }
    assert_eq!(seen, whole.len());
    drop(index_file);

    // nothing changed: nothing is embedded
    let before = std::fs::read(dir.join(".aildb")).unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!(r["unchanged"], 3);
    assert_eq!(r["embedded"], 0);
    assert_eq!(r["passed_over"], 1);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), before);

    // a line more at its end: its records are those of the file as it
    // is now
    long.push_str("the last line\n\nzebra\n");
    put(&dir, "long.txt", long.as_bytes());
    let whole = aildb::index::chunk::cut(&long, limits);
    let r = line(&index(&dir, &[]));
    assert_eq!(r["changed"], 1);
    assert_eq!(r["unchanged"], 2);
    assert_eq!(r["records"], whole.len() + 1);
    assert_eq!(r["embedded"], whole.len());
    let got = names(&dir);
    assert_eq!(got.len(), whole.len() + 1);
    assert!(got.contains(&format!("long.txt:{0}-{0}", n + 3)), "{n}");

    // and when it goes away, so do they
    std::fs::remove_file(dir.join("long.txt")).unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!(r["removed"], 1);
    assert_eq!(names(&dir), ["short.txt:1-1"]);
}

#[test]
fn the_line_says_the_pages_of_a_pdf_file_that_were_not_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "a.txt", b"a zebra has stripes\n");
    let whole = common::pdf_file(&[&["The giraffe is tall."]]);
    put(&dir, "whole.pdf", &whole);
    // an index of which every page was read names no file
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(r["partial"], serde_json::json!([]));

    let pages: &[&[&str]] = &[
        &["The zebra has stripes."],
        &["The giraffe is tall."],
        &["A hammer drives a nail."],
    ];
    let holed = common::pdf_without_page(common::pdf_file(pages), 2);
    put(&dir, "papers/holed.pdf", &holed);
    let r = line(&index(&dir, &[]));
    // the file is none that was passed over: it has its two records
    assert_eq!(
        (&r["added"], &r["passed_over"], &r["records"]),
        (&1.into(), &0.into(), &4.into())
    );
    let said = serde_json::json!([{"path": "papers/holed.pdf", "pages": [2]}]);
    assert_eq!(r["partial"], said);
    assert!(names(&dir).contains(&"papers/holed.pdf:3-3".to_string()));
    // and a run that reads no file says it as well
    let r = line(&index(&dir, &[]));
    assert_eq!((&r["unchanged"], &r["embedded"]), (&3.into(), &0.into()));
    assert_eq!(r["partial"], said);
}

#[test]
fn the_pictures_are_indexed_with_the_projector_of_a_model() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "a.txt", b"a giraffe is tall\n");
    let mut zebra = common::png_head(640, 480);
    zebra.extend_from_slice(b" zebra stripes ");
    put(&dir, "zebra.png", &zebra);
    let mut nail = common::jpeg_begun(800, 600, 0xC2, 8);
    nail.extend_from_slice(b" hammer nail ");
    put(&dir, "nail.jpg", &nail);
    // a model of texts: the pictures have no record, and are counted
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(
        (&r["records"], &r["images_skipped"]),
        (&1.into(), &2.into())
    );
    assert_eq!(r["skipped"], serde_json::json!([]));
    assert_eq!(names(&dir), ["a.txt:1-1"]);

    // the same model with a projector is another model: the index is
    // made anew, with a record for each picture, which has no data
    let projector = top.path().join("projector.gguf");
    std::fs::write(&projector, b"GGUF one").unwrap();
    let given = projector.to_str().unwrap();
    let r = line(&index(&dir, &["-m", "fake:16", "--projector", given]));
    assert_eq!(r["rebuilt"], true);
    assert_eq!(
        (&r["records"], &r["images_skipped"]),
        (&3.into(), &0.into())
    );
    assert_eq!(r["originals"], 3);
    assert_eq!(names(&dir), ["a.txt:1-1", "nail.jpg", "zebra.png"]);
    let record = serde_json::json!({
        "name": "zebra.png",
        "rank": 1,
        "fields": {"height": 480, "language": "png", "path": "zebra.png", "width": 640},
        "source": {"path": "zebra.png", "format": "png", "width": 640, "height": 480},
    });
    let found = common::aildb_env(
        &[
            "search".as_ref(),
            dir.as_os_str(),
            "--text".as_ref(),
            "zebra".as_ref(),
            "-k".as_ref(),
            "1".as_ref(),
        ],
        &[],
    );
    let mut hit = line(&found);
    hit.as_object_mut().unwrap().remove("score");
    assert_eq!(hit, record);

    // a run that names nothing has the model and its projector still
    let r = line(&index(&dir, &[]));
    assert_eq!((&r["rebuilt"], &r["unchanged"]), (&false.into(), &3.into()));
    // other bytes in the file of the projector are another model
    std::fs::write(&projector, b"GGUF another").unwrap();
    let r = line(&index(&dir, &[]));
    assert_eq!((&r["rebuilt"], &r["embedded"]), (&true.into(), &3.into()));
    // the most tokens of a picture are of the configuration: another
    // number makes the index anew, a run that names none keeps the
    // one the index has, and the same number changes nothing
    let r = line(&index(&dir, &["--image-tokens", "256"]));
    assert_eq!((&r["rebuilt"], &r["embedded"]), (&true.into(), &3.into()));
    let r = line(&index(&dir, &[]));
    assert_eq!((&r["rebuilt"], &r["unchanged"]), (&false.into(), &3.into()));
    let r = line(&index(&dir, &["--image-tokens", "256"]));
    assert_eq!((&r["rebuilt"], &r["unchanged"]), (&false.into(), &3.into()));
    // a number that is not 64 to 4096 is no argument of the command
    let before = std::fs::read(dir.join(".aildb")).unwrap();
    for bad in ["63", "4097"] {
        let r = index(&dir, &["--image-tokens", bad]);
        assert_eq!(r.code, Some(2), "{}", r.err);
    }
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), before);
    // a projector that is not there is refused, and the index stays
    let before = std::fs::read(dir.join(".aildb")).unwrap();
    let missing = top.path().join("none.gguf");
    let r = index(
        &dir,
        &["-m", "fake:16", "--projector", missing.to_str().unwrap()],
    );
    assert_eq!(r.code, Some(7));
    assert!(r.err.contains("cannot read the projector"), "{}", r.err);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), before);
    // the model named without a projector has none
    let r = line(&index(&dir, &["-m", "fake:16"]));
    assert_eq!(r["rebuilt"], true);
    assert_eq!(
        (&r["records"], &r["images_skipped"]),
        (&1.into(), &2.into())
    );
    assert_eq!(r["originals"], 1);
}
