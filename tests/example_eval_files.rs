//! The example `eval_files` and `tools/eval-files.sh`, whose report is
//! copied into `docs/evaluation.md`: the files that the example makes
//! of the sources of `example/eval-files` are read by the readers of
//! their formats, and every query of that directory names a place
//! that a record of the index has, with the chunks of the script and
//! with those of an index as it is made without an option. The
//! example is the one `cargo test` builds beside the executable, with
//! the engine of the tests, so the file is compiled with the feature
//! `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The example `name`, which `cargo test` builds when it is given no
/// one test to build.
fn example(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_BIN_EXE_aildb"))
        .parent()
        .unwrap()
        .join("examples")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert!(
        path.is_file(),
        "{} is not built: `cargo test` builds it when no one test is named",
        path.display()
    );
    path
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn sources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("example/eval-files")
}

#[test]
fn every_query_names_a_place_that_the_index_has() {
    let top = tempfile::tempdir().unwrap();
    let projector = top.path().join("projector.gguf");
    std::fs::write(&projector, b"GGUF").unwrap();
    for (n, options) in [&["--lines", "6", "--bytes", "400"][..], &[]]
        .iter()
        .enumerate()
    {
        let dir = top.path().join(format!("d{n}"));
        let made = Command::new(example("eval_files"))
            .arg("make")
            .arg(sources().join("files"))
            .arg(&dir)
            .output()
            .unwrap();
        assert_eq!(made.status.code(), Some(0), "{}", text(&made.stderr));
        let mut args: Vec<&std::ffi::OsStr> = vec![
            "index".as_ref(),
            dir.as_os_str(),
            "-m".as_ref(),
            "fake:512".as_ref(),
            "--projector".as_ref(),
            projector.as_os_str(),
        ];
        args.extend(options.iter().map(std::ffi::OsStr::new));
        let ran = common::aildb_env(
            &args,
            &[("GIT_CEILING_DIRECTORIES", top.path().to_str().unwrap())],
        );
        assert_eq!(ran.code, Some(0), "{}", ran.err);
        let line: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
        // the five formats were read: twelve files, none left out
        assert_eq!(
            (&line["files"], &line["originals"]),
            (&12.into(), &12.into())
        );
        assert_eq!(line["passed_over"], 0, "{line}");
        assert_eq!(line["skipped"], serde_json::json!([]));

        let queries = sources().join("queries.tsv");
        let done = Command::new(example("eval_files"))
            .arg("run")
            .arg(&dir)
            .arg(&queries)
            .output()
            .unwrap();
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        let said = text(&done.stdout);
        let asked = std::fs::read_to_string(&queries).unwrap().lines().count();
        let places: Vec<&str> = said.lines().take(asked).collect();
        assert_eq!(places.len(), asked, "{said}");
        for place in places {
            let first = place.split_whitespace().next().unwrap();
            assert!(first.parse::<usize>().is_ok(), "{place}");
        }
        assert!(
            said.contains(&format!("all        {asked} queries")),
            "{said}"
        );
        // a query in the words of a picture's file, which the engine
        // of the tests embeds, is not among them: the place of a
        // picture is of the model
        assert!(said.contains("picture    8 queries"), "{said}");
    }
}

#[test]
fn what_is_no_place_or_no_source_is_refused() {
    let top = tempfile::tempdir().unwrap();
    let from = top.path().join("from");
    std::fs::create_dir(&from).unwrap();
    std::fs::write(from.join("a.png.txt"), "hexagon red white\n").unwrap();
    let made = Command::new(example("eval_files"))
        .arg("make")
        .arg(&from)
        .arg(top.path().join("to"))
        .output()
        .unwrap();
    assert_eq!(made.status.code(), Some(3));
    assert!(text(&made.stderr).contains("is not a shape"));
    let none = Command::new(example("eval_files")).output().unwrap();
    assert_eq!(none.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn a_run_of_eval_files_that_fails_leaves_the_report_before_it() {
    let top = tempfile::tempdir().unwrap();
    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();
    // two files that are no model
    let model = top.path().join("bad.gguf");
    std::fs::write(&model, b"").unwrap();
    let projector = top.path().join("projector.gguf");
    std::fs::write(&projector, b"").unwrap();
    let report = out.join("bad.gguf.txt");
    std::fs::write(&report, "the report of a run before\n").unwrap();
    // the revision is asked before the index is made, and the sources
    // may be those of an archive, which git knows nothing of: a git
    // that names one, so that the step that fails is the index
    let tools = top.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    script(
        &tools.join("git"),
        "echo 0123456789abcdef0123456789abcdef01234567\n",
    );
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    let done = Command::new("sh")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/eval-files.sh"))
        .arg(&model)
        .arg(&projector)
        .env("PATH", &path)
        .env("OUT", &out)
        .env(
            "BIN",
            Path::new(env!("CARGO_BIN_EXE_aildb")).parent().unwrap(),
        )
        .output()
        .unwrap();
    let said = text(&done.stderr);
    // the status is that of the step that failed, the index
    assert!(
        matches!(done.status.code(), Some(3 | 7)),
        "{:?}: {said}",
        done.status
    );
    assert!(said.contains("aildb:"), "{said}");
    assert_eq!(
        std::fs::read_to_string(&report).unwrap(),
        "the report of a run before\n"
    );
    // nothing of the run is left beside the report
    let left: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
    assert_eq!(left.len(), 1);
}

/// The queries are embedded on the device that `AILDB_DEVICE` names,
/// as `aildb search --text` embeds them: a device that is not there
/// is refused by both, before the model is read. The index is one of
/// the engine of the tests whose configuration is written again to
/// name a file, which llama.cpp would be given.
#[cfg(feature = "llama")]
#[test]
fn the_queries_are_embedded_on_the_device_that_is_named() {
    use aildb::index::state::{CONFIG, Config};
    use aildb::index::tree;
    use aildb::store::Writer;

    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"first zebra\n").unwrap();
    let ceiling = [("GIT_CEILING_DIRECTORIES", top.path().to_str().unwrap())];
    let made = common::aildb_env(
        &[
            "index".as_ref(),
            dir.as_os_str(),
            "-m".as_ref(),
            "fake:32".as_ref(),
        ],
        &ceiling,
    );
    assert_eq!(made.code, Some(0), "{}", made.err);
    let model = common::write(top.path(), "cut.gguf", b"GGUF\x03\x00\x00\x00");
    let meta = std::fs::metadata(&model).unwrap();
    let mut w = Writer::append(&dir.join(".aildb")).unwrap();
    let mut config = Config::decode(&w.sections()[CONFIG]).unwrap();
    config.model = model.to_str().unwrap().to_string();
    config.model_sha256 = aildb::embed::file_sha256(&model).unwrap();
    config.model_bytes = meta.len();
    config.model_modified = tree::modified(&meta);
    w.sections().insert(CONFIG.to_string(), config.encode());
    w.publish().unwrap();
    drop(w);

    let queries = common::write(top.path(), "check.tsv", b"text\tzebra\ta.txt\tline=1\n");
    let example = example("eval_files");
    let asked = |device: &str| {
        let named = [ceiling[0], ("AILDB_DEVICE", device)];
        let searched = common::aildb_env(
            &[
                "search".as_ref(),
                dir.as_os_str(),
                "--stale".as_ref(),
                "--text".as_ref(),
                "zebra".as_ref(),
            ],
            &named,
        );
        let ran = Command::new(&example)
            .arg("run")
            .arg(&dir)
            .arg(&queries)
            .env("AILDB_DEVICE", device)
            .output()
            .unwrap();
        (searched, ran.status.code(), text(&ran.stderr))
    };
    // a device that this aildb has not: neither reads the model
    let (searched, code, said) = asked("Warp9");
    assert_eq!((searched.code, code), (Some(7), Some(7)), "{said}");
    let refused = "this aildb has no device Warp9; it has ";
    assert!(searched.err.contains(refused), "{}", searched.err);
    assert!(said.contains(refused), "{said}");
    // one that it has: the file that is no model is what fails
    let (searched, code, said) = asked("cpu");
    assert_eq!((searched.code, code), (Some(7), Some(7)), "{said}");
    let unread = format!("cannot load the model {}: ", model.display());
    assert!(searched.err.contains(&unread), "{}", searched.err);
    assert!(said.contains(&unread), "{said}");
}

/// A file that is run, with these lines of the shell.
#[cfg(unix)]
fn script(at: &Path, lines: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(at, format!("#!/bin/sh\n{lines}")).unwrap();
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// What the report says of a run before its figures, the sums of the
/// two files and the revision, is asked of other programs. One of
/// them that fails ends the script, and the report of the run before
/// stays: every other step of these runs is done, by the executable
/// and the example with the engine of the tests in the place of the
/// model.
#[cfg(unix)]
#[test]
fn a_run_of_eval_files_without_a_sum_or_a_revision_leaves_the_report_before_it() {
    let top = tempfile::tempdir().unwrap();
    let model = top.path().join("m.gguf");
    std::fs::write(&model, b"a model").unwrap();
    let projector = top.path().join("p.gguf");
    std::fs::write(&projector, b"a projector").unwrap();
    // the executable, which is given the engine of the tests for
    // the two files, and the example as it is
    let built = Path::new(env!("CARGO_BIN_EXE_aildb"));
    let bin = top.path().join("bin");
    std::fs::create_dir_all(bin.join("examples")).unwrap();
    script(
        &bin.join("aildb"),
        &format!(
            "command=$1\ndirectory=$2\nshift 6\nexec '{}' \"$command\" \"$directory\" -m fake-images:128 \"$@\"\n",
            built.display()
        ),
    );
    std::os::unix::fs::symlink(example("eval_files"), bin.join("examples/eval_files")).unwrap();
    // the programs that are asked, each of which fails when the
    // variable FAILS names it; sha256sum by the file it is given
    let tools = top.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    script(
        &tools.join("sha256sum"),
        "case \"$FAILS\" in sum-*) case \"$1\" in *\"${FAILS#sum-}\") echo 'sha256sum: it fails' >&2; exit 1 ;; esac ;; esac\n\
         case \"$FAILS\" in silent) exit 0 ;; esac\n\
         PATH=$TOOLS_AFTER exec sha256sum \"$@\"\n",
    );
    script(
        &tools.join("git"),
        "case \"$FAILS\" in git) echo 'fatal: not a git repository' >&2; exit 128 ;; esac\n\
         echo 0123456789abcdef0123456789abcdef01234567\n",
    );
    let after = std::env::var("PATH").unwrap();
    let path = format!("{}:{after}", tools.display());
    let ran = |out: &Path, fails: &str| {
        Command::new("sh")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/eval-files.sh"))
            .arg(&model)
            .arg(&projector)
            .env("OUT", out)
            .env("BIN", &bin)
            .env("PATH", &path)
            .env("TOOLS_AFTER", &after)
            .env("FAILS", fails)
            .output()
            .unwrap()
    };
    let before = "the report of a run before\n";

    // a run of which every step is done writes its report
    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let report = out.join("m.gguf.txt");
    std::fs::write(&report, before).unwrap();
    let done = ran(&out, "");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let written = std::fs::read_to_string(&report).unwrap();
    let head: Vec<&str> = written.lines().take(3).collect();
    assert_eq!(
        head[0],
        format!(
            "model m.gguf, sha256 {}",
            aildb::embed::file_sha256(&model).unwrap()
        )
    );
    assert_eq!(
        head[1],
        format!(
            "projector p.gguf, sha256 {}",
            aildb::embed::file_sha256(&projector).unwrap()
        )
    );
    assert!(
        head[2].starts_with("aildb 0123456789abcdef0123456789abcdef01234567, "),
        "{written}"
    );
    assert!(written.contains("all        24 queries"), "{written}");

    // and one of which a step fails leaves the report that was there
    for fails in ["sum-m.gguf", "sum-p.gguf", "silent", "git"] {
        std::fs::write(&report, before).unwrap();
        let done = ran(&out, fails);
        let said = text(&done.stderr);
        assert_ne!(done.status.code(), Some(0), "{fails}: {said}");
        assert_eq!(
            std::fs::read(&report).unwrap(),
            before.as_bytes(),
            "{fails}: {said}"
        );
        // nothing of the run is left beside the report
        let left: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
        assert_eq!(left.len(), 1, "{fails}");
    }
}
