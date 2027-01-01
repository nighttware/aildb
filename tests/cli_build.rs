//! `aildb build`: an index written from records of JSON and their
//! vectors, and each input it refuses.

mod common;

use std::ffi::OsStr;
use std::path::Path;

use aildb::format::bytes::f32s;
use aildb::format::record::ValueRef;
use aildb::store::Index;
use common::{Ran, aildb, on, write};

fn build(dir: &Path, records: &str, more: &[&str]) -> Ran {
    let records = write(dir, "records.jsonl", records.as_bytes());
    let out = dir.join("i");
    let mut args: Vec<&OsStr> = vec![
        "build".as_ref(),
        out.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
    ];
    args.extend(more.iter().map(OsStr::new));
    aildb(&args)
}

const THREE: &str = r#"{"name":"a","vector":[3,4],"fields":{"lang":"rust","start":1,"weight":0.5},"data":"first"}
{"name":"b","vector":[0,-2]}
{"name":"çé","vector":[1e-3,1],"fields":{},"data":""}
"#;

#[test]
fn vectors_in_the_records_are_normalized_for_the_cosine() {
    let dir = tempfile::tempdir().unwrap();
    let r = build(dir.path(), THREE, &[]);
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    let path = dir.path().join("i");
    let len = std::fs::metadata(&path).unwrap().len();
    assert_eq!(
        r.out,
        format!("{{\"records\":3,\"dimension\":2,\"measure\":\"cosine\",\"bytes\":{len}}}\n")
    );
    assert_eq!(on("check", &path).code, Some(0));
    let index = Index::open(&path).unwrap();
    let s = &index.segments()[0];
    let v: Vec<f32> = f32s(index.vectors(s)).collect();
    // each element divided by the length, computed here in binary64
    let unit = |x: f64, y: f64| {
        let len = (x * x + y * y).sqrt();
        [(x / len) as f32, (y / len) as f32]
    };
    assert_eq!(&v[0..2], &[0.6, 0.8]);
    assert_eq!(&v[2..4], &[0.0, -1.0]);
    assert_eq!(&v[4..6], &unit(1e-3f32 as f64, 1.0));
    let records = index.records(s).unwrap();
    let a = records.get(0).unwrap();
    assert_eq!(a.name, "a");
    assert_eq!(a.field("lang"), Some(ValueRef::Text("rust")));
    assert_eq!(a.field("start"), Some(ValueRef::Integer(1)));
    assert_eq!(a.field("weight"), Some(ValueRef::Real(0.5)));
    assert_eq!(records.get(2).unwrap().name, "çé");
    let data = index.data(s).unwrap().unwrap();
    assert_eq!(data.get(0).unwrap(), b"first");
    assert_eq!(data.get(1).unwrap(), b"");
}

#[test]
fn vectors_as_a_file_are_stored_as_they_are_for_l2_and_dot() {
    for measure in ["l2", "dot"] {
        let dir = tempfile::tempdir().unwrap();
        let mut raw = Vec::new();
        for x in [3.0f32, 4.0, 0.0, 0.0, -1.5, 2.25] {
            raw.extend_from_slice(&x.to_le_bytes());
        }
        let vectors = write(dir.path(), "v.bin", &raw);
        let records = "{\"name\":\"a\"}\n{\"name\":\"zero\"}\n{\"name\":\"c\"}\n";
        let r = build(
            dir.path(),
            records,
            &["-v", vectors.to_str().unwrap(), "-d", "2", "-m", measure],
        );
        assert_eq!(r.err, "");
        assert_eq!(r.code, Some(0));
        assert!(r.out.contains(&format!("\"measure\":\"{measure}\"")));
        let path = dir.path().join("i");
        assert_eq!(on("check", &path).code, Some(0));
        let index = Index::open(&path).unwrap();
        let s = &index.segments()[0];
        assert_eq!(index.vectors(s), &raw[..]);
        assert!(index.data(s).unwrap().is_none());
    }
}

#[test]
fn no_records_with_a_dimension_is_an_empty_index() {
    let dir = tempfile::tempdir().unwrap();
    let r = build(dir.path(), "", &["-d", "5"]);
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.out,
        "{\"records\":0,\"dimension\":5,\"measure\":\"cosine\",\"bytes\":88}\n"
    );
    let r = on("check", &dir.path().join("i"));
    assert!(r.out.contains("\"dimension\":5,"));
}

#[test]
fn a_new_index_replaces_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(build(dir.path(), THREE, &[]).code, Some(0));
    let r = build(dir.path(), "{\"name\":\"only\",\"vector\":[1,2,3]}\n", &[]);
    assert_eq!(r.code, Some(0));
    let r = on("check", &dir.path().join("i"));
    assert!(r.out.contains("\"dimension\":3,"), "{}", r.out);
    assert!(r.out.contains("\"records\":1,"));
}

#[test]
fn inputs_that_are_refused() {
    let cases: &[(&str, &[&str], &str)] = &[
        (
            "{\"name\":\"a\",\"vector\":[1,2]}\nnot json\n",
            &[],
            "line 2 of the records: not JSON, expected ident at line 1 column 2",
        ),
        ("[1,2]\n", &[], "line 1 of the records: not an object"),
        (
            "{\"vector\":[1]}\n",
            &[],
            "line 1 of the records: no \"name\"",
        ),
        (
            "{\"name\":7,\"vector\":[1]}\n",
            &[],
            "line 1 of the records: \"name\" is not a string",
        ),
        (
            "{\"name\":\"\",\"vector\":[1]}\n",
            &[],
            "line 1 of the records: a name of 0 bytes is not 1 to 65535",
        ),
        (
            "{\"name\":\"a\"}\n",
            &[],
            "line 1 of the records: no \"vector\"",
        ),
        (
            "{\"name\":\"a\",\"vector\":3}\n",
            &[],
            "line 1 of the records: \"vector\" is not an array",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1,\"x\"]}\n",
            &[],
            "line 1 of the records: an element of \"vector\" is not a number",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1,2]}\n{\"name\":\"b\",\"vector\":[1]}\n",
            &[],
            "line 2 of the records: a vector of 1 elements, not 2",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1,2]}\n",
            &["-d", "3"],
            "line 1 of the records: a vector of 2 elements, not 3",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1],\"fields\":[]}\n",
            &[],
            "line 1 of the records: \"fields\" is not an object",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1],\"fields\":{\"k\":true}}\n",
            &[],
            "line 1 of the records: the field \"k\" is neither a string nor a number",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1],\"fields\":{\"k\":18446744073709551615}}\n",
            &[],
            "line 1 of the records: the number of the field \"k\" is too large",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1],\"data\":5}\n",
            &[],
            "line 1 of the records: \"data\" is not a string",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1],\"extra\":5}\n",
            &[],
            "line 1 of the records: \"extra\" is no member of a record",
        ),
        (
            "{\"name\":\"a\",\"vector\":[0,0]}\n",
            &[],
            "record 1: a vector of the length 0 has no direction to compare",
        ),
        (
            "{\"name\":\"a\",\"vector\":[1]}\n{\"name\":\"b\",\"vector\":[1e39]}\n",
            &["-m", "l2"],
            "record 2: a vector has an element that is not finite",
        ),
        (
            "",
            &[],
            "an index of no records needs the dimension to be given",
        ),
        ("", &["-d", "0"], "the dimension 0 is not 1 to 65536"),
        (
            "",
            &["-d", "65537"],
            "the dimension 65537 is not 1 to 65536",
        ),
    ];
    for (records, more, want) in cases {
        let dir = tempfile::tempdir().unwrap();
        let old = write(dir.path(), "i", b"what was there");
        let r = build(dir.path(), records, more);
        assert_eq!(r.err, format!("aildb: {want}\n"));
        assert_eq!(r.code, Some(3), "{want}");
        assert_eq!(r.out, "");
        // the name has what it had, and nothing is left beside it
        assert_eq!(std::fs::read(&old).unwrap(), b"what was there");
        assert!(common::temporary(dir.path()).is_empty());
    }
}

#[test]
fn a_file_of_vectors_that_does_not_fit() {
    let dir = tempfile::tempdir().unwrap();
    let v = write(dir.path(), "v.bin", &[0u8; 12]);
    let v = v.to_str().unwrap();
    let one = "{\"name\":\"a\"}\n";
    let r = build(dir.path(), one, &["-v", v, "-d", "2"]);
    assert_eq!(r.code, Some(3));
    assert_eq!(
        r.err,
        "aildb: 3 elements of vectors are not 1 vectors of the dimension 2\n"
    );
    let r = build(dir.path(), one, &["-v", v]);
    assert_eq!(r.code, Some(2));
    assert_eq!(
        r.err,
        "aildb: vectors that are given as a file need the dimension\n"
    );
    let r = build(
        dir.path(),
        "{\"name\":\"a\",\"vector\":[1,2,3]}\n",
        &["-v", v, "-d", "3"],
    );
    assert_eq!(r.code, Some(3));
    assert_eq!(
        r.err,
        "aildb: line 1 of the records: a \"vector\", when the vectors are given as a file\n"
    );
    let odd = write(dir.path(), "odd.bin", &[0u8; 7]);
    let r = build(dir.path(), one, &["-v", odd.to_str().unwrap(), "-d", "1"]);
    assert_eq!(r.code, Some(3));
    assert_eq!(
        r.err,
        "aildb: the 7 bytes of the vectors are no multiple of 4\n"
    );
    let r = build(dir.path(), one, &["-v", "none.bin", "-d", "1"]);
    assert_eq!(r.code, Some(4));
    let r = build(dir.path(), one, &["-m", "manhattan"]);
    assert_eq!(r.code, Some(2));
    assert!(
        r.err.contains("the measures are cosine, l2 and dot"),
        "{}",
        r.err
    );
}

#[test]
fn check_refuses_a_cosine_vector_that_is_not_of_the_length_1() {
    // a file of the measure l2 with the header of the cosine: the
    // header is 32 bytes, its measure at 16 and its sum at 24
    let dir = tempfile::tempdir().unwrap();
    let r = build(
        dir.path(),
        "{\"name\":\"a\",\"vector\":[0.6,0.8]}\n{\"name\":\"b\",\"vector\":[3,4]}\n",
        &["-m", "l2"],
    );
    assert_eq!(r.code, Some(0));
    let path = dir.path().join("i");
    let mut b = std::fs::read(&path).unwrap();
    b[16] = 0;
    let sum = aildb::format::bytes::crc(&b[..24]);
    b[24..28].copy_from_slice(&sum.to_le_bytes());
    std::fs::write(&path, &b).unwrap();
    let r = on("check", &path);
    assert_eq!(r.code, Some(3));
    assert_eq!(
        r.err,
        "aildb: the vector of the record 1 of the segment 0 has not the length 1\n"
    );
}
