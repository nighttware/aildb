//! A PDF file of which pages were not read: a run says which, by the
//! path of the file and the numbers of its pages, for as long as the
//! index has the file so, and keeps the records of its other pages.
//! The engine is the one of the tests, so the file is compiled with
//! the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aildb::index::state::{MANIFEST, Manifest};
use aildb::index::{BATCH, Options, Partial, Summary, partial, run};
use aildb::store::Index;

fn said(dir: &Path) -> Vec<Partial> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    partial(&index.root().sections).unwrap()
}

fn of(path: &str, pages: &[u64]) -> Partial {
    Partial {
        path: path.to_string(),
        pages: pages.to_vec(),
    }
}

#[test]
fn a_run_says_the_pages_that_were_not_read() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("papers")).unwrap();
    let pages: &[&[&str]] = &[&["first"], &["second"], &["third"], &["fourth"]];
    // the later page first: the helper counts the pages that still
    // have what it takes away
    let holed = common::pdf_without_page(common::pdf_file(pages), 4);
    let holed = common::pdf_without_page(holed, 2);
    std::fs::write(dir.join("papers/holed.pdf"), &holed).unwrap();
    // a page without text is no page that was not read
    let blank = common::pdf_file(&[&["first"], &[], &["third"]]);
    std::fs::write(dir.join("blank.pdf"), &blank).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    // the pages that were read are records, and the file is none that
    // was passed over
    assert_eq!((done.files, done.records, done.passed_over), (3, 5, 0));
    assert_eq!(done.partial, [of("papers/holed.pdf", &[2, 4])]);
    assert_eq!(said(&dir), done.partial);

    // a run that reads no file says it still
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.unchanged, done.embedded), (3, 0));
    assert_eq!(done.partial, [of("papers/holed.pdf", &[2, 4])]);

    // the file written with one page fewer that is not read
    let holed = common::pdf_without_page(common::pdf_file(pages), 4);
    std::fs::write(dir.join("papers/holed.pdf"), &holed).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.records), (1, 6));
    assert_eq!(done.partial, [of("papers/holed.pdf", &[4])]);

    // and with every page read
    std::fs::write(dir.join("papers/holed.pdf"), common::pdf_file(pages)).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.changed, done.records), (1, 7));
    assert!(done.partial.is_empty());
    assert!(said(&dir).is_empty());
}

#[test]
fn a_file_that_went_away_is_not_said_any_more() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    for name in ["a.pdf", "b.pdf"] {
        let holed = common::pdf_without_page(common::pdf_file(&[&[name], &["second"]]), 1);
        std::fs::write(dir.join(name), &holed).unwrap();
    }
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let done = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!(done.partial, [of("a.pdf", &[1]), of("b.pdf", &[1])]);
    std::fs::remove_file(dir.join("a.pdf")).unwrap();
    let done = run(&dir, &Options::default(), &mut |_| {}).unwrap();
    assert_eq!((done.removed, done.records), (1, 1));
    assert_eq!(done.partial, [of("b.pdf", &[1])]);
}

#[test]
fn an_index_made_anew_says_them_again() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    let holed = common::pdf_without_page(common::pdf_file(&[&["first"], &["second"]]), 2);
    std::fs::write(dir.join("a.pdf"), &holed).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let other = Options {
        model: Some("fake:16".into()),
        ..Default::default()
    };
    let done = run(&dir, &other, &mut |_| {}).unwrap();
    assert!(done.rebuilt);
    assert_eq!(done.partial, [of("a.pdf", &[2])]);
}

#[test]
fn an_index_of_no_directory_names_none() {
    assert!(partial(&Default::default()).unwrap().is_empty());
}

/// What a run that was ended says of the index is what the index that
/// is published has: its files, its records, its originals and its
/// pages that were not read.
fn is_what_is_published(dir: &Path, done: &Summary) {
    assert!(done.stopped);
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let manifest = Manifest::decode(&index.root().sections[MANIFEST]).unwrap();
    assert_eq!(done.files, manifest.files.len() as u64);
    assert_eq!(done.records, index.root().live());
    assert_eq!(done.records, index.verify().unwrap().records);
    assert_eq!(done.originals, index.attachments().len() as u64);
    assert_eq!(done.partial, partial(&index.root().sections).unwrap());
}

#[test]
fn a_run_ended_while_it_makes_the_index_anew_says_the_one_that_is_published() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    let holed = common::pdf_without_page(common::pdf_file(&[&["first"], &["second"]]), 2);
    std::fs::write(dir.join("holed.pdf"), &holed).unwrap();
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    let first = run(&dir, &options, &mut |_| {}).unwrap();
    assert_eq!((first.files, first.records, first.originals), (2, 2, 2));
    assert_eq!(first.partial, [of("holed.pdf", &[2])]);

    // another model, and told to end before anything is published:
    // the index is still the one of the first run, all of it
    let stop = Arc::new(AtomicBool::new(true));
    let other = Options {
        model: Some("fake:16".into()),
        stop: Some(stop.clone()),
        ..Default::default()
    };
    let done = run(&dir, &other, &mut |_| {}).unwrap();
    assert!(done.rebuilt);
    assert_eq!((done.files, done.records, done.originals), (2, 2, 2));
    assert_eq!(done.partial, first.partial);
    is_what_is_published(&dir, &done);
    assert_eq!(
        Index::open(&dir.join(".aildb")).unwrap().header().dimension,
        8
    );

    // told to end after the first batch is published, within a file
    // that is read in parts: the index is the new one, with the files
    // of that batch and without the one that was being read
    let mut long = String::new();
    while long.len() < 2 << 20 {
        long.push_str(&format!("{}\n\n", "word ".repeat(100)));
    }
    std::fs::write(dir.join("long.txt"), &long).unwrap();
    stop.store(false, Ordering::Relaxed);
    let done = run(&dir, &other, &mut |p| {
        if p.embedded > BATCH as u64 + 2 {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(done.rebuilt);
    assert_eq!((done.files, done.records, done.originals), (2, 2, 2));
    assert_eq!(done.partial, [of("holed.pdf", &[2])]);
    is_what_is_published(&dir, &done);
    assert_eq!(
        Index::open(&dir.join(".aildb")).unwrap().header().dimension,
        16
    );
}
