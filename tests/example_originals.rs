//! What `examples/originals.rs` measures: the files of a directory and
//! none that it wrote there itself.

// the numbers it takes are asked here, and the rest of it is run
#[allow(dead_code)]
#[path = "../examples/originals.rs"]
mod originals;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The example, as `cargo test` builds it beside the executable.
fn example() -> PathBuf {
    let path = Path::new(env!("CARGO_BIN_EXE_aildb"))
        .parent()
        .unwrap()
        .join("examples")
        .join(format!("originals{}", std::env::consts::EXE_SUFFIX));
    assert!(path.is_file(), "{} is not built", path.display());
    path
}

fn measure(dir: &Path, work: &Path) -> Output {
    Command::new(example())
        .args([dir, work])
        .env("RECORDS", "10")
        .env("TIMES", "3")
        .output()
        .unwrap()
}

/// The lines that say bytes and no time.
fn bytes(ran: &Output) -> Vec<String> {
    assert!(ran.status.success(), "{ran:?}");
    String::from_utf8(ran.stdout.clone())
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("files") || l.starts_with("distinct") || l.contains(": file "))
        .map(str::to_string)
        .collect()
}

#[test]
fn what_it_writes_is_not_measured() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("out/work-not")).unwrap();
    std::fs::write(dir.join("short.txt"), "a zebra\n").unwrap();
    // a directory whose name only begins as that of the indexes
    std::fs::write(dir.join("out/work-not/long.txt"), "line\n".repeat(40_000)).unwrap();
    let work = dir.join("out/work");
    let first = measure(&dir, &work);
    let once = bytes(&first);
    assert_eq!(once[0], "files 2, bytes 200008");
    assert!(work.join("version-2").is_file());
    assert_eq!(bytes(&measure(&dir, &work)), once);
    let out = String::from_utf8(first.stdout).unwrap();
    assert!(
        out.contains("version 1: a read of 65536 bytes of 200000, as it is"),
        "{out}"
    );

    // a file that is shorter than a read
    std::fs::remove_dir_all(dir.join("out/work-not")).unwrap();
    let ran = measure(&dir, &work);
    assert_eq!(bytes(&ran)[0], "files 1, bytes 8");
    let out = String::from_utf8(ran.stdout).unwrap();
    assert!(out.contains("a read of 8 bytes of 8, as it is"), "{out}");

    // the directory of the indexes itself
    for inner in [work.clone(), work.join("in")] {
        std::fs::create_dir_all(&inner).unwrap();
        assert_eq!(measure(&inner, &work).status.code(), Some(2));
    }
}

/// Places in a file of any length, also above 2 GiB.
#[test]
fn a_place_is_anywhere_in_a_long_file() {
    for n in [
        1u64,
        1000,
        1 << 31,
        (1 << 31) + 1,
        5 << 32,
        1 << 50,
        u64::MAX,
    ] {
        let mut numbers = originals::Numbers::new(2);
        let mut tenths = [0u32; 10];
        for _ in 0..1000 {
            let at = numbers.below(n);
            assert!(at < n);
            tenths[(u128::from(at) * 10 / u128::from(n)) as usize] += 1;
        }
        if n >= 10 {
            assert!(
                tenths.iter().all(|t| (50..200).contains(t)),
                "{n}: {tenths:?}"
            );
        }
    }
}
