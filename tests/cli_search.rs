//! `aildb search`: the lines of a result, their order, ties, the
//! records that were taken out, and the queries it refuses.

mod common;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use aildb::format::bytes::put_f32s;
use aildb::format::record::Record;
use aildb::format::{Header, Measure};
use aildb::store::{NewSegment, Writer};
use common::{Ran, aildb, write};

fn search(file: &Path, more: &[&str]) -> Ran {
    let mut args: Vec<&OsStr> = vec!["search".as_ref(), file.as_os_str()];
    args.extend(more.iter().map(OsStr::new));
    aildb(&args)
}

fn built(dir: &Path, measure: &str, records: &str) -> PathBuf {
    let records = write(dir, "r.jsonl", records.as_bytes());
    let out = dir.join("i");
    let r = aildb(&[
        "build".as_ref(),
        out.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
        "-m".as_ref(),
        measure.as_ref(),
    ]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    out
}

/// Vectors of whole numbers, whose products and distances binary32
/// has exactly.
const WHOLE: &str = r#"{"name":"east","vector":[4,0],"fields":{"n":1,"lang":"rust"},"data":"the east"}
{"name":"north","vector":[0,3]}
{"name":"far","vector":[-6,-8],"data":"far away"}
{"name":"east again","vector":[4,0]}
{"name":"origin","vector":[0,0]}
"#;

#[test]
fn the_distance_nearest_first() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(dir.path(), "l2", WHOLE);
    let r = search(&file, &["-x", "0,0", "--data"]);
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.out,
        r#"{"rank":1,"score":0,"name":"origin","fields":{},"data":""}
{"rank":2,"score":3,"name":"north","fields":{},"data":""}
{"rank":3,"score":4,"name":"east","fields":{"lang":"rust","n":1},"data":"the east"}
{"rank":4,"score":4,"name":"east again","fields":{},"data":""}
{"rank":5,"score":10,"name":"far","fields":{},"data":"far away"}
"#
    );
}

#[test]
fn the_product_highest_first_and_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(dir.path(), "dot", WHOLE);
    let r = search(&file, &["-x", "1, 0.5", "-k", "3"]);
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.out,
        r#"{"rank":1,"score":4,"name":"east","fields":{"lang":"rust","n":1}}
{"rank":2,"score":4,"name":"east again","fields":{}}
{"rank":3,"score":1.5,"name":"north","fields":{}}
"#
    );
    // a product of -0 and one of +0 are one score: the earlier record
    // of the two is first
    let file = built(
        dir.path(),
        "dot",
        "{\"name\":\"minus\",\"vector\":[-1,0]}\n{\"name\":\"plus\",\"vector\":[1,0]}\n",
    );
    let r = search(&file, &["-x", "0,5"]);
    assert_eq!(
        r.out,
        "{\"rank\":1,\"score\":0,\"name\":\"minus\",\"fields\":{}}\n\
         {\"rank\":2,\"score\":0,\"name\":\"plus\",\"fields\":{}}\n"
    );
}

#[test]
fn the_cosine_takes_a_query_of_any_length() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(
        dir.path(),
        "cosine",
        "{\"name\":\"x\",\"vector\":[2,0]}\n{\"name\":\"y\",\"vector\":[0,5]}\n{\"name\":\"-x\",\"vector\":[-1,0]}\n",
    );
    for q in ["1,0", "250,0", "0.001,0"] {
        let r = search(&file, &["-x", q]);
        assert_eq!(
            r.out,
            "{\"rank\":1,\"score\":1,\"name\":\"x\",\"fields\":{}}\n\
             {\"rank\":2,\"score\":0,\"name\":\"y\",\"fields\":{}}\n\
             {\"rank\":3,\"score\":-1,\"name\":\"-x\",\"fields\":{}}\n",
            "{q}"
        );
    }
}

#[test]
fn the_query_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(dir.path(), "l2", WHOLE);
    let mut raw = Vec::new();
    put_f32s(&mut raw, &[-6.0, -8.0]);
    let q = write(dir.path(), "q.bin", &raw);
    let r = search(&file, &["-q", q.to_str().unwrap(), "-k", "1"]);
    assert_eq!(
        r.out,
        "{\"rank\":1,\"score\":0,\"name\":\"far\",\"fields\":{}}\n"
    );
    // and on the standard input
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args([
            "search".as_ref(),
            file.as_os_str(),
            "-q".as_ref(),
            "-".as_ref(),
            "-k".as_ref(),
            "1".as_ref(),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), &raw).unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        "{\"rank\":1,\"score\":0,\"name\":\"far\",\"fields\":{}}\n"
    );
}

#[test]
fn segments_and_records_taken_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let segment = |w: &mut Writer, tag: &str, xs: &[f32]| {
        let mut vectors = Vec::new();
        let mut records = Vec::new();
        for (i, x) in xs.iter().enumerate() {
            put_f32s(&mut vectors, &[*x]);
            records.push(Record::new(format!("{tag}{i}")));
        }
        w.add(&NewSegment {
            vectors: &[&vectors],
            records: &records,
            data: None,
            integers: false,
            groups: None,
        })
        .unwrap();
    };
    let mut w = Writer::create(&path, Header::new(1, Measure::L2).unwrap()).unwrap();
    segment(&mut w, "a", &[1.0, 2.0, 3.0, 4.0]);
    segment(&mut w, "b", &[2.0, 9.0]);
    w.publish().unwrap();
    drop(w);
    let names = |r: &Ran| -> Vec<String> {
        r.out
            .lines()
            .map(|l| l.split('"').nth(7).unwrap().to_string())
            .collect()
    };
    // a2 before b0: equal distances, the earlier segment first
    let r = search(&path, &["-x", "2"]);
    assert_eq!(names(&r), ["a1", "b0", "a0", "a2", "a3", "b1"]);
    let mut w = Writer::append(&path).unwrap();
    w.remove(0, 1, 2).unwrap();
    segment(&mut w, "c", &[2.5]);
    w.publish().unwrap();
    drop(w);
    let r = search(&path, &["-x", "2"]);
    assert_eq!(names(&r), ["b0", "c0", "a0", "a3", "b1"]);
    // no data are kept: null
    let r = search(&path, &["-x", "2", "-k", "1", "--data"]);
    assert_eq!(
        r.out,
        "{\"rank\":1,\"score\":0,\"name\":\"b0\",\"fields\":{},\"data\":null}\n"
    );
}

#[test]
fn an_index_of_no_records_has_no_result() {
    let dir = tempfile::tempdir().unwrap();
    let records = write(dir.path(), "r", b"");
    let out = dir.path().join("i");
    let r = aildb(&[
        "build".as_ref(),
        out.as_os_str(),
        "-r".as_ref(),
        records.as_os_str(),
        "-d".as_ref(),
        "2".as_ref(),
    ]);
    assert_eq!(r.code, Some(0));
    let r = search(&out, &["-x", "1,2"]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (Some(0), "", ""));
}

#[test]
fn queries_that_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(
        dir.path(),
        "cosine",
        WHOLE.replace("[0,0]", "[1,1]").as_str(),
    );
    let odd = write(dir.path(), "odd", &[0u8; 6]);
    let cases: &[(&[&str], i32, &str)] = &[
        (
            &["-x", "1"],
            3,
            "the query has 1 elements and the index the dimension 2",
        ),
        (
            &["-x", "1,2,3"],
            3,
            "the query has 3 elements and the index the dimension 2",
        ),
        (
            &["-x", "0,0"],
            3,
            "the query: a vector of the length 0 has no direction to compare",
        ),
        (
            &["-x", "1,inf"],
            3,
            "the query: a vector has an element that is not finite",
        ),
        (&["-x", "1,x"], 2, "\"x\" in the query is not a number"),
        (
            &["-x", "1,2", "-k", "0"],
            2,
            "the number of results 0 is not 1 to 65536",
        ),
        (
            &["-x", "1,2", "-k", "65537"],
            2,
            "the number of results 65537 is not 1 to 65536",
        ),
        (
            &[],
            2,
            "a search needs a query: -q FILE, -x NUMBERS, --text WORDS or --image FILE",
        ),
        (
            &["-q", odd.to_str().unwrap()],
            3,
            "the 6 bytes of the query are no multiple of 4",
        ),
    ];
    for (args, code, want) in cases {
        let r = search(&file, args);
        assert_eq!(r.err, format!("aildb: {want}\n"));
        assert_eq!(r.code, Some(*code));
        assert_eq!(r.out, "");
    }
    assert_eq!(search(&file, &["-q", "none"]).code, Some(4));
    assert_eq!(
        search(&dir.path().join("none"), &["-x", "1,2"]).code,
        Some(4)
    );
    assert_eq!(search(&odd, &["-x", "1,2"]).code, Some(3));
    assert_eq!(search(&file, &["-x", "1,2", "-q", "f"]).code, Some(2));
    // a score that binary32 cannot hold
    let big = built(
        dir.path(),
        "dot",
        "{\"name\":\"a\",\"vector\":[3e38,3e38]}\n",
    );
    let r = search(&big, &["-x", "3e38,3e38"]);
    assert_eq!(r.code, Some(3));
    assert_eq!(
        r.err,
        "aildb: a score is not finite: the query or a vector is too large\n"
    );
}

#[test]
fn filters() {
    let dir = tempfile::tempdir().unwrap();
    let records = r#"{"name":"a","vector":[1],"fields":{"lang":"rust","start":1}}
{"name":"b","vector":[2],"fields":{"lang":"rust","start":50}}
{"name":"c","vector":[3],"fields":{"lang":"markdown","start":7}}
{"name":"d","vector":[4]}
"#;
    let file = built(dir.path(), "l2", records);
    let names = |more: &[&str]| -> String {
        let mut args = vec!["-x", "0"];
        args.extend_from_slice(more);
        let r = search(&file, &args);
        assert_eq!(r.code, Some(0), "{}", r.err);
        let names: Vec<&str> = r
            .out
            .lines()
            .map(|l| l.split('"').nth(7).unwrap())
            .collect();
        names.join(" ")
    };
    assert_eq!(names(&[]), "a b c d");
    assert_eq!(names(&["-f", "lang=rust"]), "a b");
    assert_eq!(names(&["-f", "lang=rust", "--filter", "start>10"]), "b");
    assert_eq!(names(&["-f", "start>=7", "-f", "start<=50"]), "b c");
    assert_eq!(names(&["-f", "lang^=mark"]), "c");
    assert_eq!(names(&["-f", "lang=go"]), "");
    // the limit counts the records that pass
    assert_eq!(names(&["-f", "start>1", "-k", "1"]), "b");
    let r = search(&file, &["-x", "0", "-f", "start>x"]);
    assert_eq!(r.code, Some(2));
    assert_eq!(
        r.err,
        "aildb: the filter \"start>x\" compares with what is not a number\n"
    );
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(dir.path(), "l2", WHOLE);
    let all = search(&file, &["-x", "1,1"]);
    assert_eq!(all.code, Some(0));
    for threads in ["1", "4"] {
        let r = search(&file, &["-x", "1,1", "-t", threads]);
        assert_eq!((r.code, &r.out), (Some(0), &all.out));
    }
}

#[test]
fn integers_of_8_bits_change_nothing_of_a_result() {
    let dir = tempfile::tempdir().unwrap();
    let records: String = (0..300)
        .map(|i| {
            let (x, y) = (
                (i * 37 % 101) as f32 / 50.0 - 1.0,
                (i * 53 % 89) as f32 / 44.0 - 1.0,
            );
            format!("{{\"name\":\"r{i}\",\"vector\":[{x},{y},0.25]}}\n")
        })
        .collect();
    let records = write(dir.path(), "r.jsonl", records.as_bytes());
    for measure in ["cosine", "l2", "dot"] {
        let build = |name: &str, more: &[&str]| -> PathBuf {
            let out = dir.path().join(name);
            let mut args: Vec<&OsStr> = vec![
                "build".as_ref(),
                out.as_os_str(),
                "-r".as_ref(),
                records.as_os_str(),
                "-m".as_ref(),
                measure.as_ref(),
            ];
            args.extend(more.iter().map(OsStr::new));
            assert_eq!(aildb(&args).code, Some(0));
            out
        };
        let plain = build("plain", &[]);
        let with = build("with", &["--int8"]);
        // a byte for each of the 900 elements, the scale, and a part
        // more in the head
        let len = |p: &Path| std::fs::metadata(p).unwrap().len();
        assert_eq!(len(&with), len(&plain) + 24 + 8 + 904);
        assert_eq!(common::on("check", &with).code, Some(0));
        let want = search(&plain, &["-x", "0.3,-0.2,1", "-k", "25"]);
        assert_eq!(want.out.lines().count(), 25);
        for more in [&[][..], &["--no-int8"], &["-t", "1"]] {
            let mut args = vec!["-x", "0.3,-0.2,1", "-k", "25"];
            args.extend_from_slice(more);
            let r = search(&with, &args);
            assert_eq!((r.code, &r.out), (Some(0), &want.out), "{measure} {more:?}");
        }
    }
}

#[test]
fn only_the_records_of_at_least_a_score() {
    let dir = tempfile::tempdir().unwrap();
    let file = built(
        dir.path(),
        "cosine",
        "{\"name\":\"x\",\"vector\":[2,0]}\n{\"name\":\"y\",\"vector\":[0,5]}\n{\"name\":\"-x\",\"vector\":[-1,0]}\n",
    );
    let x = "{\"rank\":1,\"score\":1,\"name\":\"x\",\"fields\":{}}\n";
    let y = "{\"rank\":2,\"score\":0,\"name\":\"y\",\"fields\":{}}\n";
    let minus = "{\"rank\":3,\"score\":-1,\"name\":\"-x\",\"fields\":{}}\n";
    // a record of the score that is asked for is one of at least it
    for (least, lines) in [
        ("-2", vec![x, y, minus]),
        ("-1", vec![x, y, minus]),
        ("-0.5", vec![x, y]),
        ("0", vec![x, y]),
        ("0.5", vec![x]),
        ("1", vec![x]),
    ] {
        let r = search(&file, &["-x", "1,0", "--min-score", least]);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{least}");
        assert_eq!(r.out, lines.concat(), "{least}");
    }
    // none is near enough: no line, which is no error
    let r = search(&file, &["-x", "1,0", "--min-score", "1.5"]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (Some(0), "", ""));
    // it is of the records that were found: the nearest are counted
    // first, and then those below the score are left out
    let r = search(&file, &["-x", "1,0", "-k", "1", "--min-score", "-1"]);
    assert_eq!(r.out, x);
    // the product has a least score as well
    let file = built(dir.path(), "dot", WHOLE);
    let r = search(&file, &["-x", "1, 0.5", "--min-score", "1.5"]);
    assert_eq!(
        r.out,
        r#"{"rank":1,"score":4,"name":"east","fields":{"lang":"rust","n":1}}
{"rank":2,"score":4,"name":"east again","fields":{}}
{"rank":3,"score":1.5,"name":"north","fields":{}}
"#
    );
    // a number that is none
    for least in ["nan", "inf"] {
        let r = search(&file, &["-x", "1,0", "--min-score", least]);
        assert_eq!(r.code, Some(2), "{least}");
        assert_eq!(r.out, "");
        assert_eq!(r.err, "aildb: the least score is a finite number\n");
    }
    // the scores of the distance are distances, which have none
    let file = built(dir.path(), "l2", WHOLE);
    let r = search(&file, &["-x", "0,0", "--min-score", "3"]);
    assert_eq!(r.code, Some(2));
    assert_eq!(r.out, "");
    assert_eq!(
        r.err,
        "aildb: the scores of this index are distances, where lower is nearer: it has no least score\n"
    );
}
