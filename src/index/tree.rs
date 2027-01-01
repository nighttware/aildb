//! The files of a directory that an index is made of (`docs/index.md`,
//! "Which files").

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result};
use crate::store::writer::names_new;

/// The file of the index of a directory.
pub const INDEX: &str = ".aildb";

/// Whether the file is that of the index or one that a writer makes
/// beside it.
fn beside(path: &str) -> bool {
    [INDEX, ".aildb.lock", ".aildb.tmp"].contains(&path) || names_new(path)
}

/// A file of the directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its path from the directory, with `/` between its names.
    pub path: String,
    pub bytes: u64,
    /// When it was last changed, in nanoseconds since 1970.
    pub modified: i128,
}

/// The files of `dir` and how many names were passed over because they
/// are no file of an index: a link, a name that is not UTF-8, a file
/// that went away. A name that cannot be looked at is none of them:
/// it is an error of the listing.
pub struct Listed {
    pub entries: Vec<Entry>,
    pub passed_over: u64,
    /// Whether git listed them.
    pub git: bool,
}

/// The files of the commit that the work tree at `dir` was made of, in
/// that order too: those that git tracks, also where it is told to
/// ignore them or where they have the name of a file of an index, and
/// nothing else. A link is one by what the commit says, since git
/// writes it as a file where it is told that the system has none. That
/// git cannot list them is an error, and not a reason to walk the
/// directory, which would pass for the commit what git did not say is
/// one; and so is a file that it did not write.
pub fn tracked(dir: &Path) -> Result<Listed> {
    let cannot = |e| Error::io(format!("git cannot list {}", dir.display()), e);
    let out = git_alone()
        .arg("-C")
        .arg(dir)
        .args(["ls-files", "-z", "--stage"])
        .output()
        .map_err(cannot)?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(cannot(std::io::Error::other(said)));
    }
    let mut listed = Listed {
        entries: Vec::new(),
        passed_over: 0,
        git: true,
    };
    for one in out.stdout.split(|b| *b == 0).filter(|o| !o.is_empty()) {
        // `<mode> <sum> <stage>`, a tab and the path
        let tab = one.iter().position(|b| *b == b'\t');
        let (about, path) = tab
            .map(|at| (&one[..at], &one[at + 1..]))
            .ok_or_else(|| cannot(std::io::Error::other("its list is not one")))?;
        // the modes of a file, one that is a program or not; the others
        // are a link and the commit of a submodule
        let file = about.starts_with(b"100");
        let Some(path) = std::str::from_utf8(path).ok().filter(|_| file) else {
            listed.passed_over += 1;
            continue;
        };
        let Some((bytes, modified)) = plain_file(dir, path)? else {
            return Err(cannot(std::io::Error::other(format!(
                "it did not write the file {path}"
            ))));
        };
        listed.entries.push(Entry {
            path: path.to_string(),
            bytes,
            modified,
        });
    }
    listed
        .entries
        .sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    Ok(listed)
}

/// Git, of no repository but the one its arguments name: one that this
/// process was started in, as by a hook, is told in its environment.
/// What that says of the configuration stays, as a credential.
pub fn git_alone() -> Command {
    let mut git = Command::new("git");
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_SHALLOW_FILE",
        "GIT_GRAFT_FILE",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
    ] {
        git.env_remove(name);
    }
    git.stdin(Stdio::null());
    git
}

/// The files of the directory, in the order of the bytes of their
/// paths: those that git lists if the directory is in a work tree of
/// git, tracked or not and not ignored, and otherwise every file below
/// it. A link is never followed and never taken.
pub fn list(dir: &Path) -> Result<Listed> {
    let (paths, git) = match git_paths(dir)? {
        Some(paths) => (paths, true),
        None => {
            let mut paths = Vec::new();
            walk(dir, "", &mut paths)?;
            (paths, false)
        }
    };
    let mut passed_over = 0;
    let mut entries = Vec::with_capacity(paths.len());
    for path in paths {
        let Some(path) = path else {
            passed_over += 1;
            continue;
        };
        if beside(&path) {
            continue;
        }
        // the file itself and every directory on the way to it: none
        // is a link
        match plain_file(dir, &path)? {
            Some((bytes, modified)) => entries.push(Entry {
                path,
                bytes,
                modified,
            }),
            None => passed_over += 1,
        }
    }
    entries.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    entries.dedup_by(|a, b| a.path == b.path);
    Ok(Listed {
        entries,
        passed_over,
        git,
    })
}

/// The length and the time of the file at `path` below `dir`, if it is
/// a regular file that no link leads to; nothing if it is another
/// thing or is not there. That it cannot be looked at, for the
/// permissions of a directory on the way or for an error of the disk,
/// is an error: the file may well be there, and a run that passed it
/// over would take its records out of the index.
fn plain_file(dir: &Path, path: &str) -> Result<Option<(u64, i128)>> {
    let mut at = dir.to_path_buf();
    let names: Vec<&str> = path.split('/').collect();
    for (i, name) in names.iter().enumerate() {
        if name.is_empty() || *name == "." || *name == ".." {
            return Ok(None);
        }
        at.push(name);
        let meta = match std::fs::symlink_metadata(&at) {
            Ok(meta) => meta,
            Err(e) if gone(&e) => return Ok(None),
            Err(e) => return Err(Error::io(format!("cannot look at {}", at.display()), e)),
        };
        let last = i + 1 == names.len();
        if last && meta.is_file() {
            return Ok(Some((meta.len(), modified(&meta))));
        }
        if last || !meta.is_dir() {
            return Ok(None);
        }
    }
    Ok(None)
}

/// Looks at a path that an index has records of and the listing has
/// not: an error if it cannot be looked at, or if it is a file still
/// and a directory on the way to it cannot be listed. Git leaves out,
/// with no more than a warning, the files it does not track below a
/// directory that it cannot open, and such a file did not go away;
/// this does not wait for the words of that warning.
pub fn left_out(dir: &Path, path: &str) -> Result<()> {
    if plain_file(dir, path)?.is_none() {
        return Ok(());
    }
    let mut at = dir.to_path_buf();
    let mut names = path.split('/').peekable();
    while let Some(name) = names.next() {
        std::fs::read_dir(&at)
            .map_err(|e| Error::io(format!("cannot list {}", at.display()), e))?;
        if names.peek().is_some() {
            at.push(name);
        }
    }
    Ok(())
}

/// Whether an error says that a name is not there: it is none, or a
/// name on the way to it is no directory.
fn gone(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    )
}

pub fn modified(meta: &std::fs::Metadata) -> i128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i128)
}

/// The paths that git lists for the directory, `None` for one that is
/// not UTF-8; nothing if git is not there or the directory is in no
/// work tree. A directory that git could not open, and so left out
/// with a warning, is an error: its list is not whole.
fn git_paths(dir: &Path) -> Result<Option<Vec<Option<String>>>> {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            // the warning is looked for in its words
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
    };
    let Some(inside) = git(&["rev-parse", "--is-inside-work-tree"]) else {
        return Ok(None);
    };
    if inside.stdout.trim_ascii() != b"true" {
        return Ok(None);
    }
    let Some(listed) = git(&[
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ]) else {
        return Ok(None);
    };
    let said = String::from_utf8_lossy(&listed.stderr);
    if let Some(line) = said.lines().find(|l| l.contains(NOT_OPENED)) {
        let line = line.trim_start_matches("warning: ");
        return Err(Error::io(
            format!("git cannot list {}", dir.display()),
            std::io::Error::other(line.to_string()),
        ));
    }
    Ok(Some(
        listed
            .stdout
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8(p.to_vec()).ok())
            .collect(),
    ))
}

/// What git says of a directory whose names it could not read.
const NOT_OPENED: &str = "could not open directory";

/// Every file below `dir`, by its own walk: no link, and nothing of a
/// directory named `.git`.
fn walk(dir: &Path, prefix: &str, out: &mut Vec<Option<String>>) -> Result<()> {
    let at: PathBuf = match prefix.is_empty() {
        true => dir.to_path_buf(),
        false => dir.join(prefix),
    };
    let listing = std::fs::read_dir(&at)
        .map_err(|e| Error::io(format!("cannot list {}", at.display()), e))?;
    for item in listing {
        let item = item.map_err(|e| Error::io(format!("cannot list {}", at.display()), e))?;
        let Some(name) = item.file_name().to_str().map(str::to_string) else {
            out.push(None);
            continue;
        };
        let kind = match item.file_type() {
            Ok(kind) => kind,
            Err(e) if gone(&e) => {
                out.push(None);
                continue;
            }
            Err(e) => {
                let at = item.path();
                return Err(Error::io(format!("cannot look at {}", at.display()), e));
            }
        };
        let path = match prefix.is_empty() {
            true => name.clone(),
            false => format!("{prefix}/{name}"),
        };
        if kind.is_dir() {
            if name != ".git" {
                walk(dir, &path, out)?;
            }
        } else if kind.is_file() {
            out.push(Some(path));
        } else {
            out.push(None);
        }
    }
    Ok(())
}
