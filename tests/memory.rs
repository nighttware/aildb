//! `aildb compact` and `aildb build` under a limit of the memory of
//! their data that is below the bytes of the vectors, and below the
//! names, the fields and the data of the records too: they keep
//! nothing of a record in memory. Linux, where a shell sets that
//! limit.
#![cfg(target_os = "linux")]

mod common;

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use aildb::store::Index;
use common::aildb;

const RECORDS: usize = 40_000;
const DIMENSION: usize = 256;
/// The limit, in units of 1024 bytes: less than half of the vectors.
const LIMIT: usize = 16_000;
const _: () = assert!(RECORDS * DIMENSION * 4 > 2 * LIMIT * 1024);
/// The bytes of the text of a field and of the data of a record:
/// those of all records are more than the limit, each of the two.
const TEXT: usize = 420;
const _: () = assert!(RECORDS * TEXT > LIMIT * 1024);

/// The records and the vectors of an input of `build`, in files of
/// `dir`: the paths of the two. Every eighth record has a field of a
/// key that the first has not, so that the keys are not first seen in
/// their order.
fn input(dir: &Path) -> (PathBuf, PathBuf) {
    let (records, vectors) = (dir.join("r"), dir.join("v"));
    let mut r = std::io::BufWriter::new(std::fs::File::create(&records).unwrap());
    let mut v = std::io::BufWriter::new(std::fs::File::create(&vectors).unwrap());
    let mut x = 1u32;
    let long = "t".repeat(TEXT - 12);
    for i in 0..RECORDS {
        let more = match i % 8 {
            7 => ",\"a\":1",
            _ => "",
        };
        writeln!(
            r,
            "{{\"name\":\"r{i}\",\"fields\":{{\"text\":\"{long} of {i:07}\",\"n\":{i}{more}}},\"data\":\"{long} of {i:07}\"}}"
        )
        .unwrap();
        for _ in 0..DIMENSION {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let e = (x >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            v.write_all(&e.to_le_bytes()).unwrap();
        }
    }
    (records, vectors)
}

/// `aildb` with `args`, with `limit` for the memory of its data.
fn limited(limit: usize, args: &[&OsStr]) -> Output {
    Command::new("sh")
        .arg("-c")
        .arg(format!("ulimit -d {limit} && exec \"$0\" \"$@\""))
        .arg(env!("CARGO_BIN_EXE_aildb"))
        .args(args)
        .env("RAYON_NUM_THREADS", "2")
        .output()
        .unwrap()
}

/// The names of the files of `dir` but the locks, in their order.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| !n.ends_with(".lock"))
        .collect();
    names.sort();
    names
}

/// `aildb build` with the arguments `more`, once without a limit and
/// once with `LIMIT`: the two print the same and write the same file,
/// which `check` accepts.
fn built_alike(dir: &Path, name: &str, more: &[&OsStr]) {
    let (free, tight) = (
        dir.join(format!("{name}.free")),
        dir.join(format!("{name}.tight")),
    );
    let args = |path: &Path| -> Vec<OsString> {
        let mut all: Vec<OsString> = vec!["build".into(), path.into()];
        all.extend(more.iter().map(OsString::from));
        all
    };
    let all = args(&free);
    let all: Vec<&OsStr> = all.iter().map(OsString::as_os_str).collect();
    let built = aildb(&all);
    assert_eq!((built.code, built.err.as_str()), (Some(0), ""), "{name}");
    let all = args(&tight);
    let all: Vec<&OsStr> = all.iter().map(OsString::as_os_str).collect();
    let out = limited(LIMIT, &all);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{name}");
    assert_eq!(out.status.code(), Some(0), "{name}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), built.out, "{name}");
    assert!(
        std::fs::read(&tight).unwrap() == std::fs::read(&free).unwrap(),
        "{name}"
    );
    let report = Index::open(&tight).unwrap().verify().unwrap();
    assert!(report.records > 0, "{name}");
    std::fs::remove_file(&free).unwrap();
    std::fs::remove_file(&tight).unwrap();
}

#[test]
fn a_compaction_holds_nothing_of_a_record() {
    let dir = tempfile::tempdir().unwrap();
    let (records, vectors) = input(dir.path());
    let dimension = DIMENSION.to_string();
    for (name, more) in [
        ("plain", &["--int8"][..]),
        ("groups", &["--int8", "-g", "4"]),
    ] {
        let path = dir.path().join(name);
        let mut args: Vec<&OsStr> = vec![
            "build".as_ref(),
            path.as_os_str(),
            "-r".as_ref(),
            records.as_os_str(),
            "-v".as_ref(),
            vectors.as_os_str(),
            "-d".as_ref(),
            dimension.as_ref(),
        ];
        args.extend(more.iter().map(OsStr::new));
        let built = aildb(&args);
        assert_eq!((built.code, built.err.as_str()), (Some(0), ""), "{name}");
        let before = std::fs::metadata(&path).unwrap().len();

        let out = limited(LIMIT, &["compact".as_ref(), path.as_os_str()]);
        assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{name}");
        assert_eq!(out.status.code(), Some(0), "{name}");
        let after = std::fs::metadata(&path).unwrap().len();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            format!(
                "{{\"records\":{RECORDS},\"bytes_before\":{before},\"bytes_after\":{after}}}\n"
            ),
            "{name}"
        );
        let report = Index::open(&path).unwrap().verify().unwrap();
        assert_eq!((report.records, report.segments), (RECORDS as u64, 1));
        std::fs::remove_file(&path).unwrap();
    }
    // nothing that a build or a compaction kept beside the index is
    // left
    assert_eq!(files(dir.path()), ["r", "v"]);
}

#[test]
fn a_compaction_of_one_segment_writes_the_file_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (records, vectors) = input(dir.path());
    let path = dir.path().join("i");
    let dimension = DIMENSION.to_string();
    let built = aildb(&[
        "build".as_ref(),
        path.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
        "-v".as_ref(),
        vectors.as_os_str(),
        "-d".as_ref(),
        dimension.as_ref(),
        "--int8".as_ref(),
    ]);
    assert_eq!((built.code, built.err.as_str()), (Some(0), ""));
    let before = std::fs::read(&path).unwrap();
    let out = limited(LIMIT, &["compact".as_ref(), path.as_os_str()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(std::fs::read(&path).unwrap() == before);
}

#[test]
fn a_build_holds_nothing_of_a_record() {
    let dir = tempfile::tempdir().unwrap();
    let (records, vectors) = input(dir.path());
    let dimension = DIMENSION.to_string();
    let given: Vec<&OsStr> = vec![
        "-r".as_ref(),
        records.as_os_str(),
        "-v".as_ref(),
        vectors.as_os_str(),
        "-d".as_ref(),
        dimension.as_ref(),
        "--int8".as_ref(),
    ];
    for (name, more) in [
        // vectors that are stored as they are given
        ("dot", &["-m", "dot"][..]),
        ("dot-groups", &["-m", "dot", "-g", "4"]),
        // and vectors that are all changed, to have the length 1
        ("cosine", &["-m", "cosine"]),
        ("cosine-groups", &["-m", "cosine", "-g", "4"]),
    ] {
        let mut all = given.clone();
        all.extend(more.iter().map(OsStr::new));
        built_alike(dir.path(), name, &all);
    }
    assert_eq!(files(dir.path()), ["r", "v"]);
}

#[test]
fn a_build_holds_no_vector_that_a_record_gives() {
    // fewer records of more dimensions, so that their lines are parsed
    // in little time: the vectors are still more than the limit
    const RECORDS: usize = 9_000;
    const DIMENSION: usize = 512;
    const _: () = assert!(RECORDS * DIMENSION * 4 > LIMIT * 1024);
    let dir = tempfile::tempdir().unwrap();
    let records = dir.path().join("r");
    {
        let mut r = std::io::BufWriter::new(std::fs::File::create(&records).unwrap());
        let mut x = 1u32;
        for i in 0..RECORDS {
            write!(r, "{{\"name\":\"r{i}\",\"vector\":[").unwrap();
            for j in 0..DIMENSION {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let comma = if j == 0 { "" } else { "," };
                // eighths, which few digits write
                write!(r, "{comma}{}", ((x >> 24) % 17) as f32 / 8.0 - 1.0).unwrap();
            }
            writeln!(r, "]}}").unwrap();
        }
    }
    for (name, more) in [("l2", &["-m", "l2"][..]), ("cosine", &["-g", "3"])] {
        let mut all: Vec<&OsStr> = vec!["-r".as_ref(), records.as_os_str()];
        all.extend(more.iter().map(OsStr::new));
        built_alike(dir.path(), name, &all);
    }
    assert_eq!(files(dir.path()), ["r"]);
}

/// Attachments of more bytes than the limit, compressed, looked at,
/// given back and written to a file again.
#[test]
fn a_compression_holds_a_frame_and_not_a_file() {
    use aildb::format::{Header, Measure};
    const LINES: usize = 6_000_000;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let text = dir.path().join("t");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&text).unwrap());
    for i in 0..LINES {
        writeln!(out, "line {i:09}").unwrap();
    }
    out.flush().unwrap();
    drop(out);
    let len = std::fs::metadata(&text).unwrap().len();
    assert!(len > 4 * LIMIT as u64 * 1024);
    let header = Header::new(3, Measure::Dot).unwrap();
    let mut w = aildb::store::Writer::create(&path, header).unwrap();
    for name in ["a", "b"] {
        let mut from = std::fs::File::open(&text).unwrap();
        w.attach(name, len, &mut from).unwrap();
    }
    w.publish().unwrap();
    drop(w);
    for args in [
        &["compact".as_ref(), path.as_os_str(), "--compress".as_ref()][..],
        &["check".as_ref(), path.as_os_str()],
        &["compact".as_ref(), path.as_os_str()],
    ] {
        let out = limited(LIMIT, args);
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        assert_eq!(out.status.code(), Some(0));
    }
    let index = Index::open(&path).unwrap();
    let report = index.verify().unwrap();
    assert_eq!((report.version, report.attached), (2, 2 * len));
    assert!(report.stored < len / 2);
    let mut want = std::io::BufReader::new(std::fs::File::open(&text).unwrap());
    let payload = index.attachment("b").unwrap().unwrap();
    let (mut pieces, mut part) = (payload.pieces(), Vec::new());
    while let Some(piece) = pieces.next_piece().unwrap() {
        part.resize(piece.len(), 0);
        std::io::Read::read_exact(&mut want, &mut part).unwrap();
        assert!(part == piece);
    }
    assert_eq!(files(dir.path()), ["i", "t"]);
}
