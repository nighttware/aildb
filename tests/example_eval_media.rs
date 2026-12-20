//! The example `eval_media` and `tools/eval-media.sh`, whose report
//! is copied into `docs/evaluation.md`: the files of
//! `example/eval-media/files` are indexed with the window that is
//! asked for, every query of that directory names a scene that the
//! index of a short window has, and the scenes without a window lack
//! some of them; and the script writes its report only when every
//! step was done. The example is the one `cargo test` builds beside
//! the executable, with the engine of the tests, in which a picture
//! is near no query in particular, so only what the index has is
//! looked at, and not where it comes. The file is compiled with the
//! features `video` and `fake-embedder`.
#![cfg(all(feature = "video", feature = "fake-embedder"))]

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("example/eval-media")
}

fn copied(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

/// What the example prints of the files with a window: its lines,
/// and for each query that something answers whether the index has
/// the scene that it names.
fn evaluated(top: &Path, window: &str) -> (Vec<String>, Vec<bool>) {
    let dir = top.join(format!("w{window}"));
    copied(&sources().join("files"), &dir);
    let projector = top.join("projector.gguf");
    std::fs::write(&projector, b"GGUF").unwrap();
    let ran = Command::new(example("eval_media"))
        .arg(&dir)
        .arg(sources().join("queries.tsv"))
        .arg("fake:512")
        .arg(&projector)
        .arg(window)
        .env("GIT_CEILING_DIRECTORIES", top)
        .env_remove("AILDB_DEVICE")
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", text(&ran.stderr));
    let lines: Vec<String> = text(&ran.stdout).lines().map(str::to_string).collect();
    let has = lines
        .iter()
        .skip(3)
        .take_while(|line| !line.is_empty())
        .filter(|line| !line.trim_start().starts_with('-'))
        .map(|line| line.split_whitespace().nth(2).unwrap() != "none")
        .collect();
    (lines, has)
}

#[test]
fn every_query_names_a_scene_that_a_short_window_has() {
    let top = tempfile::tempdir().unwrap();
    let (lines, has) = evaluated(top.path(), "1000");
    assert_eq!(lines[0], "window 1000 ms");
    assert!(lines[1].starts_with("9 files indexed in "), "{}", lines[1]);
    assert_eq!(has.len(), 14);
    assert!(has.iter().all(|has| *has), "{lines:#?}");
    // nothing of the files was left out
    assert!(!lines.iter().any(|l| l.starts_with("not ")), "{lines:#?}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("14 queries that something answers: ")),
        "{lines:#?}"
    );

    // without a window a video is one scene where its colours are
    // the same: the square that is blue, three of the four drawings
    // and the diamond have no frame
    let (lines, has) = evaluated(top.path(), "0");
    assert_eq!(lines[0], "no window");
    assert_eq!(has.iter().filter(|has| !**has).count(), 8, "{lines:#?}");

    let none = Command::new(example("eval_media")).output().unwrap();
    assert_eq!(none.status.code(), Some(2));
    let wrong = Command::new(example("eval_media"))
        .args(["a", "b", "c", "d", "soon"])
        .output()
        .unwrap();
    assert_eq!(wrong.status.code(), Some(3), "{}", text(&wrong.stderr));
}

#[cfg(unix)]
fn script(at: &Path, lines: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(at, format!("#!/bin/sh\n{lines}")).unwrap();
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The script writes the report of a run of which every step was
/// done, a part for each window, and one of which a step fails
/// leaves the report that was there: the example is given the
/// engine of the tests in the place of the model.
#[cfg(unix)]
#[test]
fn a_run_of_eval_media_writes_its_report_when_every_step_was_done() {
    let top = tempfile::tempdir().unwrap();
    let model = top.path().join("m.gguf");
    std::fs::write(&model, b"a model").unwrap();
    let projector = top.path().join("p.gguf");
    std::fs::write(&projector, b"GGUF").unwrap();
    let bin = top.path().join("bin");
    std::fs::create_dir_all(bin.join("examples")).unwrap();
    script(
        &bin.join("examples/eval_media"),
        &format!(
            "case \"$FAILS\" in example) echo 'eval_media: it fails' >&2; exit 7 ;; esac\n\
             exec '{}' \"$1\" \"$2\" fake:512 \"$4\" \"$5\"\n",
            example("eval_media").display()
        ),
    );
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
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/eval-media.sh"))
            .arg(&model)
            .arg(&projector)
            .env("OUT", out)
            .env("BIN", &bin)
            .env("WINDOWS", "0 2000")
            .env("PATH", &path)
            .env("TOOLS_AFTER", &after)
            .env("FAILS", fails)
            .env_remove("AILDB_DEVICE")
            .env_remove("FEATURES")
            .output()
            .unwrap()
    };
    let before = "the report of a run before\n";

    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let report = out.join("m.gguf.txt");
    std::fs::write(&report, before).unwrap();
    let done = ran(&out, "");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let written = std::fs::read_to_string(&report).unwrap();
    let head: Vec<&str> = written.lines().take(4).collect();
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
    assert!(head[3].starts_with("files 9, "), "{written}");
    let parts: Vec<&str> = written
        .lines()
        .filter(|l| *l == "no window" || l.starts_with("window "))
        .collect();
    assert_eq!(parts, ["no window", "window 2000 ms"]);
    assert_eq!(
        written.matches("14 queries that something answers").count(),
        2
    );

    for fails in ["sum-m.gguf", "sum-p.gguf", "silent", "git", "example"] {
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
    // and the files that are indexed are those that are kept: none
    // was written in their directory
    let kept: Vec<_> = std::fs::read_dir(sources().join("files"))
        .unwrap()
        .collect();
    assert_eq!(kept.len(), 9);
}

/// Without `BIN` the script runs the example that cargo says it
/// built, which is not under `target` where a file of the
/// configuration of cargo names another directory: cargo is a script
/// here that says, as cargo does, a line for each thing it built.
/// What names no example, and a build that fails, write no report.
#[cfg(unix)]
#[test]
fn a_run_of_eval_media_takes_the_example_that_cargo_says_it_built() {
    let top = tempfile::tempdir().unwrap();
    let model = top.path().join("m.gguf");
    std::fs::write(&model, b"a model").unwrap();
    let projector = top.path().join("p.gguf");
    std::fs::write(&projector, b"GGUF").unwrap();
    // the directory that the configuration names, with a space in
    // its name
    let built = top.path().join("built here/release/examples");
    std::fs::create_dir_all(&built).unwrap();
    script(
        &built.join("eval_media"),
        &format!(
            "echo ran >> '{}'\nexec '{}' \"$1\" \"$2\" fake:512 \"$4\" \"$5\"\n",
            top.path().join("ran").display(),
            example("eval_media").display()
        ),
    );
    let tools = top.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    script(
        &tools.join("git"),
        "echo 0123456789abcdef0123456789abcdef01234567\n",
    );
    let artifact = |name: &str, executable: &str| {
        format!(
            "{{\"reason\":\"compiler-artifact\",\"package_id\":\"aildb 0.4.0\",\
             \"target\":{{\"kind\":[\"example\"],\"name\":\"{name}\",\"edition\":\"2024\"}},\
             \"filenames\":[\"x\"],\"executable\":{executable},\"fresh\":true}}"
        )
    };
    let named = format!("\"{}\"", built.join("eval_media").display());
    script(
        &tools.join("cargo"),
        &format!(
            "echo \"$*\" > '{asked}'\n\
             case \"$FAILS\" in build) echo 'error: could not compile' >&2; exit 101 ;; esac\n\
             cat <<'END'\n{library}\n{other}\nEND\n\
             case \"$FAILS\" in unnamed) ;; *) cat <<'END'\n{example}\nEND\n;; esac\n\
             echo '{{\"reason\":\"build-finished\",\"success\":true}}'\n",
            asked = top.path().join("asked").display(),
            library = artifact("aildb", "null"),
            other = artifact("eval_files", "\"/nowhere/eval_files\""),
            example = artifact("eval_media", &named),
        ),
    );
    let after = std::env::var("PATH").unwrap();
    let path = format!("{}:{after}", tools.display());
    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let report = out.join("m.gguf.txt");
    let ran = |fails: &str| {
        Command::new("sh")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/eval-media.sh"))
            .arg(&model)
            .arg(&projector)
            .env("OUT", &out)
            .env("WINDOWS", "2000")
            .env("PATH", &path)
            .env("FAILS", fails)
            .env_remove("BIN")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("AILDB_DEVICE")
            .env_remove("FEATURES")
            .output()
            .unwrap()
    };

    let done = ran("");
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let asked = std::fs::read_to_string(top.path().join("asked")).unwrap();
    assert_eq!(
        asked.trim(),
        "build --release --example eval_media --message-format=json-render-diagnostics"
    );
    assert_eq!(
        std::fs::read_to_string(top.path().join("ran")).unwrap(),
        "ran\n"
    );
    let written = std::fs::read_to_string(&report).unwrap();
    assert!(written.contains("\nwindow 2000 ms\n"), "{written}");
    assert!(
        written.contains("14 queries that something answers"),
        "{written}"
    );
    // and nothing that cargo said is in the report
    assert!(!written.contains("compiler-artifact"), "{written}");

    let before = "the report of a run before\n";
    for (fails, says) in [
        ("unnamed", "cargo named no executable"),
        ("build", "could not compile"),
    ] {
        std::fs::write(&report, before).unwrap();
        let done = ran(fails);
        let said = text(&done.stderr);
        assert_ne!(done.status.code(), Some(0), "{fails}: {said}");
        assert!(said.contains(says), "{fails}: {said}");
        assert_eq!(std::fs::read_to_string(&report).unwrap(), before, "{fails}");
        let left: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
        assert_eq!(left.len(), 1, "{fails}");
    }
    // the example ran once, for the run that was done
    assert_eq!(
        std::fs::read_to_string(top.path().join("ran")).unwrap(),
        "ran\n"
    );
}
