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
use aildb::index::chunk::{Limits, cut, cut_with};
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
    assert_eq!((rules.readers["text"], rules.stale.len()), (4, 0));

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (4, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

/// The index of `dir` written again as an aildb whose reader of texts
/// had the number 2 made it: every text is cut at each blank line
/// that finds a chunk half full, whatever words the chunk has, and
/// the manifest names that reader. The records of a file that is no
/// text are kept. The index has one segment without data, of the
/// engine of the tests and no prefix.
fn as_of_texts_cut_at_every_blank_line(dir: &Path, limits: Limits) {
    as_of_texts_cut_so_by(dir, limits, 2);
}

/// The same with the number `reader` for the reader of texts in the
/// manifest: 3 is what a run of that number left that published the
/// list of its readers and ended before the batch of a text.
fn as_of_texts_cut_so_by(dir: &Path, limits: Limits, reader: u64) {
    use aildb::embed::{Embedder, Kind};
    let path = dir.join(".aildb");
    let (header, vectors, records, sections) = {
        let index = Index::open(&path).unwrap();
        let [s] = index.segments() else {
            panic!("the index has not one segment");
        };
        assert!(index.data(s).unwrap().is_none());
        let header = index.header();
        let width = header.dimension as usize * 4;
        let mut engine =
            aildb::embed::fake::Fake::new(&header.dimension.to_string(), false).unwrap();
        let read = index.records(s).unwrap();
        let mut vectors: Vec<u8> = Vec::new();
        let mut records: Vec<Record> = Vec::new();
        // the texts, each with what its records say it is in
        let mut texts: Vec<(String, Value)> = Vec::new();
        for i in 0..read.len() {
            let r = read.get(i).unwrap().to_owned();
            let Some(Value::Text(p)) = r.fields.get("path") else {
                panic!("a record has no path");
            };
            if r.fields.get("language") == Some(&Value::Text("pdf".into())) {
                vectors.extend_from_slice(&index.vectors(s)[i * width..(i + 1) * width]);
                records.push(r);
            } else if texts.iter().all(|(path, _)| path != p) {
                texts.push((p.clone(), r.fields["language"].clone()));
            }
        }
        let mut sections = index.root().sections.clone();
        let mut v: Json = serde_json::from_slice(&sections[MANIFEST]).unwrap();
        for (p, language) in texts {
            let text = std::fs::read_to_string(dir.join(&p)).unwrap();
            let chunks = cut_with(&text, limits, 0);
            for c in &chunks {
                let mut vector = engine.embed(&[&c.text], Kind::Document).unwrap().remove(0);
                aildb::search::score::normalize(&mut vector).unwrap();
                aildb::format::bytes::put_f32s(&mut vectors, &vector);
                records.push(
                    Record::new(format!("{p}:{}-{}", c.start, c.end))
                        .with("path", Value::Text(p.clone()))
                        .with("start", Value::Integer(c.start as i64))
                        .with("end", Value::Integer(c.end as i64))
                        .with("language", language.clone()),
                );
            }
            let files = v["files"].as_array_mut().unwrap();
            let entry = files.iter_mut().find(|f| f[0] == json!(p)).unwrap();
            entry[4] = json!(chunks.len());
        }
        v["readers"]["text"] = json!(reader);
        sections.insert(MANIFEST.to_string(), v.to_string().into_bytes());
        (header, vectors, records, sections)
    };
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
fn a_text_that_was_cut_at_a_blank_line_after_a_few_words_is_cut_again() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let limits = Limits {
        lines: 6,
        bytes: 400,
    };
    // a text that begins with two headings, which were a chunk
    let paragraph = "The shrink wrapper on line 2 stopped twice with a film break. The\n\
        roll was changed at 03:40 and the tension set back to 4.\n\n";
    let headed = format!("# Shift handover\n\n## Night shift\n\n{paragraph}{paragraph}");
    std::fs::write(dir.join("headed.md"), &headed).unwrap();
    // one whose chunks have their words at every blank line, and one
    // without a blank line
    std::fs::write(dir.join("same.md"), paragraph.repeat(4)).unwrap();
    std::fs::write(dir.join("plain.txt"), b"a zebra has stripes\n").unwrap();
    // two texts that are read in parts: one of paragraphs alone, and
    // one that has the headings at its beginning
    let many = paragraph.repeat((1 << 20) / paragraph.len() + 8);
    std::fs::write(dir.join("long-same.txt"), &many).unwrap();
    std::fs::write(dir.join("long-headed.txt"), format!("{headed}{many}")).unwrap();
    // and what is no text
    let pdf = common::pdf_file(&[&["The giraffe is tall."], &["A hammer drives a nail."]]);
    std::fs::write(dir.join("manual.pdf"), &pdf).unwrap();
    // a text that has the name of a PDF file and begins as one: it
    // is not read as a PDF file, and the reader of texts gives its
    // chunks, which were cut as those of any text
    let notes = format!("%PDF-notes\n\n## Night shift\n\n{paragraph}{paragraph}");
    std::fs::write(dir.join("notes.pdf"), &notes).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        store: Some(false),
        lines: Some(limits.lines),
        bytes: Some(limits.bytes),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let now = names(&dir);
    assert!(now.contains(&"headed.md:1-6".to_string()));
    let of = |all: &[String], path: &str| {
        all.iter()
            .filter(|n| n.starts_with(&format!("{path}:")))
            .count() as u64
    };

    // one segment, as the index of before is written from
    aildb::store::compact_as(&dir.join(".aildb"), Some(false)).unwrap();
    as_of_texts_cut_at_every_blank_line(&dir, limits);
    let before = names(&dir);
    assert!(before.contains(&"headed.md:1-4".to_string()));
    assert_ne!(of(&before, "headed.md"), of(&now, "headed.md"));
    assert!(before.contains(&"notes.pdf:1-4".to_string()));
    assert_ne!(of(&before, "notes.pdf"), of(&now, "notes.pdf"));
    assert_eq!(of(&before, "manual.pdf"), of(&now, "manual.pdf"));
    assert_ne!(of(&before, "long-headed.txt"), 0);
    let (_, rules) = manifest(&dir);
    assert_eq!(rules.readers["text"], 2);

    // the texts are read, the three that are cut otherwise are
    // embedded again, the one named as a PDF file among them, and
    // the others keep their records, as the PDF file does, which is
    // read and of which nothing is embedded: the records are those
    // of an index that is made now
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert!(!done.rebuilt);
    assert_eq!((done.changed, done.unchanged), (3, 4));
    assert_eq!(
        done.embedded,
        of(&now, "headed.md") + of(&now, "long-headed.txt") + of(&now, "notes.pdf")
    );
    assert_eq!(names(&dir), now);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["text"], rules.stale.len()), (4, 0));

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (7, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

/// A run that finds an index of older readers publishes the list as
/// of the readers of now with its first batch. A text that is then
/// another than the index has it, and whose batch is not published
/// since the engine fails, keeps its records of before; when its
/// bytes are again those the index has, nothing but the list says
/// that the records were cut by the reader of before. The list says
/// it: the text is read again, and the records are those of an
/// index that is made now.
#[test]
fn a_text_of_before_whose_batch_failed_is_cut_again_when_it_is_as_it_was() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let limits = Limits {
        lines: 4,
        bytes: 400,
    };
    let text = "Title\n\nBody\n";
    std::fs::write(dir.join("z.txt"), text).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        store: Some(false),
        lines: Some(limits.lines),
        bytes: Some(limits.bytes),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!(names(&dir), ["z.txt:1-3"]);
    as_of_texts_cut_at_every_blank_line(&dir, limits);
    assert_eq!(names(&dir), ["z.txt:1-2", "z.txt:3-3"]);

    // a text that fills the first batch, and the text of before as
    // one that the engine fails on, in the batch after it
    let lines = aildb::index::BATCH * limits.lines;
    std::fs::write(dir.join("a.txt"), "alpha\n".repeat(lines)).unwrap();
    std::fs::write(dir.join("z.txt"), "fail-embedding\n").unwrap();
    let failed = run(&dir, &Options::default(), &mut |_| {}).unwrap_err();
    assert_eq!(failed.status(), 7, "{failed}");
    let kept = names(&dir);
    assert_eq!(kept.len(), aildb::index::BATCH + 2);
    assert!(kept.contains(&"z.txt:1-2".to_string()));
    let (_, rules) = manifest(&dir);
    assert_eq!(rules.readers["text"], 4);
    assert!(rules.stale.contains("z.txt"));

    // the text as the index has it: it is read all the same, and
    // cut as a text is cut now
    std::fs::write(dir.join("z.txt"), text).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.unchanged, done.embedded), (1, 1, 1));
    let (_, rules) = manifest(&dir);
    assert_eq!(rules.stale.len(), 0);

    // the records of an index of the same files that is made now
    let other = top.path().join("other");
    std::fs::create_dir(&other).unwrap();
    for name in ["a.txt", "z.txt"] {
        std::fs::copy(dir.join(name), other.join(name)).unwrap();
    }
    run(&other, &options, &mut |_| {}).unwrap();
    assert_eq!(names(&dir), names(&other));
    assert!(names(&dir).contains(&"z.txt:1-3".to_string()));

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (2, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

/// An index whose list names the reader of texts by its number 3 may
/// have a text as the reader of the number 2 cut it, with nothing
/// that says it is to be read again: a run of the number 3 published
/// the list with its first batch and ended before the batch of that
/// text, and the text is as the index has it. A run reads the texts
/// of such an index for the two cuts: the one that is cut otherwise
/// is embedded again, the one whose two cuts are the same is not,
/// and the records are those of an index that is made now.
#[test]
fn a_text_of_an_index_of_the_reader_3_that_is_cut_as_before_is_cut_again() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let limits = Limits {
        lines: 4,
        bytes: 400,
    };
    std::fs::write(dir.join("z.txt"), "Title\n\nBody\n").unwrap();
    std::fs::write(dir.join("same.txt"), "a zebra has stripes\n").unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        store: Some(false),
        lines: Some(limits.lines),
        bytes: Some(limits.bytes),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let now = names(&dir);
    assert_eq!(now, ["same.txt:1-1", "z.txt:1-3"]);
    as_of_texts_cut_so_by(&dir, limits, 3);
    assert_eq!(names(&dir), ["same.txt:1-1", "z.txt:1-2", "z.txt:3-3"]);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["text"], rules.stale.len()), (3, 0));

    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert!(!done.rebuilt);
    assert_eq!((done.changed, done.unchanged, done.embedded), (1, 1, 1));
    assert_eq!(names(&dir), now);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["text"], rules.stale.len()), (4, 0));

    // the records of an index of the same files that is made now
    let other = top.path().join("other");
    std::fs::create_dir(&other).unwrap();
    for name in ["same.txt", "z.txt"] {
        std::fs::copy(dir.join(name), other.join(name)).unwrap();
    }
    run(&other, &options, &mut |_| {}).unwrap();
    assert_eq!(names(&dir), names(&other));

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (2, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

/// The index of `dir` written again as an aildb whose readers of
/// pictures had the number 1 made it: the manifest names them so,
/// and the record `name` has the vector that the engine gives of
/// `words`, as a picture that was given to the model otherwise than
/// it is now has another vector than the one of now. The index has
/// one segment without data and keeps the bytes of no file.
fn as_of_pictures_embedded_otherwise(dir: &Path, name: &str, words: &str) {
    as_of_other_readers(dir, name, words, |v| {
        v["readers"]["png"] = json!(1);
        v["readers"]["jpeg"] = json!(1);
    });
}

/// The index of `dir` written again with the vector that the engine
/// gives of `words` for the record `name`, and with its manifest as
/// `change` makes it. The index has one segment without data and
/// keeps the bytes of no file.
fn as_of_other_readers(dir: &Path, name: &str, words: &str, change: impl FnOnce(&mut Json)) {
    use aildb::embed::{Embedder, Kind};
    let path = dir.join(".aildb");
    let (header, vectors, records, sections) = {
        let index = Index::open(&path).unwrap();
        let [s] = index.segments() else {
            panic!("the index has not one segment");
        };
        assert!(index.data(s).unwrap().is_none());
        let header = index.header();
        let width = header.dimension as usize * 4;
        let mut engine =
            aildb::embed::fake::Fake::new(&header.dimension.to_string(), false).unwrap();
        let read = index.records(s).unwrap();
        let mut vectors: Vec<u8> = Vec::new();
        let mut records: Vec<Record> = Vec::new();
        let mut found = false;
        for i in 0..read.len() {
            let r = read.get(i).unwrap().to_owned();
            if r.name == name {
                let mut vector = engine.embed(&[words], Kind::Document).unwrap().remove(0);
                aildb::search::score::normalize(&mut vector).unwrap();
                aildb::format::bytes::put_f32s(&mut vectors, &vector);
                found = true;
            } else {
                vectors.extend_from_slice(&index.vectors(s)[i * width..(i + 1) * width]);
            }
            records.push(r);
        }
        assert!(found, "no record {name}");
        let mut sections = index.root().sections.clone();
        let mut v: Json = serde_json::from_slice(&sections[MANIFEST]).unwrap();
        change(&mut v);
        sections.insert(MANIFEST.to_string(), v.to_string().into_bytes());
        (header, vectors, records, sections)
    };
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

/// The score of the record `name` of the index of `dir` for the
/// words.
fn score(dir: &Path, words: &str, name: &str) -> f32 {
    use aildb::search::{Query, search};
    let mut texts = aildb::index::Texts::open(dir, &Default::default()).unwrap();
    let vector = texts.query(words).unwrap();
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let hits = search(
        &index,
        &Query {
            vector: &vector,
            limit: 10,
            filters: &[],
            integers: false,
            probes: None,
            recall: None,
            threads: 0,
        },
    )
    .unwrap();
    for hit in &hits {
        let s = &index.segments()[hit.segment];
        let records = index.records(s).unwrap();
        if records.get(hit.record as usize).unwrap().name == name {
            return hit.score;
        }
    }
    panic!("no record {name}");
}

/// The readers of pictures have a greater number than 1 since the
/// engine gives a model no picture of more tokens than were asked for: an index
/// of the number 1 has, of a picture that is given otherwise now,
/// the vector of before, and a file with the same bytes that is new
/// would have another. Every picture of such an index is embedded
/// again, once, so the two have the vector that an index made now
/// has of them, and the run after that one does nothing.
#[test]
fn a_picture_of_an_index_of_older_readers_of_pictures_is_embedded_again_once() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let wide = |words: &str| {
        let mut bytes = common::png_head(24000, 32);
        bytes.extend_from_slice(format!(" {words} ").as_bytes());
        bytes
    };
    let stripes = wide("red blue stripes");
    std::fs::write(dir.join("a.png"), &stripes).unwrap();
    let mut nail = common::jpeg_begun(1024, 768, 0xC0, 8);
    nail.extend_from_slice(b" hammer nail workshop ");
    std::fs::write(dir.join("nail.jpg"), &nail).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    // a picture that the engine does not read, which has no record
    let mut none = common::png_head(64, 48);
    none.extend_from_slice(b" unreadable-picture ");
    std::fs::write(dir.join("none.png"), &none).unwrap();
    let options = Options {
        model: Some("fake-images:32".into()),
        store: Some(false),
        ..Default::default()
    };
    let words = "red blue stripes";

    // what an index that is made now has of the picture and of a
    // file with its bytes
    let fresh = top.path().join("fresh");
    std::fs::create_dir(&fresh).unwrap();
    std::fs::write(fresh.join("a.png"), &stripes).unwrap();
    std::fs::write(fresh.join("b.png"), &stripes).unwrap();
    run(&fresh, &options, &mut |_| {}).unwrap();
    let now = score(&fresh, words, "a.png");
    assert_eq!(score(&fresh, words, "b.png"), now);

    run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!(score(&dir, words, "a.png"), now);
    aildb::store::compact_as(&dir.join(".aildb"), Some(false)).unwrap();
    as_of_pictures_embedded_otherwise(&dir, "a.png", "red blue stripes of before");
    let before = score(&dir, words, "a.png");
    assert_ne!(before, now);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["png"], rules.readers["jpeg"]), (1, 1));

    // the file with the same bytes, and the run of this aildb: the
    // three pictures of the index are read and the two that the
    // engine reads are embedded, with the new one; the text is as
    // it was
    std::fs::write(dir.join("b.png"), &stripes).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert!(!done.rebuilt);
    assert_eq!((done.added, done.changed, done.unchanged), (1, 3, 1));
    assert_eq!((done.embedded, done.records, done.skipped.len()), (3, 4, 1));
    assert_eq!(done.skipped[0].path, "none.png");
    assert_eq!(score(&dir, words, "a.png"), now);
    assert_eq!(score(&dir, words, "b.png"), now);
    assert_eq!(
        names(&dir),
        ["a.png", "b.png", "nail.jpg", "notes.txt:1-1"].map(String::from)
    );
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["png"], rules.readers["jpeg"]), (2, 4));
    assert_eq!(rules.stale.len(), 0);

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (5, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

/// In an index whose model embeds no image the pictures of older
/// readers are read again too, which asks the engine for nothing:
/// they are counted as they were.
#[test]
fn a_picture_of_older_readers_in_an_index_of_texts_asks_for_no_vector() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let mut picture = common::png_head(640, 480);
    picture.extend_from_slice(b" zebra stripes savanna ");
    std::fs::write(dir.join("zebra.png"), &picture).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        store: Some(false),
        ..Default::default()
    };
    let first = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((first.records, first.images_skipped), (1, 1));
    aildb::store::compact_as(&dir.join(".aildb"), Some(false)).unwrap();
    as_of_pictures_embedded_otherwise(&dir, "notes.txt:1-1", "a giraffe is tall\n");
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.unchanged, done.embedded), (1, 1, 0));
    assert_eq!((done.records, done.images_skipped), (1, 1));
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["png"], rules.stale.len()), (2, 0));
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (2, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}

/// The reader of JPEG has the number 3 since the engine makes no
/// points of a file that has no scan it can read. An index of the
/// number 2 may have the record of a file whose tables, after its
/// frame, say another length than they have: its vector is of points
/// that were not read, and the file is as the index has it, so no
/// run would look at it. Every file of JPEG of such an index is
/// tried again, once: that one has no record any longer and is
/// said, a picture that is one is embedded and found, and a picture
/// of PNG, whose reader has the number it had, is not read.
#[test]
fn a_file_of_jpeg_of_an_index_of_the_reader_2_is_tried_again_once() {
    let p = common::jpeg_parts();
    let short = common::jpeg_of(&[
        &p.application,
        &p.frame,
        &common::jpeg_shorter(&p.quantization, 1),
        &p.huffman,
        &p.scan,
    ]);
    tried_again(2, &short, "another length than its segment says");
}

/// The reader of JPEG has the number 4 since the engine makes no
/// points of a file that ends in its frame, of which the reader of
/// pictures reads the byte that is not there as 0 and gives the
/// points of no scan. An index of the number 3 may have the record
/// of such a file, which is tried again as the one above is.
#[test]
fn a_file_of_jpeg_of_an_index_of_the_reader_3_is_tried_again_once() {
    let mut cut = common::jpeg_head(64, 48, 0xC0, 8);
    cut.pop();
    tried_again(3, &cut, "it ends in its frame");
}

/// An index that a reader of JPEG of the number `reader` left with
/// the record of the file `none`, which is no picture for `reason`,
/// and the runs after it.
fn tried_again(reader: u64, none: &[u8], reason: &str) {
    let short = none;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let p = common::jpeg_parts();
    let whole = common::jpeg_of(&[
        &p.application,
        &p.frame,
        &p.quantization,
        &p.huffman,
        &p.scan,
    ]);
    assert!(aildb::embed::check::unread(short).is_some());
    // a picture with words, which the engine of the tests embeds
    let mut nail = common::jpeg_begun(1024, 768, 0xC0, 8);
    nail.extend_from_slice(b" hammer nail workshop ");
    std::fs::write(dir.join("nail.jpg"), &nail).unwrap();
    let mut zebra = common::png_head(640, 480);
    zebra.extend_from_slice(b" zebra stripes savanna ");
    std::fs::write(dir.join("zebra.png"), &zebra).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    // the file as a picture, of which the index has a record
    std::fs::write(dir.join("short.jpg"), &whole).unwrap();
    let options = Options {
        model: Some("fake-images:32".into()),
        store: Some(false),
        ..Default::default()
    };
    let first = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((first.records, first.skipped.len()), (4, 0));
    let now = score(&dir, "hammer nail workshop", "nail.jpg");
    aildb::store::compact_as(&dir.join(".aildb"), Some(false)).unwrap();

    // the file that is no picture, and the index as a reader of
    // that number left it: the record of
    // the file, and the entry of the bytes that the file has; the
    // other picture of JPEG with another vector than it has now
    std::fs::write(dir.join("short.jpg"), short).unwrap();
    let modified = aildb::index::tree::modified(&std::fs::metadata(dir.join("short.jpg")).unwrap());
    let sum = aildb::embed::file_sha256(&dir.join("short.jpg")).unwrap();
    as_of_other_readers(&dir, "nail.jpg", "the nail of before", |v| {
        v["readers"]["jpeg"] = json!(reader);
        let files = v["files"].as_array_mut().unwrap();
        let entry = files
            .iter_mut()
            .find(|f| f[0] == json!("short.jpg"))
            .unwrap();
        entry[2] = json!(modified.to_string());
        entry[3] = json!(sum);
    });
    assert_ne!(score(&dir, "hammer nail workshop", "nail.jpg"), now);
    assert!(names(&dir).contains(&"short.jpg".to_string()));
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["png"], rules.readers["jpeg"]), (2, reader));

    // the two files of JPEG are read: one is embedded, the other
    // has no record and is said. The picture of PNG and the text
    // are as the index has them
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert!(!done.rebuilt);
    assert_eq!((done.added, done.changed, done.unchanged), (0, 2, 2));
    assert_eq!((done.embedded, done.records, done.skipped.len()), (1, 3, 1));
    assert_eq!(done.skipped[0].path, "short.jpg");
    let said = &done.skipped[0].reason;
    assert!(said.contains(reason), "{said}");
    assert_eq!(
        names(&dir),
        ["nail.jpg", "notes.txt:1-1", "zebra.png"].map(String::from)
    );
    assert_eq!(score(&dir, "hammer nail workshop", "nail.jpg"), now);
    let (_, rules) = manifest(&dir);
    assert_eq!((rules.readers["png"], rules.readers["jpeg"]), (2, 4));
    assert_eq!(rules.stale.len(), 0);

    // and then every file is as the index has it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded, done.records), (4, 0, 3));
    assert_eq!(done.skipped.len(), 1);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
}
