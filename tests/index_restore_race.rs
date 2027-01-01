//! What someone else writes to the directory of `restore` while it
//! runs stays as it is, and the files that were placed are taken away.
//! It is written at points of the feature `failpoints`, which are of
//! the whole process: the file has one test.
#![cfg(all(feature = "failpoints", feature = "fake-embedder"))]

use std::path::Path;

use aildb::error::Error;
use aildb::hook::{fail, then};
use aildb::index::restore::restore;
use aildb::index::{Options, run};
use aildb::store::Index;

/// Every file and directory below `dir`, in the order of their paths.
fn all(dir: &Path) -> Vec<String> {
    fn walk(at: &Path, top: &Path, out: &mut Vec<String>) {
        for item in std::fs::read_dir(at).unwrap() {
            let path = item.unwrap().path();
            let name = path.strip_prefix(top).unwrap().to_str().unwrap();
            out.push(name.replace('\\', "/"));
            if path.is_dir() {
                walk(&path, top, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn what_someone_else_writes_meanwhile_stays() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
    let names = ["a.txt", "b.txt", "sub/c.txt", "sub/deep/d.txt", "z.txt"];
    for name in names {
        std::fs::write(dir.join(name), format!("{name} is a text")).unwrap();
    }
    let options = Options {
        model: Some("fake:8".into()),
        ..Default::default()
    };
    run(&dir, &options, &mut |_| {}).unwrap();
    let index = Index::open(&dir.join(".aildb")).unwrap();
    let whole = [
        "a.txt",
        "b.txt",
        "sub",
        "sub/c.txt",
        "sub/deep",
        "sub/deep/d.txt",
        "z.txt",
    ];

    // with links, and where the system has none
    for (n, point) in [None, Some("restore-name")].into_iter().enumerate() {
        fail(point);
        let to = top.path().join(format!("whole-{n}"));
        assert_eq!(restore(&index, &to).unwrap().files, 5);
        assert_eq!(all(&to), whole);
        for name in names {
            let bytes = std::fs::read(to.join(name)).unwrap();
            assert_eq!(bytes, format!("{name} is a text").as_bytes());
        }

        // a file by the name of each file, a file by that of a
        // directory, and a directory by that of each
        for taken in ["a.txt", "b.txt", "z.txt", "sub", "a.txt/", "sub/"] {
            let to = top
                .path()
                .join(format!("taken-{n}-{}", taken.replace('/', "-")));
            let name = taken.trim_end_matches('/');
            let at = to.join(name);
            let directory = taken.ends_with('/');
            then("restore-written", move || match directory {
                true => std::fs::create_dir(&at).unwrap(),
                false => std::fs::write(&at, "independent").unwrap(),
            });
            let Err(Error::Io(said, _)) = restore(&index, &to) else {
                panic!("{taken} was written over");
            };
            assert!(said.contains(name), "{said}");
            assert_eq!(all(&to), [name], "{taken}");
            if !directory {
                assert_eq!(std::fs::read(to.join(name)).unwrap(), b"independent");
            }
        }
    }
    fail(None);

    // a directory of the name of the staging one is not of this run
    let to = top.path().join("staged");
    let within = format!(".aildb-restore.{}.tmp", std::process::id());
    let at = to.join(&within);
    then("restore-checked", move || {
        std::fs::create_dir(&at).unwrap();
        std::fs::write(at.join("mine"), "mine").unwrap();
    });
    assert!(restore(&index, &to).is_err());
    assert_eq!(all(&to), [within.clone(), format!("{within}/mine")]);

    // the staging directory that is not removed undoes nothing
    fail(Some("restore-clean"));
    let to = top.path().join("unclean");
    let Err(Error::Io(said, _)) = restore(&index, &to) else {
        panic!("nothing was said of what is left");
    };
    fail(None);
    assert!(said.starts_with("every file is in"), "{said}");
    std::fs::remove_dir_all(to.join(within)).unwrap();
    assert_eq!(all(&to), whole);
}
