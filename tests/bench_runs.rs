//! The results of a bench are kept: no run writes over those of
//! another, and one that ended early is told from one that is whole.

#[path = "../benches/common/mod.rs"]
mod common;

use common::Run;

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
