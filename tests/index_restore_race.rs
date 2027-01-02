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

        // once a file has its place someone puts another there, and
        // takes the names of those that have none yet
        let to = top.path().join(format!("replaced-{n}"));
        let (there, aside) = (to.clone(), top.path().join("aside"));
        then("restore-placed", move || {
            for name in names {
                let at = there.join(name);
                match at.exists() {
                    true => {
                        std::fs::write(&aside, "independent").unwrap();
                        std::fs::rename(&aside, &at).unwrap();
                    }
                    false => std::fs::write(&at, "taken").unwrap(),
                }
            }
        });
        let Err(Error::Io(said, _)) = restore(&index, &to) else {
            panic!("a name that was taken was written over");
        };
        assert!(said.contains("3 of the names"), "{said}");
        let mut bytes: Vec<String> = names
            .iter()
            .map(|name| std::fs::read_to_string(to.join(name)).unwrap())
            .collect();
        bytes.sort();
        assert_eq!(bytes, ["independent", "taken", "taken", "taken", "taken"]);
        assert_eq!(all(&to), whole);

        // someone moves a directory away once the first file has its
        // place and makes another of its name: it gets no file and is
        // not removed, also where the command fails for another file
        for collides in [false, true] {
            let to = top.path().join(format!("moved-{n}-{collides}"));
            let there = to.clone();
            then("restore-placed", move || {
                std::fs::rename(there.join("sub"), there.join("moved")).unwrap();
                std::fs::create_dir(there.join("sub")).unwrap();
                if collides {
                    std::fs::write(there.join("b.txt"), "independent").unwrap();
                }
            });
            let Err(Error::Io(said, _)) = restore(&index, &to) else {
                panic!("a directory that is another was written to");
            };
            assert!(said.contains("stay"), "{said}");
            let mut left = vec!["moved", "moved/deep", "sub"];
            if collides {
                left.insert(0, "b.txt");
            }
            assert_eq!(all(&to), left);
        }

        // a file moved away as it has its place, and another with the
        // same bytes made by its name, which stays
        let to = top.path().join(format!("alike-{n}"));
        let there = to.clone();
        then("restore-placed", move || {
            let at = names.iter().map(|name| there.join(name));
            let at = at.into_iter().find(|at| at.exists()).unwrap();
            let bytes = std::fs::read(&at).unwrap();
            std::fs::rename(&at, there.join("saved")).unwrap();
            std::fs::write(&at, bytes).unwrap();
        });
        let Err(Error::Io(said, why)) = restore(&index, &to) else {
            panic!("the file of someone else was said to be restored");
        };
        assert!(why.to_string().contains("another file"), "{why}");
        assert!(said.contains("1 of the names"), "{said}");
        assert_eq!(all(&to).len(), 2);

        // bytes that someone changes in the staged file, as many as
        // there were, and in a place that has none of the staged ones
        let to = top.path().join(format!("changed-{n}"));
        let there = to.clone();
        then("restore-placed", move || {
            let at = names.iter().map(|name| there.join(name));
            let at = at.into_iter().find(|at| at.exists()).unwrap();
            let bytes = std::fs::read(&at).unwrap();
            std::fs::write(&at, bytes.to_ascii_uppercase()).unwrap();
        });
        let Err(Error::Io(_, why)) = restore(&index, &to) else {
            panic!("other bytes than those of the index were restored");
        };
        assert!(why.to_string().contains("other bytes"), "{why}");
        assert!(!to.exists());

        // what someone else puts where the files are staged gets no
        // place and is not removed, and a staged file that is another
        // by now ends the command
        let to = top.path().join(format!("extra-{n}"));
        let at = to.join(format!(".aildb-restore.{}.tmp", std::process::id()));
        let extra = at.join("extra.txt");
        let put = extra.clone();
        then("restore-written", move || {
            std::fs::write(&put, "mine").unwrap()
        });
        let Err(Error::Io(said, _)) = restore(&index, &to) else {
            panic!("nothing was said of what is left");
        };
        assert!(said.starts_with("every file is in"), "{said}");
        assert_eq!(std::fs::read(&extra).unwrap(), b"mine");
        std::fs::remove_dir_all(&at).unwrap();
        assert_eq!(all(&to), whole);

        let to = top.path().join(format!("other-{n}"));
        let at = to.join(format!(".aildb-restore.{}.tmp", std::process::id()));
        let (put, aside) = (at.join("b.txt"), top.path().join("aside"));
        then("restore-written", move || {
            std::fs::write(&aside, "independent").unwrap();
            std::fs::rename(&aside, &put).unwrap();
        });
        assert!(restore(&index, &to).is_err());
        assert_eq!(std::fs::read(at.join("b.txt")).unwrap(), b"independent");
        assert_eq!(all(&to).len(), 2);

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

    // the bytes changed while they are staged are those of a second
    // name, and not of a copy, which is made of those of the index
    for (point, fine) in [(None, false), (Some("restore-name"), true)] {
        fail(point);
        let to = top.path().join(format!("edited-{fine}"));
        let at = to.join(format!(".aildb-restore.{}.tmp/a.txt", std::process::id()));
        then("restore-written", move || {
            std::fs::write(&at, "A.TXT IS A TEXT").unwrap()
        });
        assert_eq!(restore(&index, &to).is_ok(), fine);
        assert_eq!(to.exists(), fine);
        if fine {
            assert_eq!(std::fs::read(to.join("a.txt")).unwrap(), b"a.txt is a text");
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
