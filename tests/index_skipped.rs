//! The files of a format that has a reader of which the reader can
//! read nothing: a run says each with why, goes on with the other
//! files, and says them for as long as the index has them so. The
//! engine is the one of the tests, so the file is compiled with the
//! feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::index::chunk::{Limits, MAX_FILE};
use aildb::index::extract::{self, MAX_PACKAGE, MAX_PICTURE};
use aildb::index::{Options, Skipped, run, skipped};
use aildb::store::Index;
use common::{docx_file, docx_p, jpeg_head, png_head, xlsx_file, zip_file};

fn said(dir: &Path) -> Vec<Skipped> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    skipped(&index.root().sections).unwrap()
}

/// The reasons of a run, each with its path.
fn reasons(all: &[Skipped]) -> Vec<(&str, &str)> {
    all.iter()
        .map(|s| (s.path.as_str(), s.reason.as_str()))
        .collect()
}

/// What a file of Office begins with that is encrypted, or older.
const COMPOUND: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0\0\0";

/// A file of `bytes` bytes that begins with `first` and has nothing
/// written after it, so that it takes no room.
fn long(at: &Path, first: &[u8], bytes: u64) {
    use std::io::Write;
    let mut f = std::fs::File::create(at).unwrap();
    f.write_all(first).unwrap();
    f.set_len(bytes).unwrap();
}

#[test]
fn a_run_says_what_it_could_not_read_and_goes_on() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join(name), bytes).unwrap();
    put("a.txt", b"a zebra has stripes\n");
    put(
        "good.xlsx",
        &xlsx_file(&[("S", &[(1, 0, "a"), (2, 0, "b")])]),
    );
    put("good.docx", &docx_file(&docx_p("a paragraph")));
    put("good.png", &png_head(640, 480));
    // corrupt: the part of a workbook and of a document that is none,
    // and a package that is cut
    put(
        "broken.xlsx",
        &zip_file(&[("xl/workbook.xml", b"<workbook><sheets><sheet")]),
    );
    put(
        "broken.docx",
        &zip_file(&[("word/document.xml", b"<w:document><w:body><w:p>")]),
    );
    let whole = xlsx_file(&[("S", &[(1, 0, "a")])]);
    put("cut.xlsx", &whole[..whole.len() / 2]);
    // encrypted, or of the older format
    put("secret.docx", COMPOUND);
    // a package of another kind
    put("other.xlsx", &zip_file(&[("a.txt", b"a")]));
    // pictures: one that ends, one of too many points, one of a kind
    // that is not read, and one that has the name alone
    put("short.png", b"\x89PNG\r\n\x1a\n\0\0");
    put("huge.png", &png_head(70000, 70000));
    put("lossless.jpg", &jpeg_head(8, 8, 0xC3, 8));
    put("named.jpg", b"\0\x01\x02 no picture");
    // too large to be read at all
    long(&dir.join("long.xlsx"), b"PK\x03\x04", MAX_PACKAGE + 1);
    long(&dir.join("long.png"), &png_head(8, 8), MAX_PICTURE + 1);
    // what is no text and has the name of no format is passed over,
    // and not said
    put("data.bin", b"\0\x01\x02");

    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    // the files that can be read have their records
    assert_eq!((done.files, done.records), (16, 3));
    // the picture that is read, the eleven that are not, and the file
    // of no format
    assert_eq!(done.passed_over, 13);
    let package = format!(
        "it has {} bytes, and a package of Word or of Excel of at most {MAX_PACKAGE} is read",
        MAX_PACKAGE + 1
    );
    let picture = format!(
        "it has {} bytes, and a file of png of at most {MAX_PICTURE} is read",
        MAX_PICTURE + 1
    );
    let got = reasons(&done.skipped);
    let paths: Vec<&str> = got.iter().map(|g| g.0).collect();
    assert_eq!(
        paths,
        [
            "broken.docx",
            "broken.xlsx",
            "cut.xlsx",
            "huge.png",
            "long.png",
            "long.xlsx",
            "lossless.jpg",
            "named.jpg",
            "other.xlsx",
            "secret.docx",
            "short.png"
        ]
    );
    let why = |path: &str| got.iter().find(|g| g.0 == path).unwrap().1;
    assert_eq!(
        why("broken.docx"),
        "it cannot be read as a document of Word"
    );
    assert_eq!(
        why("broken.xlsx"),
        "it cannot be read as a workbook of Excel"
    );
    assert_eq!(
        why("cut.xlsx"),
        "it begins as a ZIP package and cannot be opened as one"
    );
    assert!(why("huge.png").contains("70000 by 70000 points"));
    assert_eq!(why("long.png"), picture);
    assert_eq!(why("long.xlsx"), package);
    assert!(why("lossless.jpg").contains("a frame of the kind 0xc3"));
    assert_eq!(
        why("named.jpg"),
        "it has the name of a file of jpeg and does not begin as one"
    );
    assert_eq!(
        why("other.xlsx"),
        "it is a ZIP package that is neither a workbook nor a document"
    );
    assert_eq!(
        why("secret.docx"),
        "it is encrypted with a password, or of the format of Office before 2007"
    );
    assert!(why("short.png").contains("ends before"));
    // the index says them
    assert_eq!(said(&dir), done.skipped);

    // a run that reads no file says them still, and writes nothing
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let again = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((again.unchanged, again.embedded), (16, 0));
    assert_eq!(again.skipped, done.skipped);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);

    // a file that is written as one that is read is said no more, and
    // neither is one that went away
    put("broken.xlsx", &xlsx_file(&[("S", &[(1, 0, "mended")])]));
    put("secret.docx", &docx_file(&docx_p("open now")));
    std::fs::remove_file(dir.join("long.xlsx")).unwrap();
    std::fs::remove_file(dir.join("huge.png")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.removed, done.records), (2, 2, 5));
    let paths: Vec<&str> = done.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "broken.docx",
            "cut.xlsx",
            "long.png",
            "lossless.jpg",
            "named.jpg",
            "other.xlsx",
            "short.png"
        ]
    );
    assert_eq!(said(&dir), done.skipped);

    // an index that is made anew for another model says them again
    let options = Options {
        model: Some("fake:16".into()),
        ..Default::default()
    };
    let anew = run(&dir, &options, &mut |_| {}).unwrap();
    assert!(anew.rebuilt);
    assert_eq!(anew.skipped, done.skipped);
}

#[test]
fn a_file_of_any_length_that_has_the_name_alone_is_said() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    // at the most bytes that are read at once and one byte more,
    // which is read in parts: a file of Office that is no package,
    // and what is nothing under the name of a PDF file
    long(&dir.join("at.docx"), COMPOUND, MAX_FILE);
    long(&dir.join("over.docx"), COMPOUND, MAX_FILE + 1);
    long(&dir.join("at.pdf"), b"\0\x01", MAX_FILE);
    long(&dir.join("over.pdf"), b"\0\x01", MAX_FILE + 1);
    // what has the name of no format is passed over at any length
    long(&dir.join("over.bin"), b"\0\x01", MAX_FILE + 1);
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.passed_over), (6, 1, 5));
    let office = "it is encrypted with a password, or of the format of Office before 2007";
    let pdf = "it has the name of a file of pdf and does not begin as one";
    let both = [
        ("at.docx", office),
        ("at.pdf", pdf),
        ("over.docx", office),
        ("over.pdf", pdf),
    ];
    assert_eq!(reasons(&done.skipped), both);
    assert_eq!(said(&dir), done.skipped);

    // a run that reads no file says them again, and writes nothing
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let again = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((again.unchanged, again.passed_over), (6, 5));
    assert_eq!(reasons(&again.skipped), both);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);

    // one that is written as a text is read, and said no more
    let mut text = String::new();
    while text.len() as u64 <= MAX_FILE {
        text.push_str("a line of a long text\n");
    }
    std::fs::write(dir.join("over.docx"), &text).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!(done.changed, 1);
    assert!(done.records > 1);
    assert_eq!(
        reasons(&done.skipped),
        both[..2]
            .iter()
            .chain(&both[3..])
            .copied()
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_file_named_as_a_document_is_not_said_as_a_workbook() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    // what is nothing under each of the two names of a package, of
    // few bytes and of more than are read at once
    std::fs::write(dir.join("binary.docx"), b"\0\x01\x02 nothing").unwrap();
    std::fs::write(dir.join("binary.xlsx"), b"\0\x01\x02 nothing").unwrap();
    long(&dir.join("over.docx"), b"\0\x01", MAX_FILE + 1);
    // and what begins as a package and has more bytes than are read
    // of one: which of the two it is was not looked at
    long(&dir.join("large.docx"), b"PK\x03\x04", MAX_PACKAGE + 1);
    long(&dir.join("large.xlsx"), b"PK\x03\x04", MAX_PACKAGE + 1);
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.passed_over), (6, 1, 5));
    let docx = "it has the name of a file of docx and does not begin as one";
    let xlsx = "it has the name of a file of xlsx and does not begin as one";
    let package = format!(
        "it has {} bytes, and a package of Word or of Excel of at most {MAX_PACKAGE} is read",
        MAX_PACKAGE + 1
    );
    assert_eq!(
        reasons(&done.skipped),
        [
            ("binary.docx", docx),
            ("binary.xlsx", xlsx),
            ("large.docx", package.as_str()),
            ("large.xlsx", package.as_str()),
            ("over.docx", docx),
        ]
    );
    assert_eq!(said(&dir), done.skipped);
    for line in &done.skipped {
        let other = match line.path.to_lowercase().ends_with(".docx") {
            true => "xlsx",
            false => "docx",
        };
        assert!(!line.reason.contains(other), "{line:?}");
    }
}

#[test]
fn a_document_that_ends_before_its_body_does_gives_no_record() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    // the package is whole, and the XML of the document ends where a
    // paragraph and a table end
    let paragraph = format!("<w:document><w:body>{}", docx_p("a whole paragraph"));
    let table = format!(
        "<w:document><w:body>{}",
        common::docx_table(&[&["a", "b"], &["c", "d"]])
    );
    for (name, xml) in [("paragraph.docx", &paragraph), ("table.docx", &table)] {
        let bytes = zip_file(&[("word/document.xml", xml.as_bytes())]);
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    std::fs::write(dir.join("good.docx"), docx_file(&docx_p("a paragraph"))).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.passed_over), (3, 1, 2));
    let why = "it cannot be read as a document of Word";
    assert_eq!(
        reasons(&done.skipped),
        [("paragraph.docx", why), ("table.docx", why)]
    );
    assert_eq!(said(&dir), done.skipped);
}

#[test]
fn the_parts_of_a_package_are_expanded_within_a_limit() {
    // a part of a million bytes that are few in the package
    let zeros = vec![0u8; 1_000_000];
    let package = zip_file(&[("word/document.xml", b"<w:document/>"), ("big.bin", &zeros)]);
    assert!(package.len() < 10_000, "{}", package.len());
    assert_eq!(extract::expanded(&package), Ok(()));
    assert_eq!(extract::expanded_within(&package, 1_000_013), Ok(()));
    assert_eq!(
        extract::expanded_within(&package, 1_000_012),
        Err("the parts of its package are more than 1000012 bytes when they are expanded".into())
    );
    assert!(extract::expanded_within(&package, 5).is_err());
    // a part whose bytes are not those its sum is of: a byte of what
    // is packed is another
    let stored = zip_file(&[("word/document.xml", b"<w:document><w:body/></w:document>")]);
    assert_eq!(extract::expanded(&stored), Ok(()));
    let mut wrong = xlsx_file(&[("S", &[(1, 0, "a text of the sheet")])]);
    let at = wrong.windows(4).rposition(|w| w == b"PK\x03\x04").unwrap();
    // within the bytes of the last part, after its head and its name
    wrong[at + 70] ^= 0xFF;
    let why = extract::expanded(&wrong).unwrap_err();
    assert!(why.contains("cannot be expanded"), "{why}");
    let read = extract::extract("a.xlsx", &wrong, Limits::default());
    assert_eq!(read.unwrap_err(), why);
    assert!(
        extract::expanded(b"no package")
            .unwrap_err()
            .contains("cannot be opened")
    );
}
