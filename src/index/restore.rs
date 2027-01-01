//! Every file that the index of a directory keeps, written to a
//! directory again (`docs/index.md`, "The original of a file").

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::store::Index;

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
/// that is empty: no file is ever written over.
///
/// They are written to a directory within `to` first, and take their
/// places when every one of them is there: an error while they are
/// written leaves `to` as it was. A path of an index is not believed:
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
    let within = to.join(format!(".aildb-restore.{}.tmp", std::process::id()));
    let done = written(index, to, &within);
    if done.is_err() {
        // nothing more can be done for what is not removed
        let _ = std::fs::remove_dir_all(&within);
        if made {
            let _ = std::fs::remove_dir(to);
        }
    }
    done
}

fn written(index: &Index, to: &Path, within: &Path) -> Result<Restored> {
    let cannot = |at: &Path, e| Error::io(format!("cannot write {}", at.display()), e);
    std::fs::create_dir(within).map_err(|e| cannot(within, e))?;
    let mut done = Restored::default();
    each_original(index, &mut |path, original| {
        let bytes = match original {
            Original::Kept(bytes) => bytes,
            Original::NotKept(why) => {
                done.missing.push((path.to_string(), why));
                return Ok(());
            }
        };
        let at: PathBuf = path.split('/').fold(within.to_path_buf(), |d, n| d.join(n));
        if let Some(dir) = at.parent() {
            std::fs::create_dir_all(dir).map_err(|e| cannot(&to.join(path), e))?;
        }
        // where two paths of the index are one file of the system, as
        // `A` and `a` may be, the second is an error and not written
        // over the first
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&at)
            .and_then(|mut f| f.write_all(bytes))
            .map_err(|e| cannot(&to.join(path), e))?;
        done.files += 1;
        done.bytes += bytes.len() as u64;
        Ok(())
    })?;
    let listing = std::fs::read_dir(within).map_err(|e| cannot(to, e))?;
    let mut moved: Vec<PathBuf> = Vec::new();
    for item in listing {
        let placed = item.and_then(|item| {
            let place = to.join(item.file_name());
            std::fs::rename(item.path(), &place).map(|()| place)
        });
        match placed {
            Ok(place) => moved.push(place),
            Err(e) => {
                // what has its place already goes with the rest: the
                // directory had nothing before
                for place in moved {
                    let _ = match place.is_dir() {
                        true => std::fs::remove_dir_all(&place),
                        false => std::fs::remove_file(&place),
                    };
                }
                return Err(cannot(to, e));
            }
        }
    }
    std::fs::remove_dir(within).map_err(|e| cannot(within, e))?;
    Ok(done)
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
