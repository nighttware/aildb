//! `tools/dist-check.sh` before it runs anything: a check of speech
//! or of scenes that is asked for in part is refused, and so is a
//! file that is not there, where it would be passed over without a
//! word; and the archive it takes when none is named is the one of
//! the sources that were taken out last, whatever others are beside
//! it. A script is started, so the file is of Unix.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

/// The script with `dist` as its directory, an archive or none,
/// and these variables.
fn check(dist: &Path, archive: Option<&Path>, env: &[(&str, &Path)]) -> Output {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/dist-check.sh");
    let mut command = Command::new("sh");
    command.arg(script).env("DIST", dist);
    for name in ["MODEL", "SPEECH_MODEL", "SPEECH", "PROJECTOR", "IMAGE"] {
        command.env_remove(name);
    }
    // nothing is run in a container by these tests
    command.env("CONTAINER", "false");
    if let Some(archive) = archive {
        command.arg(archive);
    }
    command.envs(env.iter().copied()).output().unwrap()
}

fn refused(out: &Output, why: &str) {
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(said, format!("dist-check: {why}\n"));
    assert!(out.stdout.is_empty());
}

#[test]
fn what_is_asked_for_in_part_is_refused() {
    let top = tempfile::tempdir().unwrap();
    let file = top.path().join("file");
    std::fs::write(&file, b"").unwrap();
    let none = top.path().join("none");
    let f = file.as_path();
    refused(
        &check(top.path(), None, &[("SPEECH_MODEL", f)]),
        "SPEECH_MODEL needs SPEECH, a WAV file to hear",
    );
    refused(
        &check(top.path(), None, &[("SPEECH", f), ("MODEL", f)]),
        "SPEECH needs SPEECH_MODEL, a model file of whisper.cpp",
    );
    refused(
        &check(top.path(), None, &[("SPEECH_MODEL", f), ("SPEECH", f)]),
        "SPEECH_MODEL needs MODEL, which embeds what is heard",
    );
    refused(
        &check(top.path(), None, &[("PROJECTOR", f)]),
        "PROJECTOR needs MODEL, the model it is of",
    );
    for missing in ["MODEL", "PROJECTOR", "SPEECH_MODEL", "SPEECH"] {
        let mut env = vec![
            ("MODEL", f),
            ("PROJECTOR", f),
            ("SPEECH_MODEL", f),
            ("SPEECH", f),
        ];
        env.retain(|(name, _)| *name != missing);
        env.push((missing, &none));
        refused(
            &check(top.path(), None, &env),
            &format!("there is no file {}", none.display()),
        );
    }
}

/// An archive that is a file of tar with one directory and nothing
/// in it, with its sum beside it.
fn archive(dist: &Path, version: &str) -> std::path::PathBuf {
    let machine = String::from_utf8(Command::new("uname").arg("-m").output().unwrap().stdout)
        .unwrap()
        .trim()
        .replace("arm64", "aarch64");
    let name = format!("aildb-{version}-{machine}-linux");
    std::fs::create_dir_all(dist.join("pack").join(&name)).unwrap();
    let packed = format!("{name}.tar.gz");
    let script = format!(
        "tar -C pack -czf {packed} {name} && (sha256sum {packed} || shasum -a 256 {packed}) > {packed}.sha256 2>/dev/null"
    );
    let done = Command::new("sh")
        .args(["-c", &script])
        .current_dir(dist)
        .status()
        .unwrap();
    assert!(done.success());
    dist.join(packed)
}

#[test]
fn the_archive_of_the_sources_that_were_taken_out() {
    let top = tempfile::tempdir().unwrap();
    let dist = top.path();
    // no sources: the archive is to be named
    refused(
        &check(dist, None, &[]),
        &format!(
            "{} has the sources of no archive: name the archive",
            dist.display()
        ),
    );
    // an archive of an older version, whose name comes first, and
    // the sources of a newer one
    archive(dist, "0.2.3");
    std::fs::create_dir(dist.join("src")).unwrap();
    std::fs::write(
        dist.join("src/Cargo.toml"),
        "[package]\nname = \"aildb\"\nversion = \"9.9.9\"\n",
    )
    .unwrap();
    let out = check(dist, None, &[]);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("aildb-9.9.9-") && said.contains("the archive of the sources in"),
        "{said}"
    );

    // with it there, it is the one that is taken, and found empty
    let newer = archive(dist, "9.9.9");
    let out = check(dist, None, &[]);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        said,
        format!("dist-check: {} has no aildb\n", newer.display())
    );
    // and an archive that is named is taken as it is
    let older = dist.join(
        newer
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .replace("9.9.9", "0.2.3"),
    );
    let out = check(dist, Some(&older), &[]);
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("dist-check: {} has no aildb\n", older.display())
    );
}
