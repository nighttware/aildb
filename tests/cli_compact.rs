//! `aildb compact`: the file written again without what was taken out.

mod common;

use aildb::format::record::ValueRef;
use aildb::store::{Index, Writer};
use common::{Maker, aildb, on, write};

#[test]
fn what_was_taken_out_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 4, true).segment("b", 3, false).root();
    m.segments[0].removed = vec![(1, 2)];
    m.segments.remove(1);
    m.root();
    m.segment("c", 2, true).root();
    m.segment("lost", 5, true); // what an interrupted writer left
    let path = m.write(dir.path(), "i");
    {
        let mut w = Writer::append(&path).unwrap();
        w.sections().insert("config".into(), b"kept".to_vec());
        w.publish().unwrap();
        drop(w);
    }
    let before = std::fs::metadata(&path).unwrap().len();

    let r = on("compact", &path);
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    let after = std::fs::metadata(&path).unwrap().len();
    assert_eq!(
        r.out,
        format!("{{\"records\":4,\"bytes_before\":{before},\"bytes_after\":{after}}}\n")
    );
    assert!(after < before);

    let index = Index::open(&path).unwrap();
    let report = index.verify().unwrap();
    assert_eq!(
        (
            report.records,
            report.removed,
            report.segments,
            report.sequence,
            report.tail
        ),
        (4, 0, 1, 1, 0)
    );
    assert_eq!(index.root().sections["config"], b"kept");
    let s = &index.segments()[0];
    let records = index.records(s).unwrap();
    let data = index.data(s).unwrap().unwrap();
    let vectors: Vec<f32> = aildb::format::bytes::f32s(index.vectors(s)).collect();
    // the order they had, each with its own vector, field and data
    for (i, (name, n)) in [("a0", 0), ("a3", 3), ("c0", 0), ("c1", 1)]
        .iter()
        .enumerate()
    {
        let r = records.get(i).unwrap();
        assert_eq!(r.name, *name);
        assert_eq!(r.field("n"), Some(ValueRef::Integer(*n)));
        assert_eq!(&vectors[i * 2..i * 2 + 2], &[*n as f32, 1.0]);
        assert_eq!(data.get(i).unwrap(), format!("data of {name}").as_bytes());
    }
    assert!(common::temporary(dir.path()).is_empty());
}

/// Two processes: this one has the file mapped while `aildb compact`,
/// another, puts a new file under its name. The reader keeps the file
/// it mapped, with the records that were taken out, on every system:
/// Windows too replaces a file that is mapped, by the rename that the
/// standard library asks for there.
#[test]
fn a_reader_keeps_the_file_it_mapped() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 300, true).segment("b", 200, true).root();
    m.segments[0].removed = vec![(10, 250)];
    m.root();
    let path = m.write(dir.path(), "i");
    let old = Index::open(&path).unwrap();
    let before = old.verify().unwrap();
    assert_eq!((before.records, before.removed), (250, 250));

    for _ in 0..2 {
        // the second time the file that is replaced is one that a
        // compaction wrote
        let r = on("compact", &path);
        assert_eq!(r.err, "");
        assert_eq!(r.code, Some(0));
        // every byte of the old file is read again through the mapping
        assert_eq!(old.verify().unwrap(), before);
        let s = &old.segments()[0];
        assert_eq!(old.records(s).unwrap().get(299).unwrap().name, "a299");
        assert_eq!(
            old.data(s).unwrap().unwrap().get(11).unwrap(),
            b"data of a11"
        );
    }
    // and whoever opens the name has the new one
    let new = Index::open(&path).unwrap();
    let after = new.verify().unwrap();
    assert_eq!(
        (after.records, after.removed, after.segments, after.sequence),
        (250, 0, 1, 1)
    );
    assert!(after.bytes < before.bytes);
    assert_eq!(
        new.records(&new.segments()[0])
            .unwrap()
            .get(10)
            .unwrap()
            .name,
        "a260"
    );
    drop((old, new));
    let mut left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["i", "i.lock"]);
}

#[test]
fn an_index_left_with_no_records() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 2, false).root();
    m.segments.clear();
    m.root();
    let path = m.write(dir.path(), "i");
    let r = on("compact", &path);
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.out,
        format!(
            "{{\"records\":0,\"bytes_before\":{},\"bytes_after\":88}}\n",
            m.bytes.len()
        )
    );
    assert_eq!(on("check", &path).code, Some(0));
}

#[test]
fn a_file_that_is_not_valid_is_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, false).root();
    m.bytes[64 + 16 + 2 * 24 + 3] ^= 1; // a byte of a vector
    let path = m.write(dir.path(), "i");
    let r = on("compact", &path);
    assert_eq!(r.code, Some(3));
    assert_eq!(r.out, "");
    assert_eq!(
        r.err,
        "aildb: a part of the segment 0 has another CRC-32 than its head says\n"
    );
    assert_eq!(std::fs::read(&path).unwrap(), m.bytes);
}

#[test]
fn a_second_writer_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, false).root();
    let path = m.write(dir.path(), "i");
    let held = Writer::append(&path).unwrap();
    let r = on("compact", &path);
    assert_eq!(r.code, Some(5));
    assert_eq!(
        r.err,
        format!("aildb: another process is writing {}\n", path.display())
    );
    drop(held);
    assert_eq!(on("compact", &path).code, Some(0));
}

/// The executable that is distributed has no stop point: the variable
/// that names one changes nothing.
#[cfg(not(feature = "failpoints"))]
#[test]
fn no_stop_point_without_the_feature() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 2, false).root();
    let path = m.write(dir.path(), "i");
    for point in ["segments-synced", "root-written", "file-synced", "renamed"] {
        let r = common::aildb_env(
            &["compact".as_ref(), path.as_os_str()],
            &[("AILDB_STOP", point)],
        );
        assert_eq!(r.code, Some(0), "{point}");
    }
}

/// An index whose name is the one of another with `.tmp` after it, and
/// with the names of the files that hold the records: none of them is
/// the writer's, in a build, in one over an index and in a compaction.
#[test]
fn what_lies_beside_an_index_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 3, true).root();
    let beside = ["tmp", "tmp.of", "tmp.order", "tmp.records", "tmp.vectors"];
    for name in beside {
        m.write(dir.path(), &format!("i.{name}"));
    }
    let rows = write(
        dir.path(),
        "rows.jsonl",
        b"{\"name\":\"x\",\"vector\":[1,0]}\n{\"name\":\"y\",\"vector\":[0,1]}\n",
    );
    let path = dir.path().join("i");
    let build = |path: &std::path::Path| {
        let r = aildb(&[
            "build".as_ref(),
            path.as_os_str(),
            "-r".as_ref(),
            rows.as_os_str(),
            "-g".as_ref(),
            "1".as_ref(),
        ]);
        assert_eq!(r.code, Some(0), "{}", r.err);
    };
    build(&path);
    build(&path);
    assert_eq!(on("compact", &path).code, Some(0));
    // a name to which the system lets no more be added than `.lock`
    let long = dir.path().join("n".repeat(250));
    build(&long);
    build(&long);
    assert_eq!(on("compact", &long).code, Some(0));
    for name in beside {
        let file = dir.path().join(format!("i.{name}"));
        assert_eq!(std::fs::read(&file).unwrap(), m.bytes, "{name}");
    }
    assert!(common::temporary(dir.path()).is_empty());
}

#[test]
fn what_an_index_keeps_is_compressed_when_it_is_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Maker::new();
    m.segment("a", 4, true).root();
    let path = m.write(dir.path(), "i");
    let mut w = Writer::append(&path).unwrap();
    for name in ["a", "b"] {
        w.attach(name, 9000, &mut &[7u8; 9000][..]).unwrap();
    }
    w.publish().unwrap();
    drop(w);
    let check = |want: &str| {
        let r = on("check", &path);
        assert_eq!(r.code, Some(0), "{}", r.err);
        assert!(r.out.contains(want), "{}", r.out);
    };
    assert_eq!(on("compact", &path).code, Some(0));
    check("{\"version\":1,");
    check("\"attachments\":2,\"attached\":18000,\"stored\":18000,");
    let before = std::fs::metadata(&path).unwrap().len();
    let r = aildb(&["compact".as_ref(), path.as_os_str(), "--compress".as_ref()]);
    let after = std::fs::metadata(&path).unwrap().len();
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(
        r.out,
        format!("{{\"records\":4,\"bytes_before\":{before},\"bytes_after\":{after}}}\n")
    );
    assert!(after < before - 17_000);
    check("{\"version\":2,");
    let stored = Index::open(&path).unwrap().attachments()["a"].stored;
    check(&format!("\"attached\":18000,\"stored\":{stored},"));
    // and it stays so
    assert_eq!(on("compact", &path).code, Some(0));
    check("{\"version\":2,");
}
