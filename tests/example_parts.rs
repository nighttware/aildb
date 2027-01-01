//! What `examples/parts.rs` prints of an index: every byte of the
//! file once, whatever it is, and the originals it keeps.

use std::path::{Path, PathBuf};
use std::process::Command;

use aildb::format::bytes::put_f32s;
use aildb::format::record::Record;
use aildb::format::{Header, Measure};
use aildb::store::{NewSegment, Writer};

/// The example `name`, as `cargo test` builds it beside the executable.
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

fn add(w: &mut Writer, n: usize) {
    let mut vectors = Vec::new();
    for i in 0..n {
        put_f32s(&mut vectors, &[i as f32, 1.0, -1.0]);
    }
    let records: Vec<Record> = (0..n).map(|i| Record::new(format!("r{i}"))).collect();
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &records,
        data: None,
        integers: false,
        groups: None,
    })
    .unwrap();
}

#[test]
fn every_byte_of_the_file_is_counted_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, Header::new(3, Measure::Dot).unwrap()).unwrap();
    add(&mut w, 2);
    add(&mut w, 3);
    for (name, bytes) in [
        ("docs/a.TXT", &b"the same"[..]),
        ("b.txt", b"the same"),
        (".hidden", b"another"),
        ("gone.bin", &[7; 100]),
    ] {
        w.attach(name, bytes.len() as u64, &mut &bytes[..]).unwrap();
    }
    w.publish().unwrap();
    // a segment and an attachment that the next root does not name
    w.remove(0, 0, 2).unwrap();
    w.detach("gone.bin");
    w.publish().unwrap();
    drop(w);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"tail!");
    std::fs::write(&path, &bytes).unwrap();

    let ran = Command::new(example("parts")).arg(&path).output().unwrap();
    assert!(ran.status.success(), "{ran:?}");
    let out = String::from_utf8(ran.stdout).unwrap();
    let of = |name: &str| -> u64 {
        let line = out
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(' '));
        line.unwrap_or_else(|| panic!("no {name} in {out}"))
            .parse()
            .unwrap()
    };
    assert_eq!(of("vectors"), 3 * 3 * 4);
    assert_eq!(of("attachments"), 8 + 8 + 7);
    assert_eq!(of("zeros after attachments"), 1);
    assert_eq!(of("attachments not in use"), 104);
    assert!(of("segments not in use") > 2 * 3 * 4);
    assert_eq!(of("tail"), 5);
    // the header of the file, and two segments, four attachments and
    // two roots
    assert_eq!(of("headers"), 32 * 9);
    let before = out.split("file ").next().unwrap();
    let sum: u64 = before
        .lines()
        .map(|l| l.rsplit(' ').next().unwrap().parse::<u64>().unwrap())
        .sum();
    assert_eq!(sum, bytes.len() as u64, "{out}");
    assert_eq!(of("file"), bytes.len() as u64);
    assert!(
        out.contains("originals 3, bytes 23, distinct 2, bytes 15\n"),
        "{out}"
    );
    assert!(out.contains("originals .none 1, bytes 7\n"), "{out}");
    assert!(out.contains("originals .txt 2, bytes 16\n"), "{out}");
}
