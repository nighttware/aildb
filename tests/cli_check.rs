//! `aildb check`: the line of a file it accepts, and the status and
//! the line of each way a file is not valid or cannot be read.

mod common;

use common::{Maker, on, write};

#[test]
fn a_valid_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, true).segment("b", 2, false);
    m.segments[0].removed = vec![(1, 1)];
    m.root();
    let r = on("check", &m.write(dir.path(), "i"));
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.out,
        format!(
            "{{\"version\":1,\"dimension\":2,\"measure\":\"l2\",\"records\":4,\"removed\":1,\
             \"segments\":2,\"groups\":0,\"int8\":0,\"sequence\":1,\"bytes\":{},\"tail\":0,\"sections\":{{}},\
             \"attachments\":0,\"attached\":0,\"stored\":0,\"detached\":0}}\n",
            m.bytes.len()
        )
    );
}

#[test]
fn bytes_after_the_root_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.root();
    let len = m.bytes.len();
    m.segment("lost", 4, false);
    let r = on("check", &m.write(dir.path(), "i"));
    assert_eq!(r.code, Some(0));
    assert!(r.out.contains(&format!(
        "\"bytes\":{len},\"tail\":{},",
        m.bytes.len() - len
    )));
    assert!(r.out.contains("\"records\":0,"));
}

#[test]
fn files_that_are_not_valid() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, true).root();
    let good = m.bytes.clone();
    let mut cases: Vec<(Vec<u8>, &str)> = vec![
        (Vec::new(), "the file is shorter than a header"),
        (good[..40].to_vec(), "the file has no root"),
        (
            b"words, and enough of them to be longer than a header".to_vec(),
            "the file does not start as an index of aildb",
        ),
    ];
    let mut b = good.clone();
    b[9] = 1; // the version 257
    cases.push((
        b,
        "the file has the version 257, and this aildb reads the versions 1 and 2",
    ));
    let mut b = good.clone();
    b[200] ^= 4; // a byte of the records part
    cases.push((
        b,
        "a part of the segment 0 has another CRC-32 than its head says",
    ));
    for (bytes, want) in cases {
        let r = on("check", &write(dir.path(), "bad", &bytes));
        assert_eq!(r.code, Some(3), "{want}");
        assert_eq!(r.out, "");
        assert_eq!(r.err, format!("aildb: {want}\n"));
    }
}

#[test]
fn files_that_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let none = dir.path().join("none");
    let r = on("check", &none);
    assert_eq!(r.code, Some(4));
    assert_eq!(r.out, "");
    assert!(
        r.err
            .starts_with(&format!("aildb: cannot open {}: ", none.display())),
        "{}",
        r.err
    );
}
