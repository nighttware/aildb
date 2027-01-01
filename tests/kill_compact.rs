//! A compaction that is ended at each stop point of its publication:
//! the name has the old index or the new one, whole, and the next
//! command works. The stop points are in the executable only with the
//! feature `failpoints`: `cargo test --features failpoints`.
#![cfg(feature = "failpoints")]

mod common;

use aildb::store::Index;
use common::{Maker, aildb_env, on, write};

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
        let mine = dir.path().join("i.tmp.1.x");
        std::fs::write(&mine, b"mine").unwrap();
        // the lock went with the process, and what it left is no
        // hindrance
        let again = on("compact", &path);
        assert_eq!(again.code, Some(0), "{point}: {}", again.err);
        assert_eq!(Index::open(&path).unwrap().verify().unwrap().removed, 0);
        assert_eq!(common::temporary(dir.path()), ["i.tmp.1.x"], "{point}");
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

    // and one that names what no writer makes removes nothing
    let other = write(dir.path(), "i.tmp.notes", b"mine");
    std::fs::write(&lock, "aildb writes .tmp.notes\n").unwrap();
    assert_eq!(on("compact", &path).code, Some(0));
    assert_eq!(std::fs::read(&other).unwrap(), b"mine");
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
