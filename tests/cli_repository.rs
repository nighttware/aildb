//! `aildb index -r REPOSITORY`: the index of a repository that is not
//! on the disk. The repositories are made by the test, and no network
//! is asked.
#![cfg(feature = "fake-embedder")]

mod common;

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use common::Ran;
use serde_json::Value;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `aildb` in the directory `at`, with its temporary files in `at/tmp`.
fn run(at: &Path, args: &[&str]) -> Ran {
    std::fs::create_dir_all(at.join("tmp")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .current_dir(at)
        .args(args.iter().map(OsStr::new))
        .env_remove("AILDB_DEVICE")
        .env("TMPDIR", at.join("tmp"))
        .env("TMP", at.join("tmp"))
        .output()
        .unwrap();
    // no copy of a repository stays, whatever came of the run
    assert_eq!(std::fs::read_dir(at.join("tmp")).unwrap().count(), 0);
    Ran {
        code: out.status.code(),
        out: String::from_utf8(out.stdout).unwrap(),
        err: String::from_utf8(out.stderr).unwrap(),
    }
}

fn line(r: &Ran) -> Value {
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    serde_json::from_str(&r.out).unwrap()
}

/// A path as an address `file://` has it, on Windows too.
fn of_url(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    match path.starts_with('/') {
        true => path,
        false => format!("/{path}"),
    }
}

fn repository(at: &Path) -> std::path::PathBuf {
    let dir = at.join("books");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    git(&dir, &["init", "-q"]);
    std::fs::write(dir.join("src/one.rs"), "fn one() {}\n").unwrap();
    std::fs::write(dir.join("read.md"), "# zebra\n\nstripes\r\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "one"]);
    std::fs::write(dir.join("not-committed.txt"), "a draft").unwrap();
    dir
}

#[test]
fn a_repository_is_indexed_searched_refreshed_and_restored() {
    let top = tempfile::tempdir().unwrap();
    let dir = repository(top.path());
    let at = top.path().join("work");
    std::fs::create_dir(&at).unwrap();
    let url = format!("file://{}", of_url(&dir));

    let first = line(&run(&at, &["index", "-r", &url, "-m", "fake:8"]));
    assert_eq!(first["file"], "books.aildb");
    assert_eq!(first["repository"], url.as_str());
    assert_eq!(first["commit"].as_str().unwrap().len(), 40);
    assert_eq!(
        (&first["files"], &first["originals"]),
        (&2.into(), &2.into())
    );

    // words find a record in the file of the index
    let found = run(
        &at,
        &[
            "search",
            "books.aildb",
            "--text",
            "stripes",
            "-k",
            "1",
            "--data",
        ],
    );
    assert_eq!(found.code, Some(0), "{}", found.err);

    // the same commit: nothing is fetched and nothing is written
    let before = std::fs::read(at.join("books.aildb")).unwrap();
    let again = line(&run(&at, &["index", "-r", &url, "-m", "fake:8"]));
    assert_eq!(
        (&again["embedded"], &again["unchanged"]),
        (&0.into(), &2.into())
    );
    assert_eq!(again["commit"], first["commit"]);
    for key in ["files", "records", "originals", "bytes"] {
        assert_eq!(again[key], first[key], "{key}");
    }
    assert_eq!(std::fs::read(at.join("books.aildb")).unwrap(), before);

    // the same commit, cut otherwise
    let cut = line(&run(&at, &["index", "-r", &url, "--lines", "1"]));
    assert_eq!(cut["rebuilt"], true);

    // another commit: what changed is embedded and the rest is not
    std::fs::write(dir.join("src/two.rs"), "fn two() {}\n").unwrap();
    git(&dir, &["rm", "-q", "src/one.rs"]);
    git(&dir, &["add", "src/two.rs"]);
    git(&dir, &["commit", "-qm", "two"]);
    let next = line(&run(&at, &["index", "-r", &url]));
    assert_ne!(next["commit"], first["commit"]);
    let did = ["added", "changed", "removed", "unchanged", "embedded"];
    assert_eq!(did.map(|k| next[k].as_u64().unwrap()), [1, 0, 1, 1, 1]);

    // a commit that changes no file is kept too
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "none"]);
    let empty = line(&run(&at, &["index", "-r", &url]));
    assert_ne!(empty["commit"], next["commit"]);
    let last = line(&run(&at, &["index", "-r", &url]));
    assert_eq!(last["commit"], empty["commit"]);

    let out = line(&run(&at, &["restore", "books.aildb", "-o", "out"]));
    assert_eq!(out["files"], 2);
    assert_eq!(
        std::fs::read(at.join("out/read.md")).unwrap(),
        b"# zebra\n\nstripes\r\n"
    );
    assert_eq!(
        std::fs::read(at.join("out/src/two.rs")).unwrap(),
        b"fn two() {}\n"
    );
    assert!(!at.join("out/not-committed.txt").exists());
}

#[test]
fn a_path_an_output_and_the_index_of_something_else() {
    let top = tempfile::tempdir().unwrap();
    let dir = repository(top.path());
    let at = top.path().join("work");
    std::fs::create_dir(&at).unwrap();
    let by_path = line(&run(
        &at,
        &[
            "index",
            "-r",
            "../books",
            "-m",
            "fake:8",
            "-o",
            "mine.aildb",
        ],
    ));
    let whole = std::fs::canonicalize(&dir).unwrap();
    let whole = whole.to_str().unwrap();
    // as Windows gives it, and as git takes it
    let whole = whole.strip_prefix(r"\\?\").unwrap_or(whole);
    assert_eq!(by_path["repository"], whole);
    assert_eq!(by_path["file"], "mine.aildb");

    // the index of another repository, and of a directory, stay
    let url = format!("file://{}", of_url(&dir));
    let other = top.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("a.txt"), "a text").unwrap();
    line(&run(&at, &["index", "../other", "-m", "fake:8"]));
    for (file, says) in [
        ("mine.aildb", "of the repository"),
        ("../other/.aildb", "no index of a repository"),
    ] {
        let before = std::fs::read(at.join(file)).unwrap();
        let r = run(&at, &["index", "-r", &url, "-m", "fake:8", "-o", file]);
        assert_eq!(r.code, Some(2), "{}", r.err);
        assert!(r.err.contains(says), "{}", r.err);
        assert_eq!(std::fs::read(at.join(file)).unwrap(), before);
    }
}

#[test]
fn what_is_no_repository_makes_no_index() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let bare = at.join("empty");
    std::fs::create_dir(&bare).unwrap();
    git(&bare, &["init", "-q"]);
    let missing = format!("file://user:secret@{}/none", of_url(at));
    // a token that is given as git takes none is said nowhere
    let token = format!("file://{}/empty?token=secret", of_url(at));
    let fragment = "https://host.invalid/a#secret";
    for (from, code) in [
        ("empty", 3),
        (missing.as_str(), 4),
        ("--upload-pack=x", 4),
        (token.as_str(), 2),
        (fragment, 2),
    ] {
        let from = format!("--repository={from}");
        let r = run(at, &["index", &from, "-m", "fake:8"]);
        assert_eq!(r.code, Some(code), "{from}: {}", r.err);
        assert!(!r.err.contains("secret"), "{}", r.err);
        assert_eq!(r.out, "");
    }
    // a new index needs a model, and is of one thing
    for args in [
        &["index"][..],
        &["index", ".", "-r", "empty"],
        &["index", ".", "-o", "x"],
        &["index", ".", "-m", "fake:8", "-o", "x"],
        &["index", "-r", "empty"],
    ] {
        assert_eq!(run(at, args).code, Some(2), "{args:?}");
    }
    let mut names: Vec<_> = std::fs::read_dir(at)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["empty", "tmp"]);
}

/// The files are those of the commit, with its bytes: what the files
/// `.gitattributes` say of the work tree changes none, and a file that
/// is ignored and tracked is one.
#[test]
fn the_bytes_are_those_of_the_commit() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let dir = at.join("raw");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    let utf16: Vec<u8> = "wide words\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::write(dir.join("wide.utf"), utf16).unwrap();
    let files: [(&str, &[u8]); 5] = [
        (".gitignore", b"kept.txt\n"),
        ("kept.txt", b"ignored and tracked\n"),
        ("crlf.txt", b"one\ntwo\n"),
        ("id.c", b"/* $Id$ */\n"),
        ("upper.up", b"small words\n"),
    ];
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let attributes = "*.txt text eol=crlf\n*.c ident\n*.up filter=up\n\
                      *.utf text working-tree-encoding=UTF-16LE\n";
    std::fs::write(dir.join(".gitattributes"), attributes).unwrap();
    git(&dir, &["add", "-f", "."]);
    git(&dir, &["commit", "-qm", "raw"]);

    // the repository and the list of files of another one, as a hook
    // has them in its environment, and a filter of this machine
    let other = repository(at);
    let config = at.join("config");
    std::fs::write(
        &config,
        "[filter \"up\"]\n\tsmudge = tr a-z A-Z\n\trequired = true\n",
    )
    .unwrap();
    std::fs::create_dir_all(at.join("tmp")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .current_dir(at)
        .args(["index", "-r", "raw", "-m", "fake:8"])
        .env("TMPDIR", at.join("tmp"))
        .env("TMP", at.join("tmp"))
        .env("GIT_DIR", other.join(".git"))
        .env("GIT_INDEX_FILE", other.join(".git/index"))
        .env("GIT_WORK_TREE", &other)
        .env("GIT_CONFIG_GLOBAL", &config)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    line(&run(at, &["restore", "raw.aildb", "-o", "out"]));
    for (name, bytes) in files {
        assert_eq!(
            std::fs::read(at.join("out").join(name)).unwrap(),
            bytes,
            "{name}"
        );
    }
    // git keeps a text of such an encoding in UTF-8
    assert_eq!(
        std::fs::read(at.join("out/wide.utf")).unwrap(),
        b"wide words\n"
    );
}

/// A repository whose own branch has no commit has none, also where
/// another branch is named `topic/HEAD`, with an index and without.
#[test]
fn a_branch_that_ends_with_head_is_not_it() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let dir = repository(at);
    let args = ["index", "-r", "books", "-m", "fake:8", "-o"];
    line(&run(at, &[&args[..], &["warm.aildb"]].concat()));
    git(&dir, &["branch", "topic/HEAD"]);
    git(&dir, &["symbolic-ref", "HEAD", "refs/heads/unborn"]);
    for file in ["warm.aildb", "cold.aildb"] {
        let r = run(at, &[&args[..], &[file]].concat());
        assert_eq!(r.code, Some(3), "{file}: {}", r.err);
        assert!(r.err.contains("has no commit"), "{}", r.err);
    }
}

/// A run that ends before it has every file says no commit, so that
/// the next one does not take the index for whole.
#[test]
fn a_run_that_is_ended_is_not_of_the_commit() {
    use aildb::index::repository::{origin, run_repository};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    let top = tempfile::tempdir().unwrap();
    let dir = repository(top.path());
    // more chunks than are published at once
    for f in 0..3 {
        let text: String = (0..800).map(|i| format!("{f} line {i}\n")).collect();
        std::fs::write(dir.join(format!("long-{f}.txt")), text).unwrap();
    }
    git(&dir, &["add", "long-0.txt", "long-1.txt", "long-2.txt"]);
    git(&dir, &["commit", "-qm", "long"]);
    let (from, to) = (dir.to_str().unwrap(), top.path().join("x.aildb"));
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let options = aildb::index::Options {
        model: Some("fake:8".into()),
        lines: Some(1),
        stop: Some(stop.clone()),
        ..Default::default()
    };
    let kept = || {
        let index = aildb::store::Index::open(&to).unwrap();
        origin(&index.root().sections).unwrap().unwrap().commit
    };
    let part = run_repository(from, Some(&to), &options, &mut |p| {
        stop.store(p.files_done > 0, Relaxed)
    });
    let part = part.unwrap();
    assert!(part.summary.stopped && part.summary.files < 5);
    assert_eq!((part.origin.commit.as_str(), kept().as_str()), ("", ""));

    stop.store(false, Relaxed);
    let whole = run_repository(from, Some(&to), &options, &mut |_| {}).unwrap();
    assert_eq!(whole.summary.files, 5);
    assert!(whole.summary.embedded < 2402);
    assert_eq!(whole.origin.commit.len(), 40);
    assert_eq!(kept(), whole.origin.commit);
}

/// The copy that a killed run left is removed by the next, and that of
/// a run that is going on is not.
#[test]
fn a_copy_that_was_left_is_removed_by_the_next_run() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    repository(at);
    let tmp = at.join("tmp");
    let mark = "aildb keeps the copy of a repository here while it reads it\n";
    for (name, lock) in [
        ("aildb-repository.1.0", mark),
        ("aildb-repository.2.0", mark),
        // one that is being made, and directories of someone else
        ("aildb-repository.3.0", ""),
        ("aildb-repository.4.0", "a lock of something else"),
        ("aildb-repository.notes", mark),
        ("aildb-repository.5.0.old", mark),
        ("aildb-other", mark),
    ] {
        std::fs::create_dir_all(tmp.join(name).join("files")).unwrap();
        std::fs::write(tmp.join(name).join("lock"), lock).unwrap();
        std::fs::write(tmp.join(name).join("files/secret.txt"), "a text").unwrap();
    }
    let held = std::fs::File::open(tmp.join("aildb-repository.2.0/lock")).unwrap();
    held.try_lock().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .current_dir(at)
        .args(["index", "-r", "books", "-m", "fake:8", "-o", "x.aildb"])
        .env("TMPDIR", &tmp)
        .env("TMP", &tmp)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut left: Vec<_> = std::fs::read_dir(&tmp)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "aildb-other",
            "aildb-repository.2.0",
            "aildb-repository.3.0",
            "aildb-repository.4.0",
            "aildb-repository.5.0.old",
            "aildb-repository.notes",
        ]
    );
}

/// The index of a repository that lies where that of a directory does
/// is no index of that directory: no search and no run takes the files
/// of the directory in the place of those of the commit.
#[test]
fn a_directory_around_the_index_of_a_repository() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    repository(at);
    std::fs::create_dir(at.join("here")).unwrap();
    std::fs::write(at.join("here/local.txt"), "stripes of this directory").unwrap();
    let args = ["index", "-r", "books", "-o", "here/.aildb"];
    line(&run(at, &[&args[..], &["-m", "fake:8"]].concat()));
    let before = std::fs::read(at.join("here/.aildb")).unwrap();
    for text in ["stripes", "one"] {
        let r = run(at, &["search", "here", "--text", text]);
        assert_eq!(r.code, Some(0), "{}", r.err);
        assert_eq!(r.out.lines().count(), 2);
        assert!(!r.out.contains("local.txt"), "{}", r.out);
    }
    // as `aildb mcp -d` does before each query
    let engine = aildb::embed::Options::default();
    let mut texts = aildb::index::Texts::open(&at.join("here"), &engine).unwrap();
    let as_it_is = texts.refresh(&at.join("here"), &engine).unwrap();
    assert_eq!((as_it_is.files, as_it_is.embedded), (2, 0));
    for model in [&[][..], &["-m", "fake:16"]] {
        let r = run(at, &[&["index", "here"], model].concat());
        assert_eq!(r.code, Some(2), "{}", r.err);
        assert!(r.err.contains("of the repository"), "{}", r.err);
    }
    assert_eq!(std::fs::read(at.join("here/.aildb")).unwrap(), before);
    assert_eq!(line(&run(at, &args))["unchanged"], 2);
    line(&run(at, &["restore", "here", "-o", "out"]));
    assert!(at.join("out/src/one.rs").exists() && !at.join("out/local.txt").exists());
}

/// The help of a search says what is refreshed, and the file of the
/// index of a directory is not, though a file of it changed.
#[test]
fn a_file_is_searched_as_it_is() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let help = run(at, &["search", "--help"]);
    let said: Vec<&str> = help.out.split_whitespace().collect();
    let said = said.join(" ");
    let what = "A directory that was indexed is refreshed first; the file of an index, \
                and the index of a repository, are searched as they are";
    assert_eq!(said.matches(what).count(), 2, "{said}");

    std::fs::create_dir(at.join("d")).unwrap();
    std::fs::write(at.join("d/a.txt"), "a first text").unwrap();
    line(&run(at, &["index", "d", "-m", "fake-images:512"]));
    std::fs::write(at.join("d/b.txt"), "a second text").unwrap();
    let before = std::fs::read(at.join("d/.aildb")).unwrap();
    let picture = common::png_file(8, 8, |x, y| [x as u8, y as u8, 0]);
    std::fs::write(at.join("q.png"), picture).unwrap();
    for query in [["--text", "second"], ["--image", "q.png"]] {
        let r = run(at, &[&["search", "d/.aildb"], &query[..]].concat());
        assert_eq!((r.code, r.out.lines().count()), (Some(0), 1), "{}", r.err);
        assert_eq!(std::fs::read(at.join("d/.aildb")).unwrap(), before);
    }
    let r = run(at, &["search", "d", "--text", "second"]);
    assert_eq!((r.code, r.out.lines().count()), (Some(0), 2), "{}", r.err);
}

/// A run that fetches nothing counts what has no record as the run that
/// read it did: a file without text, and a link, which no list has.
#[test]
fn what_is_passed_over_is_said_by_every_run() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let dir = repository(at);
    std::fs::write(dir.join("blank.txt"), "").unwrap();
    git(&dir, &["add", "blank.txt"]);
    // and a link, where the system makes one
    let link = cfg!(unix);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("read.md", dir.join("link.md")).unwrap();
        git(&dir, &["add", "link.md"]);
    }
    git(&dir, &["commit", "-qm", "blank"]);
    let args = ["index", "-r", "books", "-m", "fake:8"];
    let first = line(&run(at, &args));
    assert_eq!(first["passed_over"], 1 + u64::from(link));
    let before = std::fs::read(at.join("books.aildb")).unwrap();
    let second = line(&run(at, &args));
    assert_eq!(std::fs::read(at.join("books.aildb")).unwrap(), before);
    for key in ["passed_over", "files", "records", "originals", "skipped"] {
        assert_eq!(second[key], first[key], "{key}");
    }
}

/// An index that does not say how many names are no file is made to,
/// at the same commit, with nothing embedded again; one that says it
/// with no number is not valid.
#[test]
fn a_section_without_a_number_is_written_again() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    repository(at);
    let args = ["index", "-r", "books", "-m", "fake:8"];
    let first = line(&run(at, &args));
    let file = at.join("books.aildb");
    let section = || {
        let index = aildb::store::Index::open(&file).unwrap();
        serde_json::from_slice::<Value>(&index.root().sections["repository"]).unwrap()
    };
    let whole = section();
    let put = |value: &Value| {
        let mut w = aildb::store::Writer::append(&file).unwrap();
        w.sections()
            .insert("repository".into(), value.to_string().into_bytes());
        w.publish().unwrap();
    };
    let mut without = whole.clone();
    without.as_object_mut().unwrap().remove("no_files");
    put(&without);
    let again = line(&run(at, &args));
    assert_eq!(
        (&again["embedded"], &again["passed_over"]),
        (&0.into(), &first["passed_over"])
    );
    assert_eq!(section(), whole);
    without["no_files"] = "two".into();
    put(&without);
    assert_eq!(run(at, &args).code, Some(3));
}

/// What of a commit is a file is said by the commit, and not by how
/// the git of this machine writes a link, and a file of it may have a
/// name that a directory leaves out.
#[test]
fn a_link_is_one_whatever_git_makes_of_it() {
    let top = tempfile::tempdir().unwrap();
    let at = top.path();
    let dir = repository(at);
    std::fs::write(dir.join(".aildb-new.1.0"), "a text of the commit").unwrap();
    std::fs::write(dir.join(".aildb.tmp.notes"), "notes of the commit").unwrap();
    git(&dir, &["add", ".aildb-new.1.0", ".aildb.tmp.notes"]);
    // a link and a submodule, made in the list of git alone: no link
    // is asked of the system
    std::fs::write(at.join("target"), "read.md").unwrap();
    let file = at.join("target");
    let out = Command::new("git")
        .arg("-C")
        .arg(&dir)
        .args(["hash-object", "-w"])
        .arg(&file)
        .output()
        .unwrap();
    let sum = String::from_utf8(out.stdout).unwrap();
    let link = format!("120000,{},link.txt", sum.trim());
    let module = format!("160000,{},module", "1".repeat(40));
    for one in [link, module] {
        git(&dir, &["update-index", "--add", "--cacheinfo", &one]);
    }
    git(&dir, &["commit", "-qm", "links"]);
    let mut lines = Vec::new();
    for links in ["true", "false"] {
        let config = at.join(format!("config-{links}"));
        std::fs::write(&config, format!("[core]\n\tsymlinks = {links}\n")).unwrap();
        let file = format!("{links}.aildb");
        std::fs::create_dir_all(at.join("tmp")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_aildb"))
            .current_dir(at)
            .args(["index", "-r", "books", "-m", "fake:8", "-o", &file])
            .env("TMPDIR", at.join("tmp"))
            .env("TMP", at.join("tmp"))
            .env("GIT_CONFIG_GLOBAL", &config)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
        let mut one: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!((&one["files"], &one["passed_over"]), (&4.into(), &2.into()));
        one["file"] = Value::Null;
        lines.push(one);
        line(&run(at, &["restore", &file, "-o", links]));
        assert!(at.join(links).join(".aildb-new.1.0").exists());
        assert!(!at.join(links).join("link.txt").exists());
    }
    assert_eq!(lines[0], lines[1]);
}
