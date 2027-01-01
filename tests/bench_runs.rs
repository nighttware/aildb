//! The results of a bench are kept: no run writes over those of
//! another, and one that ended early is told from one that is whole. What
//! a bench is asked for is read as it is written or refused, and the
//! files that runs share are made by one of them.

#[path = "../benches/common/mod.rs"]
mod common;

use aildb::format::Measure;
use common::{Kept, Lcg, Run, Settings, generate, held_to, order, value};

#[test]
fn a_run_keeps_the_results_of_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let runs = dir.path().join("runs");
    // two seeds, and the second again
    for (name, seed) in [("s1", "1"), ("s2", "2"), ("s2", "2 again")] {
        let run = Run::new(&runs, name, &format!("seed {seed}\n")).unwrap();
        run.file("one.csv", |out| writeln!(out, "of {seed}"))
            .unwrap();
        run.end().unwrap();
    }
    for (name, seed) in [("s1", "1"), ("s2", "2"), ("s2-2", "2 again")] {
        let read = |file: &str| std::fs::read_to_string(runs.join(name).join(file)).unwrap();
        assert_eq!(read("run.txt"), format!("seed {seed}\nended\n"));
        assert_eq!(read("one.csv"), format!("of {seed}\n"));
    }
}

#[test]
fn a_run_that_ended_early_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let run = Run::new(dir.path(), "s1", "seed 1\n").unwrap();
    let at = run.dir.clone();
    let failed = run.file("one.csv", |out| {
        writeln!(out, "half")?;
        Err(std::io::Error::other("ended here"))
    });
    assert!(failed.is_err());
    drop(run);
    assert!(at.join("one.csv.part").exists() && !at.join("one.csv").exists());
    assert_eq!(
        std::fs::read_to_string(at.join("run.txt")).unwrap(),
        "seed 1\n"
    );
    // a file that is there is not written over
    let run = Run::new(dir.path(), "s1", "seed 1\n").unwrap();
    assert_ne!(run.dir, at);
}

#[test]
fn a_setting_that_says_nothing_is_refused() {
    let read = |given: &[(&str, &str)]| {
        let of = |name: &str| given.iter().find(|g| g.0 == name).map(|g| g.1.to_string());
        Settings::read(of)
    };
    let usual = read(&[]).unwrap();
    let shape = &usual.shape;
    assert_eq!((shape.n, usual.seed, shape.segments), (100_000, 0, 16));
    assert_eq!(shape.measure, Measure::Cosine);
    assert_eq!(usual.recalls, [0.95, 0.90, 0.97, 0.99]);
    assert!(usual.probes.is_empty());
    // fewer records than segments are in a segment each
    assert_eq!(read(&[("N", "3")]).unwrap().shape.segments, 3);
    let asked = read(&[("SEED", "7"), ("PROBES", "1, 2"), ("NORMS", "4")]).unwrap();
    assert_eq!((asked.seed, asked.norms), (7, 4.0));
    assert_eq!(asked.probes, [1, 2]);
    // the most that a file has, whatever the records are
    let most = [("N", "100000"), ("SEGMENTS", "65536"), ("D", "65536")];
    assert_eq!(read(&most).unwrap().shape.segments, 65536);
    for (name, text) in [
        ("SEGMENTS", "65537"),
        ("MEASURE", "L2"),
        ("MEASURE", ""),
        ("RECALLS", "0.95,,0.9"),
        ("RECALLS", "0.95,"),
        ("RECALLS", "0.95,0.950"),
        ("PROBES", "2,1,2"),
        ("PROBES", ","),
        ("SEED", "abc"),
        ("SEED", ""),
        ("N", "1e6"),
        ("N", "0"),
        ("D", "0"),
        ("D", "65537"),
        ("CENTRES", "0"),
        ("QUERIES", "1"),
        ("K", "0"),
        ("K", "65537"),
        ("SEGMENTS", "0"),
        ("SEGMENTS", "100001"),
        ("PASSES", "0"),
        ("RECALLS", ""),
        ("RECALLS", "0.95,x"),
        ("RECALLS", "0"),
        ("RECALLS", "1.1"),
        ("RECALLS", "NaN"),
        ("PROBES", "0"),
        ("MARGINS", "NaN"),
        ("MARGINS", "inf"),
        ("MARGINS", ""),
        ("MORE", "2"),
        ("MORE", "1,0"),
        ("NORMS", "inf"),
        ("NORMS", "NaN"),
        ("NORMS", "0.5"),
    ] {
        let wrong = read(&[(name, text)]).unwrap_err();
        assert!(wrong.starts_with(name), "{name}={text}: {wrong}");
    }
    assert_eq!(value("N", None, 5), Ok(5));
}

/// Lengths that differ change the length of a record and nothing else:
/// not its direction, nor the numbers that make the queries.
#[test]
fn the_lengths_of_the_records_have_numbers_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let middle = vec![vec![1.0f32, -2.0, 0.5], vec![-1.0, 0.25, 3.0]];
    let of = |norms: f32| {
        let (records, vectors) = (dir.path().join("r"), dir.path().join("v"));
        let mut rng = Lcg(9);
        generate(&records, &vectors, 50, &middle, norms, &mut rng).unwrap();
        let bytes = std::fs::read(vectors).unwrap();
        let (words, _) = bytes.as_chunks::<4>();
        let all: Vec<f32> = words.iter().map(|b| f32::from_le_bytes(*b)).collect();
        (all, rng.0)
    };
    let ((one, after), (other, after_other)) = (of(1.0), of(4.0));
    assert_eq!(after, after_other);
    let (one, _) = one.as_chunks::<3>();
    let (other, _) = other.as_chunks::<3>();
    let mut times = Vec::new();
    for (a, b) in one.iter().zip(other) {
        let by = b[0] / a[0];
        assert!((0.24..4.01).contains(&by), "{by}");
        assert!(a.iter().zip(b).all(|(a, b)| (a * by - b).abs() < 1e-4));
        times.push(by);
    }
    assert!(times.iter().any(|t| *t < 0.8) && times.iter().any(|t| *t > 1.25));
}

/// Runs that start together on a new directory: one makes the files
/// and the others have them, whole.
#[test]
fn the_files_that_runs_share_are_made_once() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("data");
    // what a run that was killed left of the file
    std::fs::create_dir(&at).unwrap();
    std::fs::write(at.join("one.part"), "ha").unwrap();
    let made = AtomicUsize::new(0);
    let run = |name: &str| {
        let files = Kept::new(&at, name).unwrap();
        files.file("one.aildb", |part| {
            assert!(!part.exists());
            made.fetch_add(1, SeqCst);
            std::fs::write(part, "ha").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(50));
            std::fs::write(part, "whole").unwrap();
        })
    };
    let said: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = ["a", "b", "c"]
            .map(|name| s.spawn(move || run(name)))
            .into_iter()
            .collect();
        all.into_iter()
            .map(|run| {
                let (path, by) = run.join().unwrap();
                assert_eq!(std::fs::read_to_string(path).unwrap(), "whole");
                by
            })
            .collect()
    });
    assert_eq!(made.load(SeqCst), 1);
    let by_it = said.iter().filter(|s| s.starts_with("made by this run"));
    assert_eq!(by_it.count(), 1, "{said:?}");
    // one that was there before its maker was written down
    std::fs::write(at.join("old"), "").unwrap();
    let files = Kept::new(&at, "d").unwrap();
    let (_, by) = files.file("old", |_| unreachable!());
    assert_eq!(by, "there before this run, made by: unknown");
}

/// An exact search that gives the same records in another order, or
/// lacks one, is not taken for one that found them all.
#[test]
fn an_exact_search_is_held_to_the_order() {
    let wanted = ["a", "b", "c"];
    assert_eq!(held_to(&wanted, &wanted, true), Ok(3));
    for got in [&["a", "c", "b"][..], &["a", "b"], &["a", "b", "d"], &[]] {
        assert!(held_to(&wanted, got, true).is_err(), "{got:?}");
    }
    assert_eq!(held_to(&wanted, &["c", "a", "d"], false), Ok(2));
    assert_eq!(order(3, 0), [0, 1, 2]);
    assert_eq!(order(3, 1), [2, 1, 0]);
}
