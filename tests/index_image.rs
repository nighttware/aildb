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
use common::png_head;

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
    let nail = picture(
        common::jpeg_begun(1024, 768, 0xC0, 8),
        "hammer nail workshop",
    );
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
        index
            .attachment("photos/zebra.png")
            .unwrap()
            .unwrap()
            .bytes()
            .unwrap(),
        &zebra[..]
    );
    assert_eq!(
        index
            .attachment("photos/nail.JPG")
            .unwrap()
            .unwrap()
            .bytes()
            .unwrap(),
        &nail[..]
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
        index
            .attachment("photos/zebra.png")
            .unwrap()
            .unwrap()
            .bytes()
            .unwrap(),
        &other[..]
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
        picture(common::jpeg_begun(64, 64, 0xC0, 8), "nail"),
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
            (true, aildb::index::Original::Kept(bytes)) => {
                assert_eq!(bytes.raw(), Some(&zebra[..]))
            }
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

#[test]
fn a_picture_that_the_engine_cannot_read_is_said_and_the_run_goes_on() {
    use aildb::index::{NotKept, Original, original, skipped};
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    // its head says a picture, and the engine makes none of it
    let bad = picture(png_head(64, 64), "unreadable-picture");
    std::fs::write(dir.join("b.png"), &bad).unwrap();
    std::fs::write(dir.join("c.png"), picture(png_head(64, 64), "zebra")).unwrap();
    std::fs::write(dir.join("d.txt"), b"an okapi has stripes too\n").unwrap();

    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    // the files after it were embedded
    assert_eq!((done.files, done.records, done.embedded), (4, 3, 3));
    assert_eq!((done.added, done.passed_over, done.originals), (4, 1, 3));
    assert_eq!(done.skipped.len(), 1);
    assert_eq!(done.skipped[0].path, "b.png");
    let reason = done.skipped[0].reason.clone();
    assert!(
        reason.starts_with("it begins as a picture and is not read as one: "),
        "{reason}"
    );
    let names: Vec<String> = records(&dir).into_iter().map(|r| r.0).collect();
    assert_eq!(names, ["a.txt:1-1", "c.png", "d.txt:1-1"]);
    assert_eq!(nearest(&dir, "zebra").0, "c.png");
    // the index keeps it beside the list of its files, and no bytes
    // of a file that has no record
    {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        assert_eq!(skipped(&index.root().sections).unwrap(), done.skipped);
        assert_eq!(
            original(&index, "b.png").unwrap(),
            Original::NotKept(NotKept::NoRecord)
        );
    }
    // a run that reads no file says it again, and asks the engine
    // for nothing
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded, same.records), (4, 0, 3));
    assert_eq!((same.passed_over, &same.skipped), (1, &done.skipped));
    // the file written as a picture that is read has its record
    std::fs::write(dir.join("b.png"), picture(png_head(64, 64), "heron")).unwrap();
    let mended = again(&dir);
    assert_eq!((mended.changed, mended.embedded), (1, 1));
    assert_eq!((mended.records, mended.originals), (4, 4));
    assert_eq!((mended.passed_over, mended.skipped.len()), (0, 0));
    assert_eq!(nearest(&dir, "heron").0, "b.png");
    // and written as one that is not read again, it leaves the index
    std::fs::write(dir.join("b.png"), &bad).unwrap();
    let broken = again(&dir);
    assert_eq!((broken.changed, broken.records), (1, 3));
    assert_eq!((broken.originals, &broken.skipped), (3, &done.skipped));
}

#[test]
fn a_picture_that_the_model_fails_on_ends_the_run() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    std::fs::write(
        dir.join("b.png"),
        picture(png_head(64, 64), "fail-embedding"),
    )
    .unwrap();
    let failed = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap_err();
    assert_eq!(failed.status(), 7);
    assert!(failed.to_string().starts_with("b.png: "), "{failed}");
}

/// An engine that fails on the first image it is given, as one that
/// the system gives no memory for the points of a picture, and
/// embeds the same bytes when it is asked again.
struct FailsOnce {
    engine: Box<dyn aildb::embed::Embedder>,
    failed: bool,
}

impl aildb::embed::Embedder for FailsOnce {
    fn dimension(&self) -> usize {
        self.engine.dimension()
    }

    fn embed(
        &mut self,
        texts: &[&str],
        kind: aildb::embed::Kind,
    ) -> aildb::error::Result<Vec<Vec<f32>>> {
        self.engine.embed(texts, kind)
    }

    fn images(&self) -> bool {
        true
    }

    fn embed_images(&mut self, images: &[&[u8]]) -> aildb::error::Result<Vec<Vec<f32>>> {
        if !self.failed {
            self.failed = true;
            return Err(aildb::error::Error::Embedding(
                "there was no memory for the points of an image".into(),
            ));
        }
        self.engine.embed_images(images)
    }
}

/// A picture that the engine fails on for what the machine lacks,
/// and not for its bytes, is no picture that cannot be read: the run
/// ends, the index keeps the record and the bytes it had of the
/// file, and the next run embeds the same bytes. Were it taken for
/// one that cannot be read, the record and the bytes of before
/// would leave the index and the file, with the sum of its bytes in
/// the list, would be found unchanged by every run after it.
#[test]
fn a_picture_that_the_engine_fails_on_once_keeps_its_record_and_is_embedded_next() {
    use aildb::index::{Loaded, original, run_with, skipped};
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    let before = picture(png_head(64, 64), "zebra");
    std::fs::write(dir.join("b.png"), &before).unwrap();
    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    assert_eq!((done.records, done.originals), (2, 2));

    // the picture is another, and a text is new
    let after = picture(png_head(64, 64), "heron");
    std::fs::write(dir.join("b.png"), &after).unwrap();
    std::fs::write(dir.join("c.txt"), b"an okapi has stripes too\n").unwrap();
    let mut engine = FailsOnce {
        engine: aildb::embed::open("fake-images:32", &Default::default()).unwrap(),
        failed: false,
    };
    let given = |engine: &mut FailsOnce| {
        let loaded = Loaded {
            model_sha256: "fake-images:32",
            engine,
        };
        run_with(&dir, &Options::default(), Some(loaded), &mut |_| {})
    };
    let failed = given(&mut engine).unwrap_err();
    assert_eq!(failed.status(), 7);
    assert!(failed.to_string().starts_with("b.png: "), "{failed}");
    assert!(engine.failed);
    // the index has of the picture what it had
    {
        let names: Vec<String> = records(&dir).into_iter().map(|r| r.0).collect();
        assert_eq!(names, ["a.txt:1-1", "b.png"]);
        let index = Index::open(&dir.join(".aildb")).unwrap();
        assert_eq!(
            original(&index, "b.png").unwrap().bytes().unwrap().unwrap(),
            &before[..]
        );
        assert_eq!(skipped(&index.root().sections).unwrap(), []);
    }
    assert_eq!(nearest(&dir, "zebra").0, "b.png");

    // the same bytes, which the engine embeds now
    assert_eq!(std::fs::read(dir.join("b.png")).unwrap(), after);
    let done = given(&mut engine).unwrap();
    assert_eq!((done.changed, done.added, done.embedded), (1, 1, 2));
    assert_eq!((done.records, done.originals), (3, 3));
    assert_eq!((done.passed_over, done.skipped.len()), (0, 0));
    assert_eq!(nearest(&dir, "heron").0, "b.png");
    {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        assert_eq!(
            original(&index, "b.png").unwrap().bytes().unwrap().unwrap(),
            &after[..]
        );
    }
    // and nothing is left to do
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded, same.records), (3, 0, 3));
}

/// A picture whose bytes are no picture, of the kind for which the
/// reader of pictures of llama.cpp gives no reason, stops no run:
/// the engine asks the bytes, which say it (`embed::check`), and it
/// is an image that cannot be read, as the engine of the tests has
/// it too. Were it taken for a picture that there was no memory
/// for, as every picture without a reason was, every run of the
/// directory would end with status 7 and publish nothing.
#[test]
fn a_picture_whose_packed_points_cannot_be_unpacked_is_said_and_the_run_goes_on() {
    use aildb::index::skipped;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let whole = common::png_file(64, 48, |x, y| [x as u8 * 4, y as u8 * 5, 90]);
    std::fs::write(dir.join("card.png"), common::png_of_no_block(&whole)).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();
    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.embedded), (2, 1, 1));
    assert_eq!((done.passed_over, done.skipped.len()), (1, 1));
    assert_eq!(done.skipped[0].path, "card.png");
    let reason = &done.skipped[0].reason;
    assert!(reason.contains("no stream of DEFLATE"), "{reason}");
    let names: Vec<String> = records(&dir).into_iter().map(|r| r.0).collect();
    assert_eq!(names, ["notes.txt:1-1"]);
    {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        assert_eq!(skipped(&index.root().sections).unwrap(), done.skipped);
    }
    // the next run says it again and asks for nothing
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded, same.records), (2, 0, 1));
    assert_eq!(same.skipped, done.skipped);
    // and the picture as it was before is embedded
    std::fs::write(dir.join("card.png"), &whole).unwrap();
    let mended = again(&dir);
    assert_eq!((mended.changed, mended.embedded, mended.records), (1, 1, 2));
    assert_eq!(mended.skipped.len(), 0);
}

/// A picture of JPEG whose tables say another length than they have
/// is no picture, wherever the tables are: before the frame, where
/// the reader of llama.cpp gives none, and between the frame and
/// the scan, where it gives the points of no scan without a
/// failure, which were embedded. The bytes say it for both
/// (`embed::check`), and the engine of the tests asks them: the
/// pictures of the two orders have a record each, the four files
/// with a length of one byte less have none and are said, and a
/// run after that one keeps it so.
#[test]
fn a_picture_of_jpeg_with_tables_of_another_length_has_no_record() {
    use aildb::index::skipped;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let p = common::jpeg_parts();
    let orders = |quantization: &[u8], huffman: &[u8]| {
        [
            common::jpeg_of(&[&p.application, quantization, huffman, &p.frame, &p.scan]),
            common::jpeg_of(&[&p.application, &p.frame, quantization, huffman, &p.scan]),
        ]
    };
    let [before, after] = orders(&p.quantization, &p.huffman);
    std::fs::write(dir.join("before.jpg"), &before).unwrap();
    std::fs::write(dir.join("after.jpg"), &after).unwrap();
    let [before, after] = orders(&common::jpeg_shorter(&p.quantization, 1), &p.huffman);
    assert_eq!(before.len(), after.len());
    std::fs::write(dir.join("before-quantization.jpg"), &before).unwrap();
    std::fs::write(dir.join("after-quantization.jpg"), &after).unwrap();
    let [before, after] = orders(&p.quantization, &common::jpeg_shorter(&p.huffman, 1));
    std::fs::write(dir.join("before-huffman.jpg"), &before).unwrap();
    std::fs::write(dir.join("after-huffman.jpg"), &after).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();

    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.embedded), (7, 3, 3));
    assert_eq!((done.originals, done.passed_over), (3, 4));
    let said: Vec<&str> = done.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        said,
        [
            "after-huffman.jpg",
            "after-quantization.jpg",
            "before-huffman.jpg",
            "before-quantization.jpg"
        ]
    );
    for s in &done.skipped {
        assert!(
            s.reason.contains("another length than its segment says"),
            "{}",
            s.reason
        );
    }
    let published = |dir: &Path| -> Vec<String> { records(dir).into_iter().map(|r| r.0).collect() };
    assert_eq!(
        published(&dir),
        ["after.jpg", "before.jpg", "notes.txt:1-1"]
    );
    {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        assert_eq!(skipped(&index.root().sections).unwrap(), done.skipped);
    }
    // the next run reads nothing and has the same records
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded, same.records), (7, 0, 3));
    assert_eq!(same.skipped, done.skipped);
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
    assert_eq!(
        published(&dir),
        ["after.jpg", "before.jpg", "notes.txt:1-1"]
    );
}

/// A file of JPEG that ends after its frame and one that ends a
/// byte before, in the frame, are no pictures: the reader of
/// llama.cpp reads the byte that is not there as 0 and gives the
/// points of no scan for both. Neither has a record or its bytes in
/// the index, both are said, and a run after that one keeps it so.
#[test]
fn a_file_of_jpeg_that_ends_in_its_frame_has_no_record() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let frame = common::jpeg_head(64, 48, 0xC0, 8);
    let mut cut = frame.clone();
    cut.pop();
    std::fs::write(dir.join("frame.jpg"), &frame).unwrap();
    std::fs::write(dir.join("cut.jpg"), &cut).unwrap();
    std::fs::write(dir.join("notes.txt"), b"a giraffe is tall\n").unwrap();

    let done = run(&dir, &options("fake-images:32"), &mut |_| {}).unwrap();
    assert_eq!((done.files, done.records, done.embedded), (3, 1, 1));
    assert_eq!((done.originals, done.passed_over), (1, 2));
    let said: Vec<(&str, &str)> = done
        .skipped
        .iter()
        .map(|s| (s.path.as_str(), s.reason.as_str()))
        .collect();
    assert_eq!(said.len(), 2);
    assert_eq!((said[0].0, said[1].0), ("cut.jpg", "frame.jpg"));
    assert!(said[0].1.contains("it ends in its frame"), "{}", said[0].1);
    assert!(said[1].1.contains("before a scan of it"), "{}", said[1].1);
    let published = |dir: &Path| -> Vec<String> { records(dir).into_iter().map(|r| r.0).collect() };
    assert_eq!(published(&dir), ["notes.txt:1-1"]);
    let bytes = std::fs::read(dir.join(".aildb")).unwrap();
    let same = again(&dir);
    assert_eq!((same.unchanged, same.embedded, same.records), (3, 0, 1));
    assert_eq!((same.originals, &same.skipped), (1, &done.skipped));
    assert_eq!(std::fs::read(dir.join(".aildb")).unwrap(), bytes);
    assert_eq!(published(&dir), ["notes.txt:1-1"]);
}

/// The score of the record `name` for the words, which is 0 for a
/// record that has none of them.
fn score(dir: &Path, words: &str, name: &str) -> f32 {
    let mut texts = Texts::open(dir, &Default::default()).unwrap();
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

#[test]
fn the_most_tokens_of_a_picture_are_of_the_configuration() {
    use aildb::index::state::Config;
    let tokens = |dir: &Path| {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        let config = Config::decode(&index.root().sections["config"]).unwrap();
        config.image_tokens
    };
    let asking = |model: Option<&str>, tokens: Option<u32>| Options {
        model: model.map(str::to_string),
        engine: aildb::embed::Options {
            image_tokens: tokens,
            ..Default::default()
        },
        ..Default::default()
    };
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    // a picture of 81 words for the engine of the tests, which
    // embeds as many of them as the most tokens of a picture: the
    // last one is among them at 576 and not at 64
    let mut words: Vec<String> = (0..80).map(|i| format!("filler{i}")).collect();
    words.push("zebra".to_string());
    let long = picture(png_head(64, 64), &words.join(" "));
    std::fs::write(dir.join("b.png"), &long).unwrap();

    // an index that is new has 576, and says nothing of it
    let model = "fake-images:4096";
    let done = run(&dir, &asking(Some(model), None), &mut |_| {}).unwrap();
    assert_eq!((done.records, done.embedded, tokens(&dir)), (2, 2, 576));
    {
        let index = Index::open(&dir.join(".aildb")).unwrap();
        let said: serde_json::Value =
            serde_json::from_slice(&index.root().sections["config"]).unwrap();
        assert!(said.get("image_tokens").is_none());
    }
    assert!(score(&dir, "zebra", "b.png") > 0.05);
    // the number it has, asked for, is no other configuration
    let same = run(&dir, &asking(None, Some(576)), &mut |_| {}).unwrap();
    assert_eq!((same.rebuilt, same.unchanged, same.embedded), (false, 2, 0));
    // another number is: the index is made anew, and the picture has
    // the vector of that many tokens
    let fewer = run(&dir, &asking(None, Some(64)), &mut |_| {}).unwrap();
    assert_eq!((fewer.rebuilt, fewer.embedded, fewer.records), (true, 2, 2));
    assert_eq!(tokens(&dir), 64);
    assert!(score(&dir, "zebra", "b.png").abs() < 0.001);
    assert!(score(&dir, "filler3", "b.png") > 0.05);
    // a run that names none has the number of the index, also with
    // a picture that is new, and so has a refresh, whatever the
    // options of its engine say
    std::fs::write(dir.join("c.png"), &long).unwrap();
    let next = again(&dir);
    assert_eq!((next.rebuilt, next.embedded, tokens(&dir)), (false, 1, 64));
    assert!(score(&dir, "zebra", "c.png").abs() < 0.001);
    std::fs::write(dir.join("d.png"), &long).unwrap();
    let other = aildb::embed::Options {
        image_tokens: Some(1024),
        ..Default::default()
    };
    let mut texts = Texts::open(&dir, &other).unwrap();
    let refreshed = texts.refresh(&dir, &other).unwrap();
    assert_eq!((refreshed.rebuilt, refreshed.embedded), (false, 1));
    assert_eq!(tokens(&dir), 64);
    assert!(score(&dir, "zebra", "d.png").abs() < 0.001);
    // an engine that was loaded for the index as it was is not the
    // one of an index that another run made anew for another number
    let back = run(&dir, &asking(None, Some(576)), &mut |_| {}).unwrap();
    assert_eq!((back.rebuilt, tokens(&dir)), (true, 576));
    std::fs::write(dir.join("e.png"), &long).unwrap();
    let refreshed = texts.refresh(&dir, &other).unwrap();
    assert_eq!((refreshed.rebuilt, refreshed.embedded), (false, 1));
    assert!(score(&dir, "zebra", "e.png") > 0.05);
    assert_eq!(texts.config.image_tokens, 576);
    // a number that is not 64 to 4096 is refused, and the index stays
    for bad in [63, 4097] {
        let refused = run(&dir, &asking(None, Some(bad)), &mut |_| {}).unwrap_err();
        assert_eq!(refused.status(), 2, "{refused}");
    }
    assert_eq!(tokens(&dir), 576);

    // a model that embeds no image has the number and no vector of
    // it: another one is kept, and no record is made again
    let texts_dir = top.path().join("t");
    std::fs::create_dir_all(&texts_dir).unwrap();
    std::fs::write(texts_dir.join("a.txt"), b"a giraffe is tall\n").unwrap();
    run(&texts_dir, &asking(Some("fake:32"), None), &mut |_| {}).unwrap();
    let kept = run(&texts_dir, &asking(None, Some(256)), &mut |_| {}).unwrap();
    assert_eq!((kept.rebuilt, kept.embedded), (false, 0));
    assert_eq!(tokens(&texts_dir), 256);
}

#[test]
fn a_picture_query_finds_similar_pictures_and_refuses_bad_input() {
    use aildb::index::read_picture;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("equipment")).unwrap();
    let pump = picture(png_head(640, 480), "centrifugal pump steel flange");
    let valve = picture(
        common::jpeg_begun(800, 600, 0xC0, 8),
        "brass gate valve wheel",
    );
    std::fs::write(dir.join("equipment/pump.png"), &pump).unwrap();
    std::fs::write(dir.join("equipment/valve.jpg"), &valve).unwrap();
    std::fs::write(dir.join("notes.txt"), b"annual maintenance schedule\n").unwrap();

    run(&dir, &options("fake-images:64"), &mut |_| {}).unwrap();

    // a different picture that shares visual features finds the
    // matching equipment picture first
    let mut texts = Texts::open(&dir, &Default::default()).unwrap();
    let query_png = picture(png_head(320, 240), "centrifugal pump flange angle");
    let vector = texts.query_image(&query_png).unwrap();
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
    let s = &index.segments()[hits[0].segment];
    assert_eq!(
        index
            .records(s)
            .unwrap()
            .get(hits[0].record as usize)
            .unwrap()
            .name,
        "equipment/pump.png"
    );

    let query_jpg = picture(
        common::jpeg_begun(400, 300, 0xC0, 8),
        "brass valve wheel closeup",
    );
    let vector = texts.query_image(&query_jpg).unwrap();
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
    let s = &index.segments()[hits[0].segment];
    assert_eq!(
        index
            .records(s)
            .unwrap()
            .get(hits[0].record as usize)
            .unwrap()
            .name,
        "equipment/valve.jpg"
    );

    // bad picture bytes are refused as Error::Image (status 3)
    for bad in [
        b"not a picture at all".as_slice(),
        &png_head(0, 100),
        &png_head(70000, 70000),
        &picture(png_head(64, 64), "unreadable-picture"),
    ] {
        let err = texts.query_image(bad).unwrap_err();
        assert_eq!(err.status(), 3, "{err}");
    }

    // read_picture reads valid files, refuses missing files with
    // status 4, and refuses files over MAX_PICTURE with status 3
    let on_disk = top.path().join("query.png");
    std::fs::write(&on_disk, &query_png).unwrap();
    assert_eq!(read_picture(&on_disk).unwrap(), query_png);
    let missing = read_picture(&top.path().join("none.png")).unwrap_err();
    assert_eq!(missing.status(), 4, "{missing}");
    let huge = top.path().join("huge.png");
    let f = std::fs::File::create(&huge).unwrap();
    f.set_len(aildb::index::extract::MAX_PICTURE + 1).unwrap();
    drop(f);
    let too_big = read_picture(&huge).unwrap_err();
    assert_eq!(too_big.status(), 3, "{too_big}");

    // an index without a model of images refuses query_image with
    // status 7
    let text_only = top.path().join("text_only");
    std::fs::create_dir_all(&text_only).unwrap();
    std::fs::write(text_only.join("a.txt"), b"hello world\n").unwrap();
    run(&text_only, &options("fake:32"), &mut |_| {}).unwrap();
    let mut texts_only = Texts::open(&text_only, &Default::default()).unwrap();
    let err = texts_only.query_image(&query_png).unwrap_err();
    assert_eq!(err.status(), 7, "{err}");
}
