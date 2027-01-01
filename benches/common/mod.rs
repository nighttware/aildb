//! What the benches share: the numbers they generate, their variables
//! and the percentiles of their times.

// each bench, and the test of `Run`, uses some of it
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};

use aildb::format::{MAX_DIMENSION, MAX_SEGMENTS, Measure};
use aildb::search::MAX_LIMIT;

/// Numbers that are the same on every run and every machine.
pub struct Lcg(pub u64);

impl Lcg {
    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    /// About a normal number: four uniform ones added.
    pub fn noise(&mut self) -> f32 {
        let mut sum = 0.0;
        for _ in 0..4 {
            sum += (self.next() as f32 / (1u64 << 31) as f32) * 2.0 - 1.0;
        }
        sum * 0.5
    }
}

/// What `given`, the text of the variable `name`, says, or `default`
/// if it was not given. A text that says nothing of the kind is an
/// error: a run that took the default in its place would be of another
/// size or another seed than was asked for.
pub fn value<T: std::str::FromStr>(
    name: &str,
    given: Option<String>,
    default: T,
) -> Result<T, String> {
    match given {
        None => Ok(default),
        Some(text) => text
            .trim()
            .parse()
            .map_err(|_| format!("{name}={text}: not a value of {name}")),
    }
}

/// As `value`, several with commas between them, none of them twice: two
/// rows of one name could not be told apart. An empty text is none.
pub fn values<T: std::str::FromStr + PartialEq>(
    name: &str,
    given: Option<String>,
    default: &str,
) -> Result<Vec<T>, String> {
    let text = given.unwrap_or_else(|| default.to_string());
    let mut all: Vec<T> = Vec::new();
    if text.trim().is_empty() {
        return Ok(all);
    }
    for x in text.split(',') {
        let wrong = |_| format!("{name}={text}: {x:?} is not a value of {name}");
        let one: T = x.trim().parse().map_err(wrong)?;
        if all.contains(&one) {
            return Err(format!("{name}={text}: {x:?} is given twice"));
        }
        all.push(one);
    }
    Ok(all)
}

/// The variable `name` of the environment.
pub fn given(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

/// Ends the bench for what is wrong with a variable of it.
pub fn ended<T>(read: Result<T, String>) -> T {
    read.unwrap_or_else(|wrong| {
        eprintln!("{wrong}");
        std::process::exit(2)
    })
}

/// The variable `name` of the environment, or `default`.
pub fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    ended(value(name, given(name), default))
}

/// That `fits`, or what the variable `name` has to be.
pub fn need(fits: bool, name: &str, is: &str) -> Result<(), String> {
    match fits {
        true => Ok(()),
        false => Err(format!("{name} is {is}")),
    }
}

/// What the records, the queries and the indexes of a bench are.
#[derive(Debug, PartialEq)]
pub struct Shape {
    pub n: usize,
    pub d: usize,
    pub centres: usize,
    pub asked: usize,
    pub segments: usize,
    pub passes: usize,
    pub measure: Measure,
}

impl Shape {
    /// The shape that `get` gives by the names, or what is wrong with a
    /// part of it, said before a record is generated.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Shape, String> {
        let number = |name: &str, default: usize| value(name, get(name), default);
        let n = number("N", 100_000)?;
        need(n >= 1, "N", "1 or more records")?;
        let d = number("D", 768)?;
        let most = MAX_DIMENSION as usize;
        need(
            (1..=most).contains(&d),
            "D",
            &format!("1 to {most} dimensions"),
        )?;
        let centres = number("CENTRES", 256)?;
        need(centres >= 1, "CENTRES", "1 or more")?;
        let asked = number("QUERIES", 200)?;
        need(asked >= 2, "QUERIES", "2 or more, one of each class")?;
        let segments = number("SEGMENTS", 16.min(n))?;
        let most = n.min(MAX_SEGMENTS as usize);
        need(
            (1..=most).contains(&segments),
            "SEGMENTS",
            &format!("1 to {most}, the records there are and what a file has at most"),
        )?;
        let passes = number("PASSES", 2)?;
        need(passes >= 1, "PASSES", "1 or more")?;
        let measure = get("MEASURE").unwrap_or_else(|| "cosine".to_string());
        let measure =
            Measure::from_name(&measure).ok_or("MEASURE is cosine, l2 or dot".to_string())?;
        Ok(Shape {
            n,
            d,
            centres,
            asked,
            segments,
            passes,
            measure,
        })
    }
}

/// How many of the records `wanted` are in `got`, which a search found.
/// One that is `exact` has every one of them, in their order, and no
/// other: what differs is an error.
pub fn held_to<T: PartialEq + std::fmt::Debug>(
    wanted: &[T],
    got: &[T],
    exact: bool,
) -> Result<usize, String> {
    if exact && wanted != got {
        return Err(format!(
            "an exact search found {got:?} where the records are {wanted:?}"
        ));
    }
    Ok(wanted.iter().filter(|w| got.contains(w)).count())
}

/// The searches of a pass in the order they are timed in: as they are
/// given, and in the next pass from the last to the first, so that none
/// has always the warmer memory.
pub fn order(count: usize, pass: usize) -> Vec<usize> {
    match pass % 2 {
        0 => (0..count).collect(),
        _ => (0..count).rev().collect(),
    }
}

/// How many threads a search has, and how many processors there are.
pub fn threads() -> String {
    format!(
        "{} threads on {} processors",
        rayon::current_num_threads(),
        std::thread::available_parallelism().map_or(1, |t| t.get())
    )
}

/// What `benches/recall.rs` is asked for.
#[derive(Debug, PartialEq)]
pub struct Settings {
    pub shape: Shape,
    pub seed: u64,
    pub limit: usize,
    pub recalls: Vec<f32>,
    pub probes: Vec<usize>,
    pub margins: Vec<f64>,
    pub more: Vec<usize>,
    pub norms: f32,
}

impl Settings {
    /// Those that `get` gives by their names, or what is wrong with one:
    /// said before a file is written or a record is searched.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Settings, String> {
        fn of<T: std::str::FromStr>(
            get: &impl Fn(&str) -> Option<String>,
            name: &str,
            default: T,
        ) -> Result<T, String> {
            value(name, get(name), default)
        }
        let s = Settings {
            shape: Shape::read(&get)?,
            seed: of(&get, "SEED", 0)?,
            limit: of(&get, "K", 10)?,
            recalls: values("RECALLS", get("RECALLS"), "0.95,0.90,0.97,0.99")?,
            probes: values("PROBES", get("PROBES"), "")?,
            margins: values("MARGINS", get("MARGINS"), "1,1.1,1.25,1.5,2")?,
            more: values("MORE", get("MORE"), "1,2,4")?,
            norms: of(&get, "NORMS", 1.0)?,
        };
        let most = MAX_LIMIT;
        need(
            (1..=most).contains(&s.limit),
            "K",
            &format!("1 to {most} records"),
        )?;
        let share = |r: &f32| *r > 0.0 && *r <= 1.0;
        need(
            !s.recalls.is_empty() && s.recalls.iter().all(share),
            "RECALLS",
            "one share or more, each above 0 and at most 1",
        )?;
        need(!s.probes.contains(&0), "PROBES", "numbers of 1 or more")?;
        let margin = |m: &f64| m.is_finite() && *m > 0.0;
        need(
            !s.margins.is_empty() && s.margins.iter().all(margin),
            "MARGINS",
            "one number or more, each finite and above 0",
        )?;
        need(
            s.more.first() == Some(&1) && !s.more.contains(&0),
            "MORE",
            "1, and numbers of 1 or more after it",
        )?;
        need(
            (1.0..=1000.0).contains(&s.norms),
            "NORMS",
            "a number from 1 to 1000",
        )?;
        Ok(s)
    }
}

/// The records and the vectors of `benches/search.rs`, and the numbers
/// after them. The length of each is made up to `norms` times as great
/// or as small, by numbers of their own, so that the directions, the
/// centres and what follows are the same for every `norms`.
pub fn generate(
    records: &Path,
    vectors: &Path,
    n: usize,
    middle: &[Vec<f32>],
    norms: f32,
    rng: &mut Lcg,
) -> std::io::Result<()> {
    let create = |path| std::fs::File::create(path).map(std::io::BufWriter::new);
    let (mut r, mut v) = (create(records)?, create(vectors)?);
    let mut lengths = Lcg(0x1e57);
    for i in 0..n {
        let c = &middle[rng.next() as usize % middle.len()];
        let times = match norms > 1.0 {
            true => norms.powf(lengths.next() as f32 / (1u64 << 30) as f32 - 1.0),
            false => 1.0,
        };
        for x in c {
            v.write_all(&((x + rng.noise() * 0.35) * times).to_le_bytes())?;
        }
        writeln!(
            r,
            "{{\"name\":\"r{i}\",\"fields\":{{\"language\":\"l{}\",\"path\":\"dir{}/f{i}\",\"n\":{i}}}}}",
            i % 8,
            i % 16
        )?;
    }
    r.flush()?;
    v.flush()
}

/// The files that runs share, in one directory: whoever has it makes
/// those that are not there, and another run waits until it is let go.
/// The system lets go of it for a run that is killed.
pub struct Kept {
    dir: PathBuf,
    /// What makes the files: said beside each.
    by: String,
    _lock: std::fs::File,
}

impl Kept {
    pub fn new(dir: &Path, by: &str) -> std::io::Result<Kept> {
        std::fs::create_dir_all(dir)?;
        let lock = std::fs::File::create(dir.join("lock"))?;
        lock.lock()?;
        Ok(Kept {
            dir: dir.to_path_buf(),
            by: by.to_string(),
            _lock: lock,
        })
    }

    /// The file `name`, made by `make` under another name if it is not
    /// there, so that a run that ends early leaves no part of one; and
    /// what it was made by, in `NAME.made`.
    pub fn file(&self, name: &str, make: impl FnOnce(&Path)) -> (PathBuf, String) {
        let path = self.dir.join(name);
        let made = self.dir.join(format!("{name}.made"));
        if path.exists() {
            let by = std::fs::read_to_string(made).unwrap_or_else(|_| "unknown".to_string());
            return (path, format!("there before this run, made by: {by}"));
        }
        let part = path.with_extension("part");
        let _ = std::fs::remove_file(&part);
        let started = std::time::Instant::now();
        make(&part);
        std::fs::write(made, &self.by).unwrap();
        std::fs::rename(&part, &path).unwrap();
        let seconds = started.elapsed().as_secs_f64();
        eprintln!("{} in {seconds:.1} s", path.display());
        (path, format!("made by this run: {}", self.by))
    }
}

/// The median and the 99th percentile.
pub fn milliseconds(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).round() as usize];
    (at(0.5), at(0.99))
}

/// The results of one run, in a directory of its own that no other run
/// writes to: `run.txt` says what was run, and each file has another
/// name, that ends in `.part`, until it is whole. A run that ended
/// early has no line `ended` in `run.txt`.
pub struct Run {
    pub dir: PathBuf,
}

impl Run {
    /// A directory of `runs` for a run named `name`; with a number
    /// after it if there is one of that name.
    pub fn new(runs: &Path, name: &str, said: &str) -> std::io::Result<Run> {
        std::fs::create_dir_all(runs)?;
        let mut dir = runs.join(name);
        for again in 2.. {
            match std::fs::create_dir(&dir) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    dir = runs.join(format!("{name}-{again}"));
                }
                other => {
                    other?;
                    break;
                }
            }
        }
        std::fs::write(dir.join("run.txt"), said)?;
        Ok(Run { dir })
    }

    /// The file `name` with what `write` puts in it.
    pub fn file(
        &self,
        name: &str,
        write: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let part = self.dir.join(format!("{name}.part"));
        let mut out = std::io::BufWriter::new(std::fs::File::create_new(&part)?);
        write(&mut out)?;
        out.flush()?;
        std::fs::rename(part, self.dir.join(name))
    }

    pub fn say(&self, line: &str) -> std::io::Result<()> {
        let mut said = std::fs::OpenOptions::new()
            .append(true)
            .open(self.dir.join("run.txt"))?;
        writeln!(said, "{line}")
    }

    pub fn end(self) -> std::io::Result<()> {
        self.say("ended")
    }
}
