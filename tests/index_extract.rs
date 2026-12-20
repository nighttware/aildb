//! The reader that is chosen for a file, and what the readers of a
//! text and of a PDF file give: what `chunk::cut` and `chunk::pdf`
//! give of the same bytes.

mod common;

use aildb::index::chunk::{self, Limits};
use aildb::index::extract::{self, FIRST, FileExtractor, Package, Pdf, READERS, Text};
use common::{pdf_file, zip_file};

#[test]
fn the_reader_of_a_file_is_chosen_by_its_name_and_its_first_bytes() {
    let pdf = pdf_file(&[&["The zebra has stripes."]]);
    let first = &pdf[..FIRST];
    assert_eq!(extract::reader("a/report.pdf", first).format(), "pdf");
    assert_eq!(extract::reader("a/REPORT.PDF", first).format(), "pdf");
    // a name alone, and the bytes alone, choose no reader but that of
    // a text
    assert_eq!(extract::reader("a/report.pdf", b"a text").format(), "text");
    assert_eq!(extract::reader("a/report.txt", first).format(), "text");
    // a file of fewer bytes than are looked at, and one of none
    assert_eq!(extract::reader("a.pdf", b"%PDF-").format(), "pdf");
    assert_eq!(extract::reader("a.pdf", b"%PDF").format(), "text");
    assert_eq!(extract::reader("a.pdf", b"").format(), "text");

    assert!(extract::named("a.pdf") && !extract::named("a.txt"));
    assert!(Pdf.whole() && !Text.whole());
    // every reader has a name of its own, and none that of a text
    let mut names: Vec<&str> = READERS.iter().map(|r| r.format()).collect();
    names.push(Text.format());
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all);
}

#[test]
fn a_file_that_has_the_name_alone_is_said_by_the_end_of_its_name() {
    let none = b"\0\x01\x02 nothing";
    for (path, format) in [
        ("a.docx", "docx"),
        ("a/B.DOCX", "docx"),
        ("a.xlsx", "xlsx"),
        ("a.pdf", "pdf"),
        ("a.png", "png"),
        ("a.jpg", "jpeg"),
        ("a.jpeg", "jpeg"),
    ] {
        assert_eq!(
            extract::unlike(path, none),
            format!("it has the name of a file of {format} and does not begin as one"),
            "{path}"
        );
        assert_eq!(
            extract::extract(path, none, Limits::default()),
            Err(extract::unlike(path, none)),
            "{path}"
        );
    }
    assert_eq!(extract::unlike("a.txt", none), "it is no text");

    // a file of more bytes than are read of its format: a package is
    // not said to be of the one of the two that is asked first
    assert_eq!(
        extract::over(extract::reader("a.docx", extract::ZIP), 300, 200),
        "it has 300 bytes, and a package of Word or of Excel of at most 200 is read"
    );
    assert_eq!(
        extract::over(extract::reader("a.xlsx", extract::ZIP), 300, 200),
        "it has 300 bytes, and a package of Word or of Excel of at most 200 is read"
    );
    assert_eq!(
        extract::over(extract::reader("a.png", extract::PNG), 300, 200),
        "it has 300 bytes, and a file of png of at most 200 is read"
    );
}

/// The beginning of a PNG file and of a JPEG file, and no more of
/// either.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0";

#[test]
fn a_picture_is_one_by_its_name_and_its_first_bytes() {
    let format = |path: &str, bytes: &[u8]| extract::of(path, bytes).format();
    assert_eq!(format("a/photo.png", PNG), "png");
    assert_eq!(format("a/PHOTO.PNG", PNG), "png");
    assert_eq!(format("a/photo.jpg", JPEG), "jpeg");
    assert_eq!(format("a/photo.jpeg", JPEG), "jpeg");
    assert_eq!(format("a/photo.JPG", JPEG), "jpeg");
    // the name of one and the bytes of the other, a name of neither,
    // and a text of that name
    assert_eq!(format("a/photo.png", JPEG), "text");
    assert_eq!(format("a/photo.jpg", PNG), "text");
    assert_eq!(format("a/photo", PNG), "text");
    assert_eq!(format("a/photo.png", b"a text"), "text");
    assert_eq!(format("png", PNG), "text");
    // the first bytes say as much, and both are read whole
    assert_eq!(extract::reader("a.png", &PNG[..FIRST]).format(), "png");
    assert!(extract::reader("a.png", &PNG[..FIRST]).whole());
    assert!(extract::reader("a.jpg", &JPEG[..FIRST]).whole());
    assert!(extract::named("a.png") && extract::named("a.jpeg"));
}

#[test]
fn a_package_is_a_workbook_or_a_document_by_its_parts() {
    let workbook = zip_file(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("xl/workbook.xml", b"<workbook/>"),
    ]);
    let document = zip_file(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("word/document.xml", b"<document><body/></document>"),
    ]);
    let other = zip_file(&[("a.txt", b"a text")]);
    assert_eq!(extract::package(&workbook), Some(Package::Workbook));
    assert_eq!(extract::package(&document), Some(Package::Document));
    assert_eq!(extract::package(&other), Some(Package::Other));
    // bytes that begin as a package and are none
    assert_eq!(
        extract::package(b"PK\x03\x04 and nothing of a package"),
        None
    );
    assert_eq!(extract::package(b""), None);

    let format = |path: &str, bytes: &[u8]| extract::of(path, bytes).format();
    assert_eq!(format("a/table.xlsx", &workbook), "xlsx");
    assert_eq!(format("a/letter.docx", &document), "docx");
    assert_eq!(format("a/LETTER.DOCX", &document), "docx");
    // which of the two a file is, is what its parts say
    assert_eq!(format("a/table.docx", &workbook), "xlsx");
    assert_eq!(format("a/letter.xlsx", &document), "docx");
    // a package of neither, one of another name, and what is none
    assert_eq!(format("a/other.xlsx", &other), "text");
    assert_eq!(format("a/table.zip", &workbook), "text");
    assert_eq!(format("a/table.xlsx", b"PK\x03\x04 nothing"), "text");
    assert_eq!(format("a/table.xlsx", b"a text"), "text");
    // by the first bytes alone both are read whole, whichever it is
    assert!(extract::reader("a.docx", &document[..FIRST]).whole());
    assert!(extract::reader("a.xlsx", &workbook[..FIRST]).whole());
    assert!(!extract::reader("a.xlsx", b"a text").whole());

    // a document without a block gives no chunk, and is not read as
    // a text
    let read = extract::extract("a.docx", &document, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(read.format, "docx");
    assert!(read.chunks.is_empty() && read.places.is_empty());
}

#[test]
fn the_first_bytes_of_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("a");
    std::fs::write(&at, b"0123456789").unwrap();
    assert_eq!(extract::first(&at), b"01234567");
    std::fs::write(&at, b"012").unwrap();
    assert_eq!(extract::first(&at), b"012");
    assert_eq!(extract::first(&dir.path().join("none")), b"");
}

#[test]
fn a_text_and_a_pdf_file_give_what_they_gave() {
    let limits = Limits {
        lines: 3,
        bytes: 200,
    };
    let text = "one\ntwo\n\nthree\nfour\nfive\nsix\n";
    let read = extract::extract("a.txt", text.as_bytes(), limits)
        .unwrap()
        .unwrap();
    assert_eq!(read.chunks, chunk::cut(text, limits));
    assert_eq!(read.format, "text");
    assert!(read.chunks.len() > 1 && read.unread.is_empty());
    // what is no text gives nothing
    assert_eq!(extract::extract("a.txt", b"a\0b", limits), Ok(None));

    let bytes = pdf_file(&[&["The zebra has stripes."], &["A hammer drives a nail."]]);
    let read = extract::extract("a.pdf", &bytes, limits).unwrap().unwrap();
    let pdf = chunk::pdf(&bytes, limits).unwrap();
    assert_eq!(read.format, "pdf");
    assert!(read.places.is_empty());
    assert_eq!((read.chunks, read.unread), (pdf.chunks, pdf.unread));
    // one page of it cannot be read: its number is kept
    let bytes = common::pdf_without_page(bytes, 2);
    let read = extract::extract("a.pdf", &bytes, limits).unwrap().unwrap();
    assert_eq!(read.unread, [2]);
    assert_eq!(read.chunks.len(), 1);

    // a file of that name that is a text is cut as one, and one that
    // begins as a PDF file and is none gives what a text of its bytes
    // gives
    let read = extract::extract("a.pdf", text.as_bytes(), limits)
        .unwrap()
        .unwrap();
    assert_eq!(read.chunks, chunk::cut(text, limits));
    let none = b"%PDF-1.4\nnothing of a PDF file\n";
    let read = extract::extract("a.pdf", none, limits).unwrap().unwrap();
    assert_eq!(
        read.chunks,
        chunk::cut(std::str::from_utf8(none).unwrap(), limits)
    );
    assert_eq!(
        extract::extract("a.pdf", b"%PDF-1.4\n\0\0", limits),
        Err("it cannot be read as a PDF file".to_string())
    );
}
