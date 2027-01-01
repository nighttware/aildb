//! What a program that takes no lock does to an index while it is
//! written: it puts other bytes in the file, or another file by its
//! name. What it put stays as it is, and the run does not say that it
//! was done. The points of the feature `failpoints` are of the whole
//! process: the file has one test.
#![cfg(all(feature = "failpoints", feature = "fake-embedder"))]

use std::path::Path;
use std::process::Command;

use aildb::error::Error;
use aildb::hook::then;
use aildb::index::repository::{Indexed, run_repository};
use aildb::index::{Options, run};
use aildb::store::{Index, compact};

fn commit(dir: &Path, text: &str) {
    std::fs::create_dir(dir).unwrap();
    std::fs::write(dir.join("a.txt"), text).unwrap();
    for args in [&["init", "-q"][..], &["add", "."], &["commit", "-qm", "a"]] {
        let done = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .status()
            .unwrap();
        assert!(done.success());
    }
}

fn options(model: &str) -> Options {
    Options {
        model: Some(model.into()),
        ..Default::default()
    }
}

fn index(from: &Path, to: &Path, options: &Options) -> aildb::error::Result<Indexed> {
    run_repository(from.to_str().unwrap(), Some(to), options, &mut |_| {})
}

/// The index of a directory of these files.
fn of_directory(dir: &Path, names: &[&str]) -> Vec<u8> {
    std::fs::create_dir(dir).unwrap();
    for name in names {
        std::fs::write(dir.join(name), format!("{name} is a text\n")).unwrap();
    }
    run(dir, &options("fake:8"), &mut |_| {}).unwrap();
    std::fs::read(dir.join(".aildb")).unwrap()
}

#[test]
fn what_another_program_puts_in_the_place_of_an_index_stays() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let (p, q) = (at.join("p"), at.join("q"));
    commit(&p, "a zebra has stripes\n");
    commit(&q, "a horse has no mane\n");
    let to = at.join("to.aildb");
    let other = at.join("other.aildb");
    index(&p, &to, &options("fake:8")).unwrap();
    index(&q, &other, &options("fake:8")).unwrap();
    let was = std::fs::read(&to).unwrap();
    let same = std::fs::read(&other).unwrap();
    assert_eq!(was.len(), same.len());
    let longer = of_directory(&at.join("d"), &["a.txt", "b.txt", "c.txt"]);
    assert_ne!(was.len(), longer.len());
    let prefixed = Options {
        query_prefix: Some("search ".into()),
        ..options("fake:8")
    };
    let busy = |done: aildb::error::Result<Indexed>| match done {
        Err(Error::Busy(said)) => said,
        Err(e) => panic!("{e}"),
        Ok(_) => panic!("the run was said to be done"),
    };

    // other bytes in the same file, as many and not: of an index that
    // is made again, and of one that is appended to
    for (bytes, point, options) in [
        (&same, "file-synced", &options("fake:16")),
        (&longer, "file-synced", &options("fake:16")),
        (&same, "segments-synced", &prefixed),
        (&longer, "segments-synced", &prefixed),
    ] {
        std::fs::write(&to, &was).unwrap();
        let (file, copied) = (to.clone(), bytes.clone());
        then(point, move || std::fs::write(&file, &copied).unwrap());
        busy(index(&p, &to, options));
        assert!(std::fs::read(&to).unwrap() == *bytes, "{point}");
    }

    // another file by the name, before the root of an append is written
    // and after: the index that was moved has it in the second alone
    let moved = at.join("moved");
    let swap = |point: &str, bytes: &[u8]| {
        let (file, moved, copied) = (to.clone(), moved.clone(), bytes.to_vec());
        then(point, move || {
            std::fs::rename(&file, &moved).unwrap();
            std::fs::write(&file, &copied).unwrap();
        });
    };
    for (point, more) in [("segments-synced", 0), ("root-written", 1)] {
        std::fs::write(&to, &was).unwrap();
        let before = Index::open(&to).unwrap().root().sequence;
        swap(point, &longer);
        let said = busy(index(&p, &to, &prefixed));
        assert_eq!(said.contains("nothing is published"), more == 0, "{said}");
        assert!(std::fs::read(&to).unwrap() == longer, "{point}");
        let index = Index::open(&moved).unwrap();
        index.verify().unwrap();
        assert_eq!(index.root().sequence, before + more);
        drop(index);
        std::fs::remove_file(&moved).unwrap();
    }

    // the index moved away as the last commit is asked for, and as the
    // files have come
    for point in ["repository-asked", "repository-fetched"] {
        std::fs::write(&to, &was).unwrap();
        let (file, moved) = (to.clone(), moved.clone());
        let aside = moved.clone();
        then(point, move || std::fs::rename(&file, &aside).unwrap());
        // the second look at an index of the last commit, and the one
        // under the lock
        let options = match point {
            "repository-asked" => options("fake:8"),
            _ => prefixed.clone(),
        };
        busy(index(&p, &to, &options));
        assert!(!to.exists());
        assert!(std::fs::read(&moved).unwrap() == was);
    }

    // a run that compacts what it published, where the name has
    // another index by then or none
    let more = of_directory(&at.join("e"), &["a.txt", "b.txt", "c.txt", "d.txt"]);
    for (n, bytes) in [Some(&more), None].into_iter().enumerate() {
        let dir = at.join(format!("compacted-{n}"));
        of_directory(&dir, &["a.txt", "b.txt", "c.txt"]);
        for name in ["b.txt", "c.txt"] {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        let file = dir.join(".aildb");
        let (named, aside, copied) = (file.clone(), dir.join("moved"), bytes.cloned());
        then("compaction-begins", move || {
            std::fs::rename(&named, &aside).unwrap();
            if let Some(copied) = &copied {
                std::fs::write(&named, copied).unwrap();
            }
        });
        let done = run(&dir, &options("fake:8"), &mut |_| {});
        assert!(matches!(done, Err(Error::Busy(_))));
        assert!(std::fs::read(&file).ok().as_ref() == bytes);
        assert_eq!(Index::open(&dir.join("moved")).unwrap().root().live(), 1);
    }

    // other bytes in the file that a compaction reads, once all of it
    // was read. Windows does not let a mapped file be cut
    #[cfg(unix)]
    for bytes in [&same, &longer] {
        std::fs::write(&to, &was).unwrap();
        let (file, copied) = (to.clone(), bytes.clone());
        then("file-synced", move || {
            std::fs::write(&file, &copied).unwrap()
        });
        assert!(matches!(compact(&to), Err(Error::Busy(_))));
        assert!(std::fs::read(&to).unwrap() == *bytes);
    }
    std::fs::write(&to, &was).unwrap();
    compact(&to).unwrap();
    index(&p, &to, &prefixed).unwrap();

    snapshots(&at.join("snapshots"));
}

/// An index is copied back over itself as it was before or is later: its
/// roots before the last are in both, so that none of them says which
/// one it is. With the files themselves in the index and without.
fn snapshots(at: &Path) {
    std::fs::create_dir(at).unwrap();
    for store in [true, false] {
        let options = Options {
            store: Some(store),
            ..options("fake:8")
        };
        let prefixed = Options {
            query_prefix: Some("search ".into()),
            ..options.clone()
        };
        let dir = at.join(format!("store-{store}"));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join(".aildb");
        let b = dir.join("b.txt");
        std::fs::write(dir.join("a.txt"), "first\n").unwrap();
        run(&dir, &options, &mut |_| {}).unwrap();
        let base = std::fs::read(&file).unwrap();

        // what an append has in the file before its root, for another
        // text that is as long
        let kept = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (from, to) = (file.clone(), kept.clone());
        then("segments-synced", move || {
            *to.lock().unwrap() = std::fs::read(&from).unwrap();
        });
        std::fs::write(&b, "orange\n").unwrap();
        run(&dir, &options, &mut |_| {}).unwrap();
        let later = std::fs::read(&file).unwrap();
        assert!(later.starts_with(&base) && later.len() > base.len());
        let orange = kept.lock().unwrap().clone();

        let put = |point: &str, bytes: &[u8]| {
            let (file, bytes) = (file.clone(), bytes.to_vec());
            then(point, move || std::fs::write(&file, &bytes).unwrap());
        };
        let refused = |options: &Options, stays: &[u8], what: &str| {
            let done = run(&dir, options, &mut |_| {});
            assert!(matches!(done, Err(Error::Busy(_))), "{what}: {done:?}");
            assert!(std::fs::read(&file).unwrap() == stays, "{what}");
        };

        // blocks that are not those that were written
        std::fs::write(&file, &base).unwrap();
        std::fs::write(&b, "purple\n").unwrap();
        put("segments-synced", &orange);
        refused(&options, &orange, "as long");
        // and that are not there
        std::fs::write(&file, &base).unwrap();
        put("segments-synced", &base);
        refused(&options, &base, "before");
        // a later one, for a run that adds no block
        std::fs::remove_file(&b).unwrap();
        std::fs::write(&file, &base).unwrap();
        put("segments-synced", &later);
        refused(&prefixed, &later, "later");
        // and once the root of the run is in the file
        std::fs::write(&file, &base).unwrap();
        let from = file.clone();
        then("batch-published", move || {
            let mut longer = std::fs::read(&from).unwrap();
            let root = longer[base.len()..].to_vec();
            longer.extend_from_slice(&root);
            std::fs::write(&from, &longer).unwrap();
        });
        let done = run(&dir, &prefixed, &mut |_| {});
        assert!(matches!(done, Err(Error::Busy(_))), "{done:?}");

        // the index goes away once it is published, or has another in
        // its place
        for other in [None, Some(&later)] {
            std::fs::remove_file(&file).unwrap();
            let (from, aside) = (file.clone(), at.join("aside"));
            let (to, copied) = (aside.clone(), other.cloned());
            then("batch-published", move || {
                std::fs::rename(&from, &to).unwrap();
                if let Some(copied) = &copied {
                    std::fs::write(&from, copied).unwrap();
                }
            });
            let done = run(&dir, &options, &mut |_| {});
            assert!(matches!(done, Err(Error::Busy(_))), "{done:?}");
            assert!(std::fs::read(&file).ok().as_ref() == other);
            let moved = Index::open(&aside).unwrap();
            assert_eq!(moved.verify().unwrap().records, 1);
            drop(moved);
            std::fs::remove_file(&aside).unwrap();
            std::fs::write(&file, &later).unwrap();
        }
        run(&dir, &options, &mut |_| {}).unwrap();
        Index::open(&file).unwrap().verify().unwrap();
    }
}
