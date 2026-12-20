//! The pictures of a directory: one record each in an index whose
//! model embeds an image, with the bytes of the picture kept, and no
//! record, counted, in an index whose model embeds none. The engine
//! is the one of the tests, whose model `fake-images:N` embeds the
//! words that the bytes of an image have, so the file is compiled
//! with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::Path;

use aildb::format::record::ValueRef;
use aildb::index::{Options, Texts, run};
use aildb::search::{Query, search};
use aildb::store::Index;
use common::{jpeg_head, png_head};

/// A picture with words after its head, which the engine of the
/// tests embeds.
fn picture(head: Vec<u8>, words: &str) -> Vec<u8> {
    let mut bytes = head;
    bytes.extend_from_slice(format!(" {words} ").as_bytes());
    bytes
}

fn options(model: &str) -> Options {
    Options {
        model: Some(model.into()),
        ..Default::default()
    }
}

fn again(dir: &Path) -> aildb::index::Summary {
    run(dir, &Options::default(), &mut |_| {}).unwrap()
}

/// The names of the records of the index, each with the names of its
/// fields.
fn records(dir: &Path) -> Vec<(String, Vec<String>)> {
    let index = Index::open(&dir.join(".aildb")).unwrap();
    index.verify().unwrap();
    let mut out = Vec::new();
    for s in index.segments() {
        let records = index.records(s).unwrap();
        for i in 0..records.len() {
            if !s.is_removed(i as u64) {
                let r = records.get(i).unwrap();
                let mut keys: Vec<String> = r.fields.iter().map(|(k, _)| k.to_string()).collect();
                keys.sort();
                out.push((r.name.to_string(), keys));
            }
        }
    }
    out.sort();
    out
}

/// The name of the record nearest to the words, and its fields.
fn nearest(dir: &Path, words: &str) -> (String, Vec<(String, String)>) {
    let mut texts = Texts::open(dir, &Default::default()).unwrap();
    let vector = texts.query(words).unwrap();
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let hits = search(
        &index,
        &Query {
            vector: &vector,
            limit: 1,
            filters: &[],
            integers: false,
            probes: None,
            recall: None,
            threads: 0,
        },
    )
    .unwrap();
    let hit = &hits[0];
    let s = &index.segments()[hit.segment];
    let records = index.records(s).unwrap();
    let r = records.get(hit.record as usize).unwrap();
    let fields = r
        .fields
        .iter()
        .map(|(k, v)| {
            let v = match v {
                ValueRef::Text(t) => t.to_string(),
                other => format!("{other:?}"),
            };
            (k.to_string(), v)
        })
        .collect();
    (r.name.to_string(), fields)
}

#[test]
fn a_picture_is_one_record_of_a_model_that_embeds_images() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("photos")).unwrap();
    let zebra = picture(png_head(640, 480), "zebra stripes savanna");
    let nail = picture(jpeg_head(1024, 768, 0xC0, 8), "hammer nail workshop");
    std::fs::write(dir.join("photos/zebra.png"), &zebra).unwrap();
    std::fs::write(dir.join("photos/nail.JPG"), &nail).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    // a picture that is not read has no record, and is said
    std::fs::write(dir.join("huge.png"), png_head(70000, 70000)).unwrap();

    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.embedded), (4, 3, 3));
    assert_eq!((done.originals, done.images_skipped), (3, 0));
    assert_eq!(done.passed_over, 1);
    assert_eq!(done.skipped.len(), 1);
    let fields = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect::<Vec<_>>();
    assert_eq!(
        records(&dir),
        [
            (
                "notes.txt:1-1".to_string(),
                fields(&["end", "language", "path", "start"])
            ),
            (
                "photos/nail.JPG".to_string(),
                fields(&["height", "language", "path", "width"])
            ),
            (
                "photos/zebra.png".to_string(),
                fields(&["height", "language", "path", "width"])
            ),
        ]
    );
    // a text finds the picture that shows it, with its size
    let (name, found) = nearest(&dir, "a zebra with stripes");
    assert_eq!(name, "photos/zebra.png");
    let value = |key: &str| {
        found
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .unwrap()
            .to_string()
    };
    assert_eq!(
        (value("language"), value("width"), value("height")),
        (
            "png".to_string(),
            "Integer(640)".to_string(),
            "Integer(480)".to_string()
        )
    );
    let (name, _) = nearest(&dir, "hammer and nail");
    assert_eq!(name, "photos/nail.JPG");
    let (name, _) = nearest(&dir, "giraffe tall");
    assert_eq!(name, "notes.txt:1-1");
    // the bytes of each picture are kept, and its record has no data
    let index = Index::open(&dir.join(".aildb")).unwrap();
    assert_eq!(
        index.attachment("photos/zebra.png").unwrap(),
        Some(&zebra[..])
    );
    assert_eq!(
        index.attachment("photos/nail.JPG").unwrap(),
        Some(&nail[..])
    );
    drop(index);

    // nothing changed: nothing is read or written
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded), (4, 0));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);

    // a picture that changed is embedded again, one that went away
    // leaves no record and no bytes
    let other = picture(png_head(320, 200), "okapi forest");
    std::fs::write(dir.join("photos/zebra.png"), &other).unwrap();
    std::fs::remove_file(dir.join("photos/nail.JPG")).unwrap();
    let done = again(&dir);
    assert_eq!(
        (done.changed, done.removed, done.embedded, done.records),
        (1, 1, 1, 2)
    );
    assert_eq!(done.originals, 2);
    let (name, found) = nearest(&dir, "okapi");
    assert_eq!(name, "photos/zebra.png");
    assert!(found.contains(&("width".to_string(), "Integer(320)".to_string())));
    let index = Index::open(&dir.join(".aildb")).unwrap();
    assert_eq!(
        index.attachment("photos/zebra.png").unwrap(),
        Some(&other[..])
    );
    assert_eq!(index.attachment("photos/nail.JPG").unwrap(), None);
}

#[test]
fn a_text_with_the_name_of_a_picture_is_not_counted_as_one() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    // two files that have the name of a picture and are texts
    // without a chunk, and one picture
    std::fs::write(dir.join("empty.jpg"), b"").unwrap();
    std::fs::write(dir.join("space.png"), b"\n   \n").unwrap();
    std::fs::write(dir.join("a.png"), picture(png_head(64, 64), "zebra")).unwrap();
    let done = run(&dir, &options("fake:32"), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records), (3, 0));
    assert_eq!((done.images_skipped, done.skipped.len()), (1, 0));
    // a run that reads nothing says the same
    let same = again(&dir);
    assert_eq!((same.unchanged, same.images_skipped), (3, 1));

    // the picture written as a text is none any more, and the text
    // written as a picture is one
    std::fs::write(dir.join("a.png"), b"a zebra has stripes\n").unwrap();
    let done = again(&dir);
    assert_eq!((done.changed, done.records, done.images_skipped), (1, 1, 0));
    std::fs::write(dir.join("space.png"), picture(png_head(8, 8), "nail")).unwrap();
    let done = again(&dir);
    assert_eq!((done.changed, done.records, done.images_skipped), (1, 1, 1));
    // and one that went away is not counted
    std::fs::remove_file(dir.join("space.png")).unwrap();
    let done = again(&dir);
    assert_eq!((done.removed, done.images_skipped), (1, 0));
    assert_eq!(again(&dir).images_skipped, 0);
}

#[test]
fn a_model_of_texts_leaves_the_pictures_out_and_counts_them() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), picture(png_head(64, 64), "zebra")).unwrap();
    std::fs::write(
        dir.join("b.jpeg"),
        picture(jpeg_head(64, 64, 0xC0, 8), "nail"),
    )
    .unwrap();
    std::fs::write(dir.join("short.png"), b"\x89PNG\r\n\x1a\n\0").unwrap();
    std::fs::write(dir.join("notes.txt"), b"a zebra has stripes\n").unwrap();
    let done = run(&dir, &options("fake:32"), &mut |_| {}).unwrap();
    // the text is indexed, and the run went on
    assert_eq!((done.files, done.records, done.originals), (4, 1, 1));
    // the two pictures that can be read; the one that cannot is said
    // with its reason
    assert_eq!((done.images_skipped, done.skipped.len()), (2, 1));
    assert_eq!(done.passed_over, 3);
    // a run that reads nothing counts them still
    let same = again(&dir);
    assert_eq!((same.unchanged, same.images_skipped), (4, 2));

    // the index made anew for a model that embeds images has them
    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    assert!(done.rebuilt);
    assert_eq!(
        (done.records, done.images_skipped, done.originals),
        (3, 0, 3)
    );
    assert_eq!(nearest(&dir, "nail").0, "b.jpeg");
    // and for a model of texts again has them not
    let done = run(&dir, &options("fake:32"), &mut |_| {}).unwrap();
    assert!(done.rebuilt);
    assert_eq!(
        (done.records, done.images_skipped, done.originals),
        (1, 2, 1)
    );
}

#[test]
fn a_picture_that_is_written_while_the_run_embeds_has_no_record() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    std::fs::write(dir.join("b.png"), picture(png_head(64, 64), "zebra")).unwrap();
    // the picture is written when the text before it is embedded
    let other = picture(png_head(32, 32), "okapi");
    let mut written = false;
    let done = run(&dir, &options("fake-images:32"), &mut |p| {
        if p.embedded == 1 && !written {
            std::fs::write(dir.join("b.png"), &other).unwrap();
            written = true;
        }
    })
    .unwrap();
    assert!(written);
    assert_eq!((done.records, done.embedded, done.originals), (1, 1, 1));
    assert_eq!(records(&dir).len(), 1);
    // the next run reads it
    let done = again(&dir);
    assert_eq!((done.records, done.embedded, done.originals), (2, 1, 2));
    assert_eq!(nearest(&dir, "okapi").0, "b.png");
}

#[test]
fn a_picture_that_goes_away_while_the_run_embeds_and_comes_back_is_read() {
    for store in [true, false] {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
        let zebra = picture(png_head(64, 64), "zebra");
        std::fs::write(dir.join("b.png"), &zebra).unwrap();
        // the picture goes away when the text before it is embedded
        let mut gone = false;
        let first = Options {
            store: Some(store),
            ..options("fake-images:32")
        };
        let done = run(&dir, &first, &mut |p| {
            if p.embedded == 1 && !gone {
                std::fs::remove_file(dir.join("b.png")).unwrap();
                gone = true;
            }
        })
        .unwrap();
        assert!(gone);
        assert_eq!((done.records, done.embedded), (1, 1));
        assert_eq!(done.originals, u64::from(store));
        // the bytes the run had read are there again: the index has
        // their sum and no record of them, and the next run reads
        // them whatever the sum says
        std::fs::write(dir.join("b.png"), &zebra).unwrap();
        let done = again(&dir);
        assert_eq!((done.records, done.embedded), (2, 1));
        assert_eq!(done.originals, 2 * u64::from(store));
        assert_eq!(nearest(&dir, "zebra").0, "b.png");
        let index = Index::open(&dir.join(".aildb")).unwrap();
        match (store, aildb::index::original(&index, "b.png").unwrap()) {
            (true, aildb::index::Original::Kept(bytes)) => assert_eq!(bytes, &zebra[..]),
            (false, aildb::index::Original::NotKept(_)) => {}
            (_, other) => panic!("{other:?}"),
        }
        drop(index);
        // and the run after it has nothing to do
        let bytes = std::fs::read(dir.join(".aildb")).unwrap();
        let same = again(&dir);
        assert_eq!((same.unchanged, same.embedded, same.records), (2, 0, 2));
        assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
    }
}

#[test]
fn a_picture_that_went_away_while_the_run_embedded_and_stays_away_leaves_the_index() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    std::fs::write(dir.join("b.png"), picture(png_head(64, 64), "zebra")).unwrap();
    let mut gone = false;
    run(&dir, &options("fake-images:32"), &mut |p| {
        if p.embedded == 1 && !gone {
            std::fs::remove_file(dir.join("b.png")).unwrap();
            gone = true;
        }
    })
    .unwrap();
    assert!(gone);
    let done = again(&dir);
    assert_eq!((done.files, done.records, done.removed), (1, 1, 1));
    // nothing says of the path that it is to be read again
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let rules =
        aildb::index::state::Rules::decode(&index.root().sections[aildb::index::state::MANIFEST])
            .unwrap();
    assert!(rules.stale.is_empty());
}

#[test]
fn many_pictures_are_published_a_few_at_a_time() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..40 {
        let bytes = picture(png_head(64, 64), &format!("picture{i}"));
        std::fs::write(dir.join(format!("p{i:02}.png")), bytes).unwrap();
    }
    // the run is told to end when 20 pictures are embedded: what it
    // published stays, a whole number of batches of 16
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let told = stop.clone();
    let options = Options {
        stop: Some(stop),
        ..options("fake-images:32")
    };
    let done = run(&dir, &options, &mut |p| {
        if p.embedded >= 20 {
            told.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(done.stopped);
    assert_eq!((done.records, done.originals), (16, 16));
    let done = again(&dir);
    assert_eq!((done.records, done.embedded, done.originals), (40, 24, 40));
}
