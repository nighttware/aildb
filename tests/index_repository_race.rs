//! What another run writes to the index of a repository while the
//! files are fetched: the run that comes to it later writes nothing
//! over it. The other run is made at a point of the feature
//! `failpoints`, which is of the whole process: the file has one test.
#![cfg(all(feature = "failpoints", feature = "fake-embedder"))]

use std::path::Path;
use std::process::Command;

use aildb::error::Error;
use aildb::index::repository::{origin, run_repository};
use aildb::index::{Options, run};
use aildb::store::Index;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn commit(dir: &Path, name: &str) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q"]);
    std::fs::write(dir.join(name), format!("{name} is a text\n")).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", name]);
}

fn options() -> Options {
    Options {
        model: Some("fake:8".into()),
        ..Default::default()
    }
}

#[test]
fn what_another_run_wrote_while_this_one_fetched_stays() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path().to_path_buf();
    let (a, b) = (at.join("a"), at.join("b"));
    commit(&a, "one.txt");
    commit(&b, "two.txt");
    let index = |from: &Path, to: &Path| {
        run_repository(from.to_str().unwrap(), Some(to), &options(), &mut |_| {})
    };

    // the index of another repository, where there was none
    let to = at.join("x.aildb");
    let other = (b.clone(), to.clone());
    aildb::hook::then("repository-fetched", move || {
        index(&other.0, &other.1).unwrap();
    });
    let Err(Error::Usage(said)) = index(&a, &to) else {
        panic!("the index of another repository was written");
    };
    assert!(said.contains("of the repository"), "{said}");
    let kept = origin(&Index::open(&to).unwrap().root().sections).unwrap();
    assert_eq!(
        kept.unwrap().url,
        b.canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
    );

    // the index of a directory
    let dir = at.join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("mine.txt"), "a text of the directory\n").unwrap();
    let to = dir.join(".aildb");
    aildb::hook::then("repository-fetched", move || {
        run(&dir, &options(), &mut |_| {}).unwrap();
    });
    assert!(matches!(index(&a, &to), Err(Error::Usage(_))));
    let kept = Index::open(&to).unwrap();
    assert_eq!(kept.attachments().keys().collect::<Vec<_>>(), ["mine.txt"]);

    // a later commit of the same repository, in a new index and in one
    // that was there
    let to = at.join("y.aildb");
    for name in ["three.txt", "four.txt"] {
        let (from, file) = (a.clone(), to.clone());
        aildb::hook::then("repository-fetched", move || {
            commit(&from, name);
            index(&from, &file).unwrap();
        });
        assert!(matches!(index(&a, &to), Err(Error::Busy(_))), "{name}");
        let kept = Index::open(&to).unwrap();
        assert!(kept.attachments().contains_key(name), "{name}");
        // the command again has nothing to do, and then a commit has
        assert_eq!(index(&a, &to).unwrap().summary.embedded, 0);
        commit(&a, &format!("after-{name}"));
    }
}
