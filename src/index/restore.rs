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
    // one that is there already is not of this run, and stays
    let staged = std::fs::create_dir(&within).map_err(|e| cannot(&within, e));
    let done = staged.and_then(|()| {
        let done = write(index, to, &within).and_then(|done| {
            crate::hook::stop("restore-written");
            place(&within, to).map(|()| done)
        });
        if done.is_err() {
            // nothing more can be done for what is not removed
            let _ = std::fs::remove_dir_all(&within);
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
        false => std::fs::remove_dir_all(&within),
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

/// Every file that the index keeps, written below `within`.
fn write(index: &Index, to: &Path, within: &Path) -> Result<Restored> {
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
    Ok(done)
}

/// What was placed, in its order.
enum Placed {
    Directory(PathBuf),
    /// A file, and the one below the staging directory that it is
    /// another name of.
    Name(PathBuf, PathBuf),
    /// A file that is a copy, where the system gives no second name.
    Copy(PathBuf),
}

/// Everything below `within` placed below `to`. `to` was empty when it
/// was looked at, and may not be any more: nothing takes the place of
/// what is there. After an error what was placed is taken away again,
/// and nothing else.
fn place(within: &Path, to: &Path) -> Result<()> {
    let mut placed = Vec::new();
    let done = place_all(within, to, &mut placed);
    if done.is_err() {
        for one in placed.into_iter().rev() {
            // a directory that someone wrote a file to is not empty,
            // and a file that someone put in the place of one of these
            // is not the one that was staged: they stay
            let _ = match one {
                Placed::Directory(at) => std::fs::remove_dir(at),
                Placed::Copy(at) => std::fs::remove_file(at),
                Placed::Name(at, from) => match same_file::is_same_file(&at, from) {
                    Ok(true) => std::fs::remove_file(at),
                    _ => Ok(()),
                },
            };
        }
    }
    done
}

fn place_all(from: &Path, to: &Path, placed: &mut Vec<Placed>) -> Result<()> {
    for item in std::fs::read_dir(from).map_err(|e| cannot(to, e))? {
        let item = item.map_err(|e| cannot(to, e))?;
        let at = to.join(item.file_name());
        if item.file_type().map_err(|e| cannot(&at, e))?.is_dir() {
            std::fs::create_dir(&at).map_err(|e| cannot(&at, e))?;
            placed.push(Placed::Directory(at.clone()));
            place_all(&item.path(), &at, placed)?;
            continue;
        }
        // a second name for the file, which is an error if the name is
        // taken: a rename would put the file in the place of that one
        let named = match crate::hook::fails("restore-name") {
            true => Err(std::io::ErrorKind::Unsupported.into()),
            false => std::fs::hard_link(item.path(), &at),
        };
        match named {
            Ok(()) => placed.push(Placed::Name(at, item.path())),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(cannot(&at, e)),
            // a file system without such names, as FAT
            Err(_) => {
                let mut source = std::fs::File::open(item.path()).map_err(|e| cannot(&at, e))?;
                let mut file = std::fs::File::create_new(&at).map_err(|e| cannot(&at, e))?;
                placed.push(Placed::Copy(at.clone()));
                std::io::copy(&mut source, &mut file).map_err(|e| cannot(&at, e))?;
            }
        }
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
