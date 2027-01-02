//! The files of every format in one index: a run that finds them as
//! they were reads none, a file that is written again or goes away
//! leaves no record of what it was, and an index that an aildb
//! without the readers of a workbook and of a document made gets
//! their records. The engine is the one of the tests, so the file is
//! compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::index::extract;
use aildb::index::state::{MANIFEST, Manifest, RULES, Rules};
use aildb::index::{Options, run};
use aildb::store::{Index, Writer};
use common::{docx_file, docx_h, docx_p, docx_table, pdf_file, xlsx_file};
use serde_json::{Value as Json, json};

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

fn manifest(dir: &Path) -> (Manifest, Rules) {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let bytes = &index.root().sections[MANIFEST];
    (
        Manifest::decode(bytes).unwrap(),
        Rules::decode(bytes).unwrap(),
    )
}

fn workbook(rows: u32) -> Vec<u8> {
    let said: Vec<(u32, usize, String)> = (1..=rows)
        .flat_map(|r| [(r, 0, format!("item {r}")), (r, 1, r.to_string())])
        .collect();
    let cells: Vec<(u32, usize, &str)> = said.iter().map(|c| (c.0, c.1, c.2.as_str())).collect();
    xlsx_file(&[("Stock", &cells)])
}

fn document() -> Vec<u8> {
    docx_file(
        &[
            docx_h("The tools"),
            docx_p("A list of them:"),
            docx_table(&[&["Tool", "Use"], &["Hammer", "Drives a nail"]]),
        ]
        .concat(),
    )
}

/// A directory with a file of each format that has a reader.
fn directory(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.pdf"), pdf_file(&[&["The giraffe is tall."]])).unwrap();
    std::fs::write(dir.join("c.xlsx"), workbook(3)).unwrap();
    std::fs::write(dir.join("d.docx"), document()).unwrap();
    // pictures, of which no record is made yet
    std::fs::write(dir.join("e.png"), common::png_head(640, 480)).unwrap();
    std::fs::write(dir.join("f.jpg"), common::jpeg_begun(640, 480, 0xC0, 8)).unwrap();
}

const ALL: [&str; 5] = [
    "a.txt:1-1",
    "b.pdf:1-1",
    "c.xlsx:Stock!A1:B3",
    "d.docx:1-2",
    "d.docx:3-3:1-2",
];

#[test]
fn a_run_reads_nothing_again_and_a_change_leaves_nothing_of_before() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    directory(&dir);
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.passed_over), (6, 5, 2));
    assert_eq!(names(&dir), ALL);
    // the manifest names the readers of this aildb
    let (_, rules) = manifest(&dir);
    assert_eq!(rules.number, RULES);
    assert_eq!(rules.readers, extract::versions());
    let formats: Vec<&str> = rules.readers.keys().map(String::as_str).collect();
    let mut all = vec![
        "docx", "jpeg", "media", "pdf", "png", "text", "visual", "xlsx",
    ];
    // the pictures of a video have a reader where they are decoded
    all.retain(|format| cfg!(feature = "video") || *format != "visual");
    assert_eq!(formats, all);

    // as the directory is: no file is read, and nothing is written
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.changed, done.embedded), (6, 0, 0));
    assert_eq!(done.passed_over, 2);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);

    // a workbook with a row fewer and a document with a paragraph
    // more: the records of what they were are gone
    std::fs::write(dir.join("c.xlsx"), workbook(2)).unwrap();
    std::fs::write(
        dir.join("d.docx"),
        docx_file(&[docx_h("The tools"), docx_p("None is left.")].concat()),
    )
    .unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.unchanged, done.embedded), (2, 4, 2));
    assert_eq!(
        names(&dir),
        ["a.txt:1-1", "b.pdf:1-1", "c.xlsx:Stock!A1:B2", "d.docx:1-2"]
    );

    // a file that went away, and one that is no workbook any more
    std::fs::remove_file(dir.join("d.docx")).unwrap();
    std::fs::write(dir.join("c.xlsx"), common::zip_file(&[("a.txt", b"a")])).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.removed, done.changed, done.records), (1, 1, 2));
    assert_eq!(names(&dir), ["a.txt:1-1", "b.pdf:1-1"]);
    let (files, _) = manifest(&dir);
    assert_eq!(files.files["c.xlsx"].chunks, 0);
    assert!(!files.files.contains_key("d.docx"));
}

/// The index of `dir` as aildb 0.3.2 would have made it of the same
/// files: the rules 2, no reader named, and the files that are no
/// text and no PDF file listed with no chunk and none of their
/// records.
fn as_of_0_3_2(dir: &Path) {
    let path = dir.join(".aildb");
    // their records leave the index
    let mut taken = Vec::new();
    {
        let index = Index::open(&path).unwrap();
        for (n, s) in index.segments().iter().enumerate() {
            let records = index.records(s).unwrap();
            for i in 0..records.len() {
                let name = records.get(i).unwrap().name.to_string();
                if name.starts_with("c.xlsx") || name.starts_with("d.docx") {
                    taken.push((n, i as u64));
                }
            }
        }
    }
    let mut w = Writer::append(&path).unwrap();
    for (segment, record) in taken {
        w.remove(segment, record, 1).unwrap();
    }
    let mut v: Json = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v["rules"] = json!(2);
    v.as_object_mut().unwrap().remove("readers");
    for f in v["files"].as_array_mut().unwrap() {
        let path = f[0].as_str().unwrap().to_string();
        if path.ends_with(".xlsx") || path.ends_with(".docx") {
            f[4] = json!(0);
        }
    }
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
}

#[test]
fn an_index_made_without_their_readers_gets_the_workbook_and_the_document() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    directory(&dir);
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    as_of_0_3_2(&dir);
    assert_eq!(names(&dir), ["a.txt:1-1", "b.pdf:1-1"]);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.number, rules.readers.len()), (2, 0));

    // the files of the formats that have a reader now are read again,
    // though their length, their time and their sum are those of the
    // list; the text and the PDF file are not
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.unchanged, done.embedded), (4, 2, 3));
    assert_eq!(done.passed_over, 2);
    assert_eq!(names(&dir), ALL);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.number, rules.stale.len()), (RULES, 0));
    assert_eq!(rules.readers, extract::versions());

    // once: the next run reads none of them
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.changed, done.embedded), (6, 0, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

#[test]
fn a_reader_of_another_number_has_its_files_read_again() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    directory(&dir);
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    // the index as a reader of workbooks before this one would have
    // left it, with another record of the file
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    let mut v: Json = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v["readers"]["xlsx"] = json!(0);
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
    // the lock of the writer is let go
    drop(w);

    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    // the files that the reader names are read and embedded again,
    // the document among them, since a package of either name may be
    // a workbook, and their records are there once
    assert_eq!((done.changed, done.unchanged, done.embedded), (2, 4, 3));
    assert_eq!(names(&dir), ALL);
    let (_, rules) = manifest(&dir);
    assert_eq!(rules.readers, extract::versions());

    // a manifest of the rules 3 that names no reader is one of the
    // rules 2, as an aildb that knows nothing of them writes it
    let mut v: Json = json!({"version": 1, "run": "0", "files": [], "rules": 3, "partial": []});
    assert_eq!(Rules::decode(v.to_string().as_bytes()).unwrap().number, 2);
    v["readers"] = json!({});
    assert_eq!(Rules::decode(v.to_string().as_bytes()).unwrap().number, 3);
    v["readers"] = json!({"pdf": "one"});
    assert!(Rules::decode(v.to_string().as_bytes()).is_err());
}
