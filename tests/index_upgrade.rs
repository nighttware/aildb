//! An index that aildb 0.3.0 made, refreshed: the files it passed
//! over for their length are read, and a PDF file is read again by
//! its pages, whatever the length, the time and the sum of its entry
//! say. The manifest of that version is written by the test. The
//! engine is the one of the tests, so the file is compiled with the
//! feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::format::record::{Record, Value};
use aildb::index::chunk::{Limits, cut};
use aildb::index::source::{self, Place};
use aildb::index::state::{MANIFEST, Manifest, Rules};
use aildb::index::{Options, run, tree};
use aildb::store::{Index, NewSegment, Writer};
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

/// The manifest of the index of `dir`, and what it says of its rules.
fn manifest(dir: &Path) -> (Manifest, Rules) {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let bytes = &index.root().sections[MANIFEST];
    (
        Manifest::decode(bytes).unwrap(),
        Rules::decode(bytes).unwrap(),
    )
}

/// The manifest of the index of `dir` written again as `change` makes
/// it, without the keys that aildb 0.3.0 did not write.
fn as_of_0_3_0(dir: &Path, change: impl FnOnce(&mut Json)) {
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    let mut v: Json = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    let o = v.as_object_mut().unwrap();
    o.remove("rules");
    o.remove("stale");
    o.remove("partial");
    o.remove("readers");
    change(&mut v);
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
}

#[test]
fn what_another_version_passed_over_or_read_otherwise_is_read_again() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let pdf = common::pdf_file(&[&["The giraffe is tall."], &["A hammer drives a nail."]]);
    std::fs::write(dir.join("doc.pdf"), &pdf).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!(names(&dir), ["a.txt:1-1", "doc.pdf:1-1", "doc.pdf:2-2"]);

    // a text of more than 1 MiB, which that version listed with its
    // length and its time, no sum and no chunk
    let mut long = String::new();
    while long.len() < 1_380_000 {
        long.push_str(&format!("{}\n\n", "word ".repeat(100)));
    }
    std::fs::write(dir.join("long.txt"), &long).unwrap();
    let meta = std::fs::metadata(dir.join("long.txt")).unwrap();
    let modified = tree::modified(&meta);
    as_of_0_3_0(&dir, |v| {
        v["files"].as_array_mut().unwrap().push(json!([
            "long.txt",
            meta.len(),
            modified.to_string(),
            "",
            0
        ]));
        // a run that began after the file was written
        v["run"] = json!((modified + 1_000_000_000).to_string());
    });
    let (before, rules) = manifest(&dir);
    assert_eq!((rules.number, before.files.len()), (0, 3));

    let chunks = cut(&long, Limits::default()).len() as u64;
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    // the PDF file is read again though its bytes are the same, since
    // its pages are read otherwise, and its records are not twice
    assert_eq!((done.changed, done.unchanged, done.passed_over), (2, 1, 0));
    assert_eq!(done.records, 3 + chunks);
    assert_eq!(done.embedded, 2 + chunks);
    let got = names(&dir);
    assert_eq!(got.len() as u64, 3 + chunks);
    assert_eq!(got.iter().filter(|n| n.starts_with("doc.pdf")).count(), 2);
    let (after, rules) = manifest(&dir);
    assert_eq!((rules.number, rules.stale.len()), (3, 0));
    assert_eq!(after.files["long.txt"].chunks, chunks);

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (3, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

#[test]
fn a_run_that_is_ended_leaves_the_rest_to_be_read_again() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    for name in ["a.pdf", "b.pdf"] {
        let pdf = common::pdf_file(&[&[name]]);
        std::fs::write(dir.join(name), &pdf).unwrap();
    }
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let mut long = String::new();
    while long.len() < 1_380_000 {
        long.push_str(&format!("{}\n\n", "word ".repeat(100)));
    }
    std::fs::write(dir.join("long.txt"), &long).unwrap();
    let meta = std::fs::metadata(dir.join("long.txt")).unwrap();
    let modified = tree::modified(&meta);
    as_of_0_3_0(&dir, |v| {
        v["files"].as_array_mut().unwrap().push(json!([
            "long.txt",
            meta.len(),
            modified.to_string(),
            "",
            0
        ]));
        v["run"] = json!((modified + 1_000_000_000).to_string());
    });

    // ended when the two PDF files are published and the text is not:
    // the manifest says that it is still to be read
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopping = Options {
        stop: Some(stop.clone()),
        ..Default::default()
    };
    let done = run(&dir, &stopping, &mut |p| {
        if p.files_done == 2 {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(done.stopped);
    assert_eq!(done.records, 2);
    let (_, left) = manifest(&dir);
    assert_eq!(left.number, 3);
    assert_eq!(left.stale.iter().collect::<Vec<_>>(), ["long.txt"]);

    let chunks = cut(&long, Limits::default()).len() as u64;
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.unchanged), (1, 2));
    assert_eq!((done.embedded, done.records), (chunks, 2 + chunks));
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (3, 0));
}

/// The manifest of the index of `dir` written again as aildb 0.3.1
/// wrote one, which names the rules 1 and nothing of the pages of a
/// PDF file that were not read; or, with `number`, as that version
/// writes the manifest of a later one, whose number it keeps.
fn as_of_0_3_1(dir: &Path, number: u64) {
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    let mut v: Json = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v["rules"] = json!(number);
    let o = v.as_object_mut().unwrap();
    o.remove("partial");
    o.remove("readers");
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
}

#[test]
fn an_index_of_0_3_1_is_read_for_the_pages_it_has_not() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let whole = common::pdf_file(&[&["The giraffe is tall."], &["A hammer drives a nail."]]);
    std::fs::write(dir.join("whole.pdf"), &whole).unwrap();
    let holed =
        common::pdf_without_page(common::pdf_file(&[&["first"], &["second"], &["third"]]), 2);
    std::fs::write(dir.join("holed.pdf"), &holed).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let records = names(&dir);
    assert_eq!(records.len(), 5);

    // by the number it wrote, and by the number of this version, which
    // it keeps when it writes a manifest that it found
    for number in [1, 2] {
        as_of_0_3_1(&dir, number);
        let (_, rules) = manifest(&dir);
        assert_eq!((rules.number, rules.partial.len()), (1, 0));
        let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
        // the files are read and none is embedded again: their bytes
        // are those the index has, and so are its records
        assert_eq!((done.changed, done.unchanged, done.embedded), (0, 3, 0));
        assert_eq!(done.partial.len(), 1);
        assert_eq!(
            (done.partial[0].path.as_str(), &done.partial[0].pages[..]),
            ("holed.pdf", &[2][..])
        );
        assert_eq!(names(&dir), records);
        let (_, rules) = manifest(&dir);
        assert_eq!(rules.number, 3);
        assert_eq!(rules.partial["holed.pdf"], [2]);

        // and then nothing is written
        let bytes = std::fs::read(dir.join(".aildb")).unwrap();
        let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
        assert_eq!((done.unchanged, done.embedded), (3, 0));
        assert_eq!(done.partial.len(), 1);
        assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
    }
}

/// The manifest of the index of `dir` written again as aildb 0.3.2
/// wrote one, the rules 2 with the pages that were not read and
/// neither the readers nor the files that could not be read; or, with
/// `number` 1, as aildb 0.3.1 did, without those pages too.
fn as_of_before_the_readers(dir: &Path, number: u64) {
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    let mut v: Json = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v["rules"] = json!(number);
    let o = v.as_object_mut().unwrap();
    o.remove("readers");
    o.remove("skipped");
    if number < 2 {
        o.remove("partial");
    }
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
}

#[test]
fn a_pdf_file_without_records_is_read_again_for_why_it_has_none() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let read = common::pdf_file(&[&["The giraffe is tall."]]);
    std::fs::write(dir.join("read.pdf"), &read).unwrap();
    // a page that is read and has no text
    std::fs::write(dir.join("blank.pdf"), common::pdf_file(&[&[]])).unwrap();
    // a page without text and one that cannot be read
    let holed = common::pdf_without_page(common::pdf_file(&[&[], &["second"]]), 2);
    std::fs::write(dir.join("holed.pdf"), &holed).unwrap();
    // a file that cannot be read as one, and one that has the name
    // alone
    std::fs::write(dir.join("broken.pdf"), b"%PDF-1.4\n\0\x01\x02 and no more").unwrap();
    std::fs::write(dir.join("named.pdf"), b"\0\x01\x02 no PDF file").unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let fresh = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!(fresh.records, 2);
    let paths: Vec<&str> = fresh.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["broken.pdf", "named.pdf"]);
    assert_eq!(fresh.partial.len(), 1);
    assert_eq!(
        (fresh.partial[0].path.as_str(), &fresh.partial[0].pages[..]),
        ("holed.pdf", &[2][..])
    );
    let (files, rules) = manifest(&dir);
    let records = names(&dir);

    // by the rules of aildb 0.3.2, and by those of 0.3.1
    for number in [2, 1] {
        as_of_before_the_readers(&dir, number);
        let (_, old) = manifest(&dir);
        assert_eq!((old.number, old.skipped.len()), (number, 0));
        let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
        // the four that have no record are read again, and nothing
        // is embedded: the file that has records keeps them
        assert_eq!((done.changed, done.unchanged, done.embedded), (4, 2, 0));
        assert_eq!(done.passed_over, 4);
        assert_eq!(done.skipped, fresh.skipped);
        assert_eq!(done.partial, fresh.partial);
        assert_eq!(names(&dir), records);
        // the index says what one that is made now says
        let (after, upgraded) = manifest(&dir);
        assert_eq!(upgraded, rules);
        assert_eq!(after.files, files.files);

        // and then nothing is read and nothing is written
        let bytes = std::fs::read(dir.join(".aildb")).unwrap();
        let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
        assert_eq!((done.changed, done.unchanged, done.embedded), (0, 6, 0));
        assert_eq!(done.skipped, fresh.skipped);
        assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
    }
}

/// The file of each record of the index of `dir` that has a source,
/// with the format and the place the source says.
fn sources(dir: &Path) -> Vec<(String, &'static str, Place)> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                let said = source::of(&records.get(i).unwrap()).unwrap();
                out.push((said.path, said.format, said.place));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The index of `dir` written again as an aildb whose reader of texts
/// had the number 1 made it: a text that has the name of a PDF file
/// is said as `pdf` by its records, and the manifest names no reader
/// of texts. The index has one segment without data.
fn as_of_texts_said_as_pdf(dir: &Path, texts: &[&str]) {
    let path = dir.join(".aildb");
    let (header, vectors, records, mut sections) = {
        let index = Index::open(&path).unwrap();
        let [s] = index.segments() else {
            panic!("the index has not one segment");
        };
        assert!(index.data(s).unwrap().is_none());
        let read = index.records(s).unwrap();
        let mut records: Vec<Record> = Vec::new();
        for i in 0..read.len() {
            let mut r = read.get(i).unwrap().to_owned();
            if let Some(Value::Text(p)) = r.fields.get("path")
                && texts.contains(&p.as_str())
            {
                r.fields
                    .insert("language".into(), Value::Text("pdf".into()));
            }
            records.push(r);
        }
        (
            index.header(),
            index.vectors(s).to_vec(),
            records,
            index.root().sections.clone(),
        )
    };
    let mut v: Json = serde_json::from_slice(&sections[MANIFEST]).unwrap();
    v["readers"].as_object_mut().unwrap().remove("text");
    sections.insert(MANIFEST.to_string(), v.to_string().into_bytes());
    let mut w = Writer::create(&path, header).unwrap();
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &records,
        data: None,
        integers: false,
        groups: None,
    })
    .unwrap();
    *w.sections() = sections;
    w.publish().unwrap();
}

#[test]
fn a_text_that_was_said_as_a_pdf_file_is_read_again_as_a_text() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("notes.pdf"), b"first text\nsecond zebra\n").unwrap();
    std::fs::write(dir.join("one.pdf"), b"a lonely giraffe\n").unwrap();
    let pdf = common::pdf_file(&[&["The giraffe is tall."], &["A hammer drives a nail."]]);
    std::fs::write(dir.join("manual.pdf"), &pdf).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        store: Some(false),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let lines = |start, end| Place::Lines { start, end };
    let now = [
        ("a.txt".to_string(), "text", lines(1, 1)),
        ("manual.pdf".to_string(), "pdf", Place::Page(1)),
        ("manual.pdf".to_string(), "pdf", Place::Page(2)),
        ("notes.pdf".to_string(), "text", lines(1, 2)),
        ("one.pdf".to_string(), "text", lines(1, 1)),
    ];
    assert_eq!(sources(&dir), now);

    as_of_texts_said_as_pdf(&dir, &["notes.pdf", "one.pdf"]);
    let (_, rules) = manifest(&dir);
    assert!(!rules.readers.contains_key("text"));
    // a record of several lines is of a text whatever it says; one
    // of a single line is as that of a page until the file is read
    let before = sources(&dir);
    assert_eq!(before[3], now[3]);
    assert_eq!(before[4], ("one.pdf".to_string(), "pdf", Place::Page(1)));

    // the files named as a PDF file are read, the two texts are
    // embedded again, and the PDF file keeps its records
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.unchanged, done.embedded), (2, 2, 2));
    assert_eq!((done.files, done.records), (4, 5));
    assert_eq!(sources(&dir), now);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["text"], rules.stale.len()), (2, 0));

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (4, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}
