//! The index of a repository that an executable without the decoders
//! of video wrote, at the commit that one with them is asked for: it
//! is not as its files are, though the commit is the same and the
//! version of aildb is too. The first run decodes no video by a point
//! that is of the whole process: the file has one test.
#![cfg(all(feature = "video", feature = "fake-embedder", feature = "failpoints"))]

use std::path::Path;
use std::process::Command;

use aildb::index::Options;
use aildb::index::repository::run_repository;

#[test]
fn a_video_that_was_not_read_is_read_at_the_same_commit() {
    let top = tempfile::tempdir().unwrap();
    let from = top.path().join("media");
    std::fs::create_dir(&from).unwrap();
    let video = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/unheard.webm");
    std::fs::copy(video, from.join("unheard.webm")).unwrap();
    for args in [&["init", "-q"][..], &["add", "."], &["commit", "-qm", "a"]] {
        let out = Command::new("git")
            .arg("-C")
            .arg(&from)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
    }
    let options = Options {
        model: Some("fake-images:512".into()),
        speech_model: Some("fake-speech:".into()),
        ..Default::default()
    };
    let index = |name: &str| {
        let to = top.path().join(name);
        let from = from.to_str().unwrap();
        run_repository(from, Some(&to), &options, &mut |_| {})
            .unwrap()
            .summary
    };
    aildb::hook::fail(Some("no-video"));
    let first = index("x.aildb");
    let again = index("x.aildb");
    aildb::hook::fail(None);
    assert_eq!((first.records, first.originals), (0, 0));
    assert_eq!((again.records, again.embedded), (0, 0));

    let second = index("x.aildb");
    let fresh = index("fresh.aildb");
    assert!(fresh.records > 0);
    assert_eq!(
        (
            second.records,
            second.originals,
            &second.skipped,
            &second.incomplete
        ),
        (
            fresh.records,
            fresh.originals,
            &fresh.skipped,
            &fresh.incomplete
        )
    );
    // and nothing is left to do
    let third = index("x.aildb");
    assert_eq!((third.records, third.embedded), (fresh.records, 0));
}
