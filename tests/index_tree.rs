//! Which files of a directory an index is made of.

use std::path::Path;
use std::process::Command;

use aildb::index::tree::list;

fn put(dir: &Path, path: &str, bytes: &str) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

fn paths(dir: &Path) -> Vec<String> {
    list(dir)
        .unwrap()
        .entries
        .into_iter()
        .map(|e| e.path)
        .collect()
}

/// `git` run in `dir`, with nothing of the user's configuration; false
/// if there is no git.
fn git(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // a work tree above the directory of the tests is none of this
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn every_file_of_a_directory_that_git_does_not_know() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "b.txt", "b");
    put(&dir, "a/z.txt", "z");
    put(&dir, "a/b/c.txt", "c");
    put(&dir, ".hidden", "h");
    // what a writer of the index leaves beside it, and a repository
    put(&dir, ".aildb", "");
    put(&dir, ".aildb.lock", "");
    put(&dir, ".aildb.tmp", "");
    put(&dir, ".aildb-new.12.0", "");
    // and names that are nearly those, which are files of a person
    for name in [
        ".aildb.tmp.notes",
        ".aildb.tmp.1.0",
        ".aildb-new.notes",
        ".aildb-new.1.0.md",
    ] {
        put(&dir, name, "a text");
    }
    put(&dir, "a/.aildb-new.12.0", "");
    put(&dir, ".git/config", "");
    put(
        &dir,
        "a/.aildb",
        "a file of that name below the top is a file",
    );
    // a work tree above it would be asked: the walk is what is tested
    let listed = {
        let _guard = Ceiling::set(top.path());
        list(&dir).unwrap()
    };
    assert!(!listed.git);
    assert_eq!(listed.passed_over, 0);
    let names: Vec<&str> = listed.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        names,
        [
            ".aildb-new.1.0.md",
            ".aildb-new.notes",
            ".aildb.tmp.1.0",
            ".aildb.tmp.notes",
            ".hidden",
            "a/.aildb",
            "a/.aildb-new.12.0",
            "a/b/c.txt",
            "a/z.txt",
            "b.txt"
        ]
    );
    assert_eq!(listed.entries[4].bytes, 1);
    assert!(listed.entries[4].modified > 0);
}

/// `GIT_CEILING_DIRECTORIES` of this process for a while, so that git
/// finds no work tree above a directory of a test. The tests of this
/// file that list a directory outside a repository hold it.
struct Ceiling(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);
static CEILING: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Ceiling {
    fn set(top: &Path) -> Ceiling {
        let guard = CEILING.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: every test of this file that reads or starts a
        // program holds the same lock while the variable is set
        unsafe { std::env::set_var("GIT_CEILING_DIRECTORIES", top) };
        Ceiling(guard)
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_not_taken_and_not_followed() {
    use std::os::unix::fs::symlink;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    let outside = top.path().join("outside");
    put(&dir, "real.txt", "r");
    put(&outside, "secret.txt", "s");
    symlink(outside.join("secret.txt"), dir.join("link.txt")).unwrap();
    symlink(&outside, dir.join("linked")).unwrap();
    symlink(dir.join("nowhere"), dir.join("broken")).unwrap();
    let _guard = Ceiling::set(top.path());
    let listed = list(&dir).unwrap();
    let names: Vec<&str> = listed.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, ["real.txt"]);
    assert_eq!(listed.passed_over, 3);
}

#[test]
fn names_that_are_not_ascii_and_a_long_path() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    put(&dir, "ação/日本語.txt", "x");
    // a path of more than 260 bytes
    let deep = format!("{}/f.txt", vec!["a".repeat(50); 6].join("/"));
    put(&dir, &deep, "deep");
    let _guard = Ceiling::set(top.path());
    assert_eq!(paths(&dir), [deep.as_str(), "ação/日本語.txt"]);
}

#[test]
fn the_files_git_lists_in_a_work_tree() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("repo");
    std::fs::create_dir_all(&dir).unwrap();
    let _guard = Ceiling::set(top.path());
    if !git(&dir, &["init", "-q"]) {
        eprintln!("no git: the test did nothing");
        return;
    }
    put(&dir, "tracked.txt", "t");
    put(&dir, "sub/also.txt", "a");
    put(&dir, ".gitignore", "ignored.txt\nbuild/\n");
    assert!(git(&dir, &["add", "."]));
    assert!(git(&dir, &["commit", "-q", "-m", "one"]));
    put(&dir, "untracked.txt", "u");
    put(&dir, "ignored.txt", "i");
    put(&dir, "build/out.txt", "o");
    // tracked and gone from the directory
    put(&dir, "gone.txt", "g");
    assert!(git(&dir, &["add", "gone.txt"]));
    std::fs::remove_file(dir.join("gone.txt")).unwrap();
    let listed = list(&dir).unwrap();
    assert!(listed.git);
    let names: Vec<&str> = listed.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        names,
        [".gitignore", "sub/also.txt", "tracked.txt", "untracked.txt"]
    );
    assert_eq!(listed.passed_over, 1);
    // a directory of the work tree is listed by its own files
    let sub = list(&dir.join("sub")).unwrap();
    assert!(sub.git);
    assert_eq!(sub.entries.len(), 1);
    assert_eq!(sub.entries[0].path, "also.txt");
}
