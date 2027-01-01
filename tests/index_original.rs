//! The bytes of the files of an index, which it keeps beside their
//! records: one copy for a path, of the bytes its records were made
//! of, that leaves the index with them. The engine is the one of the
//! tests, so the file is compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::format::VERSION;
use aildb::index::{Options, run};
use aildb::store::{Index, Writer};
use common::{docx_file, docx_p, pdf_file, png_head, xlsx_file};

/// The originals of the index of `dir`, which `check` accepts, each
/// with its bytes.
fn originals(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    index
        .attachments()
        .keys()
        .map(|name| {
            (
                name.clone(),
                index
                    .attachment(name)
                    .unwrap()
                    .unwrap()
                    .bytes()
                    .unwrap()
                    .to_vec(),
            )
        })
        .collect()
}

fn paths(dir: &Path) -> Vec<String> {
    originals(dir).into_iter().map(|o| o.0).collect()
}

fn fake() -> Options {
    Options {
        model: Some("fake:8".into()),
        ..Default::default()
    }
}

fn again(dir: &Path) -> aildb::index::Summary {
    run(dir, &Options::default(), &mut |_| {}).unwrap()
}

#[test]
fn the_bytes_of_each_file_that_has_records_are_kept() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();
    // a text of many chunks, which has one original
    let text: String = (0..300)
        .map(|i| format!("line {i} of the text\n"))
        .collect();
    let pdf = pdf_file(&[&["The giraffe is tall."], &["A hammer drives a nail."]]);
    let workbook = xlsx_file(&[("S", &[(1, 0, "name"), (2, 0, "zebra")])]);
    let document = docx_file(&docx_p("a paragraph of the document"));
    put("a.txt", text.as_bytes());
    put("docs/b.pdf", &pdf);
    put("c.xlsx", &workbook);
    put("d.docx", &document);
    // what gives no record has no original: a picture, a file that
    // is no text, a blank one, and one that its reader cannot read
    put("e.png", &png_head(640, 480));
    put("f.bin", b"\0\x01\x02");
    put("g.txt", b"\n\n");
    put("h.docx", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0");

    let done = run(&dir, &fake(), &mut |_| {}).unwrap();
    assert!(done.records > 6, "{}", done.records);
    assert_eq!((done.files, done.originals), (8, 4));
    assert_eq!(
        originals(&dir),
        [
            ("a.txt".to_string(), text.clone().into_bytes()),
            ("c.xlsx".to_string(), workbook.clone()),
            ("d.docx".to_string(), document.clone()),
            ("docs/b.pdf".to_string(), pdf.clone()),
        ]
    );

    // a run that finds every file as it was writes nothing
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded, same.originals), (8, 0, 4));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);

    let index = Index::open(&dir.join(".aildb")).unwrap();
    let old: u64 = ["c.xlsx", "d.docx", "docs/b.pdf"]
        .map(|name| index.attachments()[name].stored)
        .iter()
        .sum();
    drop(index);

    // a file that changed has its new bytes in the place of the old,
    // one that went away has none, one that gives no record now has
    // none, and a new one has its own
    let other = xlsx_file(&[("S", &[(1, 0, "name"), (2, 0, "okapi")])]);
    put("c.xlsx", &other);
    std::fs::remove_file(dir.join("docs/b.pdf")).unwrap();
    put("d.docx", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0");
    put("new.md", b"# a new file\n");
    let done = again(&dir);
    assert_eq!((done.changed, done.removed, done.added), (2, 1, 1));
    assert_eq!(done.originals, 3);
    assert_eq!(
        originals(&dir),
        [
            ("a.txt".to_string(), text.clone().into_bytes()),
            ("c.xlsx".to_string(), other.clone()),
            ("new.md".to_string(), b"# a new file\n".to_vec()),
        ]
    );
    // the old bytes are in the file until it is written again
    let report = Index::open(&dir.join(".aildb")).unwrap().verify().unwrap();
    assert!(report.detached > old);

    // a file written again with the bytes it had keeps its original
    put("new.md", b"# a new file\n");
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let done = again(&dir);
    assert_eq!((done.changed, done.embedded, done.originals), (0, 0, 3));
    let after = std::fs::read(dir.join(".aildb")).unwrap();
    assert_eq!(&after[..bytes.len()], &bytes[..]);
    assert_eq!(paths(&dir), ["a.txt", "c.xlsx", "new.md"]);
}

#[test]
fn an_index_that_keeps_no_data_keeps_no_original() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.txt"), b"a hammer drives a nail\n").unwrap();
    let options = Options {
        store: Some(false),
        ..fake()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.records, done.originals), (2, 0));
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let report = index.verify().unwrap();
    assert_eq!((report.attachments, report.detached), (0, 0));
    assert!(
        index
            .segments()
            .iter()
            .all(|s| index.data(s).unwrap().is_none())
    );
    // and no byte of a file is in it
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    assert!(!bytes.windows(5).any(|w| w == b"zebra"));
    drop(index);
    // the next run reads no file for an original
    let same = again(&dir);
    assert_eq!((same.unchanged, same.originals), (2, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);

    // made anew to keep them, it has both, and made anew once more
    // it has neither
    let options = Options {
        store: Some(true),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert!(done.rebuilt);
    assert_eq!(done.originals, 2);
    assert_eq!(paths(&dir), ["a.txt", "b.txt"]);
    let options = Options {
        store: Some(false),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert!(done.rebuilt);
    assert_eq!(done.originals, 0);
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    assert!(!bytes.windows(5).any(|w| w == b"zebra"));
}

#[test]
fn an_index_without_originals_gets_them_and_embeds_nothing() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = pdf_file(&[&["The giraffe is tall."]]);
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.pdf"), &pdf).unwrap();
    std::fs::write(dir.join("c.txt"), b"a hammer drives a nail\n").unwrap();
    std::fs::write(dir.join("blank.txt"), b"\n").unwrap();
    let done = run(&dir, &fake(), &mut |_| {}).unwrap();
    assert_eq!((done.records, done.originals), (3, 3));
    // the index as an aildb before 0.4.0 left it: its records, and
    // the bytes of no file
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    for name in ["a.txt", "b.pdf", "c.txt"] {
        assert!(w.detach(name));
    }
    w.publish().unwrap();
    drop(w);
    aildb::store::compact(&path).unwrap();
    assert!(paths(&dir).is_empty());
    // one of the files was written since, with other bytes, and one
    // went away
    std::fs::write(dir.join("c.txt"), b"a hammer drives a screw\n").unwrap();
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();

    let done = again(&dir);
    // the files whose bytes are those the index has the sum of are
    // not embedded again
    assert_eq!((done.unchanged, done.changed, done.embedded), (3, 1, 1));
    assert_eq!((done.records, done.originals), (3, 3));
    assert_eq!(
        originals(&dir),
        [
            ("a.txt".to_string(), b"a zebra has stripes\n".to_vec()),
            ("b.pdf".to_string(), pdf),
            ("c.txt".to_string(), b"a hammer drives a screw\n".to_vec()),
        ]
    );
    // and the next run reads none
    let bytes = std::fs::read(&path).unwrap();
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded), (4, 0));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn originals_that_the_index_keeps_no_longer_are_compacted_away() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    // a text, and a document of one paragraph whose package has a
    // part of many bytes that are not packed to fewer: its original
    // is most of the index
    let mut noise = Vec::new();
    let mut n = 1u32;
    for _ in 0..20000 {
        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
        noise.push((n >> 24) as u8);
    }
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{}</w:body></w:document>"#,
        docx_p("a paragraph of the document")
    );
    let long = common::zip_file(&[
        ("word/document.xml", document.as_bytes()),
        ("word/media/noise.bin", &noise),
    ]);
    assert!(long.len() > 20000);
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.docx"), &long).unwrap();
    let done = run(&dir, &fake(), &mut |_| {}).unwrap();
    assert_eq!(
        (done.records, done.originals, done.compacted),
        (2, 2, false)
    );
    assert!(done.bytes > long.len() as u64);
    // the document is written with few bytes: more than half of the
    // file is the original it had
    let short = docx_file(&docx_p("short now"));
    std::fs::write(dir.join("b.docx"), &short).unwrap();
    let done = again(&dir);
    assert_eq!((done.changed, done.compacted, done.originals), (1, true, 2));
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let report = index.verify().unwrap();
    assert_eq!((report.attachments, report.detached), (2, 0));
    assert_eq!(done.bytes, report.bytes);
    assert!(report.bytes < long.len() as u64);
    assert_eq!(
        index
            .attachment("b.docx")
            .unwrap()
            .unwrap()
            .bytes()
            .unwrap(),
        &short[..]
    );
}

#[test]
fn a_file_that_is_written_while_a_run_reads_it_has_no_original_of_other_bytes() {
    for other in [
        &b"other bytes, and more of them\n"[..],
        b"a zebra has spots..\n",
    ] {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"a hammer drives a nail\n").unwrap();
        std::fs::write(dir.join("b.txt"), b"a zebra has stripes\n").unwrap();
        // the file is written when its chunk is embedded, before the
        // run keeps its bytes
        let mut written = false;
        let done = run(&dir, &fake(), &mut |p| {
            if p.embedded > 0 && !written {
                std::fs::write(dir.join("b.txt"), other).unwrap();
                written = true;
            }
        })
        .unwrap();
        assert!(written);
        // the records are of the bytes that were read, and the index
        // keeps no bytes that they are not of
        assert_eq!((done.records, done.originals), (2, 1));
        assert_eq!(paths(&dir), ["a.txt"]);
        // the next run reads the file, and keeps what it reads
        let done = again(&dir);
        assert_eq!((done.changed, done.embedded, done.originals), (1, 1, 2));
        assert_eq!(
            originals(&dir),
            [
                ("a.txt".to_string(), b"a hammer drives a nail\n".to_vec()),
                ("b.txt".to_string(), other.to_vec()),
            ]
        );
    }
}

#[test]
fn a_file_that_is_read_in_parts_has_its_original() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::new();
    for i in 0..9000 {
        text.push_str(&format!("line {i} {}\n\n", "word ".repeat(100)));
    }
    assert!(text.len() > 4 << 20);
    std::fs::write(dir.join("long.txt"), &text).unwrap();
    let done = run(&dir, &fake(), &mut |_| {}).unwrap();
    assert!(done.records > 1000);
    assert_eq!(done.originals, 1);
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let kept = index.attachment("long.txt").unwrap().unwrap();
    assert!(*kept.bytes().unwrap() == *text.as_bytes());
}

#[test]
fn an_index_that_names_originals_it_has_not_gets_them_again() {
    use aildb::format::attachment;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.txt"), b"a hammer drives a nail\n").unwrap();
    // of version 1, the only one that such an aildb writes
    for store in [false, true] {
        let options = Options {
            store: Some(store),
            ..fake()
        };
        run(&dir, &options, &mut |_| {}).unwrap();
    }
    // the index as a compaction by an aildb before 0.4.0 leaves it:
    // the section that names the originals as it was, and their
    // blocks elsewhere or nowhere. A root is written with the codec
    // that names each 8 bytes further
    let path = dir.join(".aildb");
    let (mut root, mut all) = {
        let index = Index::open(&path).unwrap();
        (index.root().clone(), index.attachments().clone())
    };
    for a in all.values_mut() {
        a.offset += 8;
    }
    root.sequence += 1;
    root.sections.insert(
        attachment::SECTION.to_string(),
        attachment::encode(VERSION, &all),
    );
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(&root.block());
    std::fs::write(&path, bytes).unwrap();
    let index = Index::open(&path).unwrap();
    assert_eq!(index.header().version, VERSION);
    assert!(index.verify().is_err());
    assert!(matches!(
        aildb::index::original(&index, "b.txt").unwrap(),
        aildb::index::Original::NotKept(aildb::index::NotKept::NotYet)
    ));
    drop(index);

    // a run reads the files, embeds none, and keeps their bytes
    let done = again(&dir);
    assert_eq!((done.unchanged, done.embedded, done.originals), (2, 0, 2));
    assert_eq!(
        originals(&dir),
        [
            ("a.txt".to_string(), b"a zebra has stripes\n".to_vec()),
            ("b.txt".to_string(), b"a hammer drives a nail\n".to_vec()),
        ]
    );
}

#[test]
fn originals_that_another_version_left_of_other_bytes_are_kept_again() {
    use aildb::index::state::MANIFEST;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.txt"), b"a hammer drives a nail\n").unwrap();
    run(&dir, &fake(), &mut |_| {}).unwrap();
    std::fs::write(dir.join("b.txt"), b"a hammer drives a screw\n").unwrap();
    assert_eq!(again(&dir).changed, 1);
    // the index as a run of aildb 0.3.2 leaves it that found b.txt
    // changed: the records and the list are of the new bytes, the
    // list is of the rules 2 and names no reader, and the section of
    // the originals is as that run found it, with the old bytes
    let path = dir.join(".aildb");
    let mut w = Writer::append(&path).unwrap();
    let old = b"a hammer drives a nail\n";
    w.attach("b.txt", old.len() as u64, &mut &old[..]).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    v.as_object_mut().unwrap().remove("readers");
    v["rules"] = serde_json::json!(2);
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
    drop(w);
    assert_eq!(originals(&dir)[1].1, old);

    let done = again(&dir);
    assert_eq!((done.unchanged, done.embedded, done.originals), (2, 0, 2));
    assert_eq!(
        originals(&dir),
        [
            ("a.txt".to_string(), b"a zebra has stripes\n".to_vec()),
            ("b.txt".to_string(), b"a hammer drives a screw\n".to_vec()),
        ]
    );
    // and once: the next run reads no file
    let bytes = std::fs::read(&path).unwrap();
    again(&dir);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

/// The index of `dir` as a run of aildb 0.3.2 leaves it that found
/// the file `path` gone or, with `blank`, written with the bytes it
/// has now, which give no chunk: the records of the file are taken
/// out, the list has the file no longer, or has it without a chunk,
/// is of the rules 2 and names no reader, and the section of the
/// originals is as that run found it.
fn as_a_run_of_0_3_2_leaves(dir: &Path, path: &str, blank: bool) {
    use aildb::format::record::Value;
    use aildb::index::state::MANIFEST;
    use aildb::index::tree;
    let file = dir.join(".aildb");
    let mut places = Vec::new();
    {
        let index = Index::open(&file).unwrap();
        for (n, s) in index.segments().iter().enumerate() {
            let records = index.records(s).unwrap();
            for i in 0..records.len() {
                let record = records.get(i).unwrap().to_owned();
                if record.fields.get("path") == Some(&Value::Text(path.into()))
                    && !s.is_removed(i as u64)
                {
                    places.push((n, i as u64));
                }
            }
        }
    }
    assert!(!places.is_empty());
    let mut w = Writer::append(&file).unwrap();
    for (segment, record) in places {
        w.remove(segment, record, 1).unwrap();
    }
    let mut v: serde_json::Value = serde_json::from_slice(&w.sections()[MANIFEST]).unwrap();
    let files = v["files"].as_array_mut().unwrap();
    files.retain(|f| f[0] != path);
    if blank {
        let meta = std::fs::metadata(dir.join(path)).unwrap();
        files.push(serde_json::json!([
            path,
            meta.len(),
            tree::modified(&meta).to_string(),
            aildb::embed::file_sha256(&dir.join(path)).unwrap(),
            0
        ]));
        files.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
    }
    let o = v.as_object_mut().unwrap();
    o.remove("readers");
    o.remove("skipped");
    o.remove("pictures");
    v["rules"] = serde_json::json!(2);
    w.sections()
        .insert(MANIFEST.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
}

#[test]
fn an_original_that_another_version_left_of_a_file_without_records_is_kept_no_longer() {
    // a file that went away, and one that was written with bytes
    // that give no chunk
    for blank in [false, true] {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"unique word pelican\n").unwrap();
        std::fs::write(dir.join("b.txt"), b"a zebra has stripes\n").unwrap();
        std::fs::write(dir.join("c.txt"), b"a hammer drives a nail\n").unwrap();
        let done = run(&dir, &fake(), &mut |_| {}).unwrap();
        assert_eq!((done.records, done.originals), (3, 3));
        match blank {
            true => std::fs::write(dir.join("a.txt"), b"").unwrap(),
            false => std::fs::remove_file(dir.join("a.txt")).unwrap(),
        }
        as_a_run_of_0_3_2_leaves(&dir, "a.txt", blank);
        // the root still names the bytes that the file had
        assert_eq!(paths(&dir), ["a.txt", "b.txt", "c.txt"]);

        let left = [
            ("b.txt".to_string(), b"a zebra has stripes\n".to_vec()),
            ("c.txt".to_string(), b"a hammer drives a nail\n".to_vec()),
        ];
        let done = again(&dir);
        assert_eq!((done.removed, done.embedded), (0, 0), "{blank}");
        assert_eq!(
            (done.files, done.records, done.originals),
            (2 + u64::from(blank), 2, 2),
            "{blank}"
        );
        assert_eq!(originals(&dir), left, "{blank}");
        // and the file written again has them nowhere
        let path = dir.join(".aildb");
        aildb::store::compact(&path).unwrap();
        let report = Index::open(&path).unwrap().verify().unwrap();
        assert_eq!(
            (report.records, report.attachments, report.detached),
            (2, 2, 0),
            "{blank}"
        );
        assert_eq!(originals(&dir), left, "{blank}");
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.windows(7).any(|w| w == b"pelican"), "{blank}");
        assert!(bytes.windows(5).any(|w| w == b"zebra"));
        // the next run writes nothing
        let same = again(&dir);
        assert_eq!((same.embedded, same.originals), (0, 2));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);

        // bytes under a name that the list of this version has not
        // leave the index as well, in a run that reads no file
        let mut w = Writer::append(&path).unwrap();
        w.attach("gone.txt", 8, &mut &b"an okapi"[..]).unwrap();
        w.publish().unwrap();
        drop(w);
        assert_eq!(paths(&dir).len(), 3);
        let done = again(&dir);
        assert_eq!((done.embedded, done.originals), (0, 2));
        assert_eq!(originals(&dir), left, "{blank}");
    }
}
