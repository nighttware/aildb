//! What the benches share: the numbers they generate, their variables
//! and the percentiles of their times.

// each bench, and the test of `Run`, uses some of it
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};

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

/// The variable `name` of the environment, or `default`.
pub fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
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
