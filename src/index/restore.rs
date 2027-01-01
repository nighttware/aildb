//! Every file that the index of a directory keeps, written to a
//! directory again (`docs/index.md`, "The original of a file").

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::store::Index;
use crate::store::identity::Identity;

use super::repository::private_directory;
use super::{NotKept, Original, each_original, files_of};

/// What `restore` wrote, and what it could not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restored {
    pub files: u64,
    pub bytes: u64,
    /// The files of the index whose bytes it has not, in the order of
    /// their paths, and why.
    pub missing: Vec<(String, NotKept)>,
}

/// The files that the index keeps, written to the directory `to` under
/// the paths the index has them by. `to` is made, or is a directory
/// that is empty: no file is ever written over, also not one that is
/// written to it meanwhile, which ends the command.
///
/// They are written to a directory within `to` first, and take their
/// places when every one of them is there: an error before the last
/// has its place leaves `to` as it was. If that directory cannot be
/// removed after it, the error says that every file is there. A path of an index is not believed:
/// an index may come from anyone, and one that names a file outside of
/// the directory, or one of the directory `.git`, is refused before
/// anything is written. The bytes of each are summed before they are
/// written.
pub fn restore(index: &Index, to: &Path) -> Result<Restored> {
    for path in files_of(index)? {
        if let Err(why) = plain(&path) {
            return Err(Error::invalid(format!(
                "the index has a file of the path {path:?}, which is not written: {why}"
            )));
        }
    }
    let made = empty(to)?;
    crate::hook::stop("restore-checked");
    let within = to.join(format!(".aildb-restore.{}.tmp", std::process::id()));
    let mut staged = Staged::default();
    // one that is there already is not of this run, and stays
    let begun = private_directory(&within).map_err(|e| cannot(&within, e));
    let done = begun.and_then(|()| {
        let done = write(index, to, &within, &mut staged).and_then(|done| {
            crate::hook::stop("restore-written");
            place(&within, &staged, to).map(|()| done)
        });
        if done.is_err() {
            // nothing more can be done for what is not removed
            let _ = staged.remove(&within);
        }
        done
    });
    if done.is_err() && made {
        let _ = std::fs::remove_dir(to);
    }
    let done = done?;
    // every file is where it is to be, and nothing of it is undone
    // from here on
    match crate::hook::fails("restore-clean") {
        true => Err(std::io::Error::other("a test says so")),
        false => staged.remove(&within),
    }
    .map_err(|e| {
        Error::io(
            format!(
                "every file is in {}, and {} cannot be removed",
                to.display(),
                within.display()
            ),
            e,
        )
    })?;
    Ok(done)
}

fn cannot(at: &Path, e: std::io::Error) -> Error {
    Error::io(format!("cannot write {}", at.display()), e)
}

/// `path`, as an index has it, below `dir`.
fn below(dir: &Path, path: &str) -> PathBuf {
    path.split('/').fold(dir.to_path_buf(), |d, n| d.join(n))
}

/// What was written to the staging directory. What else is there is of
/// someone else: it gets no place, and is not removed.
#[derive(Default)]
struct Staged {
    /// Each after the one it is in.
    directories: Vec<String>,
    /// Each with which file it is, where the system says it.
    files: Vec<(String, Option<Identity>)>,
}

impl Staged {
    /// Makes the directories on the way to `path` that are not there.
    fn directories_to(&mut self, path: &str, within: &Path) -> std::io::Result<()> {
        for (at, _) in path.match_indices('/') {
            let directory = &path[..at];
            match std::fs::create_dir(below(within, directory)) {
                Ok(()) => self.directories.push(directory.to_string()),
                // it is there already, maybe by a name that is the
                // same one to the system
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Removes what was staged and the directory. It is an error if the
    /// directory has anything else.
    fn remove(&self, within: &Path) -> std::io::Result<()> {
        for (path, file) in &self.files {
            let at = below(within, path);
            if file.is_none() || Identity::at(&at) == *file {
                let _ = std::fs::remove_file(at);
            }
        }
        for path in self.directories.iter().rev() {
            let _ = std::fs::remove_dir(below(within, path));
        }
        std::fs::remove_dir(within)
    }
}

/// Every file that the index keeps, written below `within`.
fn write(index: &Index, to: &Path, within: &Path, staged: &mut Staged) -> Result<Restored> {
    let mut done = Restored::default();
    each_original(index, &mut |path, original| {
        let bytes = match original {
            Original::Kept(bytes) => bytes,
            Original::NotKept(why) => {
                done.missing.push((path.to_string(), why));
                return Ok(());
            }
        };
        let failed = |e| cannot(&to.join(path), e);
        staged.directories_to(path, within).map_err(failed)?;
        // where two paths of the index are one file of the system, as
        // `A` and `a` may be, the second is an error and not written
        // over the first
        let mut file = std::fs::File::create_new(below(within, path)).map_err(failed)?;
        staged.files.push((path.to_string(), Identity::of(&file)));
        file.write_all(bytes).map_err(failed)?;
        done.files += 1;
        done.bytes += bytes.len() as u64;
        Ok(())
    })?;
    Ok(done)
}

/// What was placed, in its order.
enum Placed {
    Directory(PathBuf),
    /// A file and which one it is, and for a second name the staged
    /// file that it is one of.
    File(PathBuf, Option<Identity>, Option<PathBuf>),
}

/// What was staged placed below `to`. `to` was empty when it was looked
/// at, and may not be any more: nothing takes the place of what is
/// there. After an error what was placed is taken away again, and
/// nothing else.
fn place(within: &Path, staged: &Staged, to: &Path) -> Result<()> {
    let mut placed = Vec::new();
    let done = place_all(within, staged, to, &mut placed);
    let Err(why) = done else {
        return Ok(());
    };
    let mut left = 0;
    for one in placed.into_iter().rev() {
        match one {
            // one that someone wrote a file to is not empty, and stays
            Placed::Directory(at) => {
                let _ = std::fs::remove_dir(at);
            }
            Placed::File(at, file, staged) => {
                // another file may have its name by now
                let ours = match (&file, staged) {
                    (Some(_), _) => Identity::at(&at) == file,
                    (None, Some(staged)) => same_file::is_same_file(&at, staged).unwrap_or(false),
                    (None, None) => false,
                };
                let gone = ours && std::fs::remove_file(&at).is_ok();
                left += u64::from(!gone && std::fs::symlink_metadata(&at).is_ok());
            }
        }
    }
    Err(match (why, left) {
        (why, 0) => why,
        (Error::Io(what, e), left) => Error::Io(
            format!(
                "{what}, and {left} of the files that were placed in {} stay: they are others by now, or are not known to be the same",
                to.display()
            ),
            e,
        ),
        (why, _) => why,
    })
}

fn place_all(within: &Path, staged: &Staged, to: &Path, placed: &mut Vec<Placed>) -> Result<()> {
    for path in &staged.directories {
        let at = below(to, path);
        std::fs::create_dir(&at).map_err(|e| cannot(&at, e))?;
        placed.push(Placed::Directory(at));
    }
    for (path, file) in &staged.files {
        let (from, at) = (below(within, path), below(to, path));
        let another = || cannot(&at, std::io::Error::other("its staged file is another"));
        if file.is_some() && Identity::at(&from) != *file {
            return Err(another());
        }
        // a second name for the file, which is an error if the name is
        // taken: a rename would put the file in the place of that one
        let named = match crate::hook::fails("restore-name") {
            true => Err(std::io::ErrorKind::Unsupported.into()),
            false => std::fs::hard_link(&from, &at),
        };
        match named {
            Ok(()) => placed.push(Placed::File(at, file.clone(), Some(from))),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(cannot(&at, e)),
            // a file system without such names, as FAT
            Err(_) => {
                let mut source = std::fs::File::open(&from).map_err(|e| cannot(&at, e))?;
                let mut copy = std::fs::File::create_new(&at).map_err(|e| cannot(&at, e))?;
                placed.push(Placed::File(at.clone(), Identity::of(&copy), None));
                std::io::copy(&mut source, &mut copy).map_err(|e| cannot(&at, e))?;
            }
        }
        crate::hook::stop("restore-placed");
    }
    Ok(())
}

/// Makes the directory `to` if it is not there, and says whether it
/// did; an error if it is there and is not a directory or not empty.
fn empty(to: &Path) -> Result<bool> {
    match std::fs::read_dir(to) {
        Ok(mut listing) => match listing.next() {
            None => Ok(false),
            Some(_) => Err(Error::Usage(format!(
                "{} is not empty, and files are restored to a new directory or to an empty one",
                to.display()
            ))),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::create_dir(to)
            .map(|()| true)
            .map_err(|e| Error::io(format!("cannot make {}", to.display()), e)),
        Err(e) => Err(Error::io(format!("cannot list {}", to.display()), e)),
    }
}

/// Whether `path` names a file below a directory and nothing else.
fn plain(path: &str) -> std::result::Result<(), &'static str> {
    for name in path.split('/') {
        let mut parts = Path::new(name).components();
        // what is a name here may be a path to the system: a name
        // with `\` or a drive, where it has those
        let one = matches!(parts.next(), Some(Component::Normal(n)) if n == name);
        if !one || parts.next().is_some() || (cfg!(windows) && name.contains(':')) {
            return Err("it is no path of a file below a directory");
        }
        // Windows leaves out the dots and the spaces at the end of a
        // name, so that `.git.` would be `.git`
        if cfg!(windows) && name.ends_with(['.', ' ']) {
            return Err("its name is another one on this system");
        }
        // no list of files has one, and git runs what it says; the
        // second is the short name that Windows gives to the first
        if name.eq_ignore_ascii_case(".git")
            || (cfg!(windows) && name.eq_ignore_ascii_case("git~1"))
        {
            return Err("it is in a directory .git");
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::plain;

    #[test]
    fn a_name_that_is_another_one_on_windows_is_refused() {
        for path in [
            ".git./config",
            ".git /config",
            "GIT~1/config",
            ".git::$INDEX_ALLOCATION/config",
            r"a\..\..\b",
            "C:b",
        ] {
            assert!(plain(path).is_err(), "{path}");
        }
        assert!(plain("a.b/c d.txt").is_ok());
    }
}
