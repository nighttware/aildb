//! A compaction that is ended at each stop point of its publication:
//! the name has the old index or the new one, whole, and the next
//! command works. The stop points are in the executable only with the
//! feature `failpoints`: `cargo test --features failpoints`.
#![cfg(feature = "failpoints")]

mod common;

use aildb::store::Index;
use common::{Maker, aildb_env, on};

#[test]
fn killed_at_each_point() {
    for (point, published) in [
        ("segments-synced", false),
        ("root-written", false),
        ("file-synced", false),
        ("renamed", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Maker::new();
        m.segment("a", 4, true);
        m.segments[0].removed = vec![(0, 1)];
        m.root();
        let path = m.write(dir.path(), "i");
        let r = aildb_env(
            &["compact".as_ref(), path.as_os_str()],
            &[("AILDB_STOP", point)],
        );
        assert_ne!(r.code, Some(0), "{point}: the command was not ended");
        assert_eq!(r.out, "", "{point}");

        let check = on("check", &path);
        assert_eq!(check.code, Some(0), "{point}: {}", check.err);
        let index = Index::open(&path).unwrap();
        assert_eq!(index.root().live(), 3, "{point}");
        let removed = index.verify().unwrap().removed;
        assert_eq!(removed, if published { 0 } else { 1 }, "{point}");
        if !published {
            assert_eq!(std::fs::read(&path).unwrap(), m.bytes, "{point}");
        }
        drop(index);
        // the new file is there, by a name that says whose it is, and
        // none of those that hold numbers of the records
        let left = common::temporary(dir.path());
        assert_eq!(left.len(), usize::from(!published), "{point}: {left:?}");
        // a file of the user that has nearly its name stays
        let mine = dir.path().join(".aildb-new.1.x");
        std::fs::write(&mine, b"mine").unwrap();
        // the lock went with the process, and what it left is no
        // hindrance
        let again = on("compact", &path);
        assert_eq!(again.code, Some(0), "{point}: {}", again.err);
        assert_eq!(Index::open(&path).unwrap().verify().unwrap().removed, 0);
        assert_eq!(common::temporary(dir.path()), [".aildb-new.1.x"], "{point}");
        assert_eq!(std::fs::read(dir.path().join("i.lock")).unwrap(), b"");
    }
}

/// A lock file that is the file of someone else, as `Cargo.lock` is
/// for an index named `Cargo`, says nothing and is not written, also
/// where a writer is killed.
#[test]
fn a_lock_file_of_someone_else_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 2, false).root();
    let path = m.write(dir.path(), "i");
    let lock = dir.path().join("i.lock");
    std::fs::write(&lock, "version = 4\n").unwrap();
    let r = aildb_env(
        &["compact".as_ref(), path.as_os_str()],
        &[("AILDB_STOP", "file-synced")],
    );
    assert_ne!(r.code, Some(0));
    assert_eq!(on("compact", &path).code, Some(0));
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), "version = 4\n");

    // and one that only begins as that of a writer does, or has more
    let whole = "aildb writes .aildb-new.1.0 5.5\n";
    for said in [
        "aildb writes notes\n".to_string(),
        "aildb writes notes 5.5\n".to_string(),
        "aildb writes .aildb-new.1.0\n".to_string(),
        "aildb writes .aildb-new.1.0 5.5".to_string(),
        "aildb writes .aildb-new.01.0 5.5\n".to_string(),
        "aildb writes ../.aildb-new.1.0 5.5\n".to_string(),
        format!("{whole}and a line\n"),
        format!("{whole}{whole}"),
    ] {
        std::fs::write(&lock, &said).unwrap();
        let r = aildb_env(
            &["compact".as_ref(), path.as_os_str()],
            &[("AILDB_STOP", "file-synced")],
        );
        assert_ne!(r.code, Some(0));
        assert_eq!(on("compact", &path).code, Some(0));
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), said);
    }
}

/// A file that someone put by the name of the new one of a killed
/// writer, or wrote there when that one was gone, is theirs.
#[test]
fn what_has_the_name_of_an_orphan_by_now_stays() {
    for moved in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Maker::new();
        m.segment("a", 2, false).root();
        let path = m.write(dir.path(), "i");
        let r = aildb_env(
            &["compact".as_ref(), path.as_os_str()],
            &[("AILDB_STOP", "file-synced")],
        );
        assert_ne!(r.code, Some(0));
        let left = common::temporary(dir.path());
        let [left] = &left[..] else {
            panic!("{left:?}")
        };
        let left = dir.path().join(left);
        match moved {
            true => std::fs::rename(&left, dir.path().join("aside")).unwrap(),
            false => std::fs::remove_file(&left).unwrap(),
        }
        std::fs::write(&left, &m.bytes).unwrap();
        assert_eq!(on("compact", &path).code, Some(0));
        assert_eq!(std::fs::read(&left).unwrap(), m.bytes, "{moved}");
        assert_eq!(dir.path().join("aside").exists(), moved);
        assert_eq!(std::fs::read(dir.path().join("i.lock")).unwrap(), b"");
    }
}

#[test]
fn a_point_that_is_not_named_stops_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 2, false).root();
    let path = m.write(dir.path(), "i");
    let r = aildb_env(
        &["compact".as_ref(), path.as_os_str()],
        &[("AILDB_STOP", "no-such-point")],
    );
    assert_eq!(r.code, Some(0));
}

/// A compaction that compresses what the index keeps, ended at each of
/// its points: the index is of the one version or of the other, with
/// every attachment, and the next one is as if none was ended.
#[test]
fn killed_as_it_compresses() {
    let text: Vec<u8> = (0..200_000)
        .flat_map(|i| format!("line {i}\n").into_bytes())
        .collect();
    for (point, published) in [
        ("attachment-compressed", false),
        ("attachment-written", false),
        ("segments-synced", false),
        ("root-written", false),
        ("file-synced", false),
        ("renamed", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Maker::new();
        m.segment("a", 4, true).root();
        let path = m.write(dir.path(), "i");
        let mut w = aildb::store::Writer::append(&path).unwrap();
        for name in ["a", "b"] {
            w.attach(name, text.len() as u64, &mut &text[..]).unwrap();
        }
        w.publish().unwrap();
        drop(w);
        let args = ["compact".as_ref(), path.as_os_str(), "--compress".as_ref()];
        let r = aildb_env(&args, &[("AILDB_STOP", point)]);
        assert_ne!(r.code, Some(0), "{point}: the command was not ended");
        let whole = |version: u32| {
            let index = Index::open(&path).unwrap();
            let report = index.verify().unwrap();
            assert_eq!(
                (report.version, report.attachments),
                (version, 2),
                "{point}"
            );
            for name in ["a", "b"] {
                let payload = index.attachment(name).unwrap().unwrap();
                assert!(payload.bytes().unwrap() == text, "{point}");
            }
        };
        whole(if published { 2 } else { 1 });
        // the new file alone: that of the frames has no name, or goes
        // with the process
        let left = common::temporary(dir.path());
        assert_eq!(left.len(), usize::from(!published), "{point}: {left:?}");
        let again = aildb_env(&args, &[]);
        assert_eq!(again.code, Some(0), "{point}: {}", again.err);
        whole(2);
        assert_eq!(common::temporary(dir.path()), Vec::<String>::new());
    }
}
