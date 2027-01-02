//! Every file that the index of a directory keeps, written to a
//! directory again (`docs/index.md`, "The original of a file").

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::store::identity::Identity;
use crate::store::payload::as_io;
use crate::store::{Index, Payload};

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
    let top = Identity::at(to);
    crate::hook::stop("restore-checked");
    let within = to.join(format!(".aildb-restore.{}.tmp", std::process::id()));
    let mut staged = Staged::default();
    // one that is there already is not of this run, and stays
    let begun = private_directory(&within).map_err(|e| cannot(&within, e));
    let done = begun.and_then(|()| {
        staged.top = Identity::at(&within);
        let done = write(index, to, &within, &mut staged).and_then(|done| {
            crate::hook::stop("restore-written");
            place(&within, &staged, to, &top).map(|()| done)
        });
        match (done, staged.remove(&within)) {
            // every file is where it is to be, and nothing of it is
            // undone from here on
            (Ok(_), Err(e)) => Err(Error::io(
                format!(
                    "every file is in {}, and {} cannot be removed",
                    to.display(),
                    within.display()
                ),
                e,
            )),
            (Err(why), Err(_)) => Err(also(
                why,
                &format!("{} cannot be removed", within.display()),
            )),
            (done, Ok(())) => done,
        }
    });
    // a directory that has anything in it stays
    if done.is_err() && made && top.is_some() && Identity::at(to) == top {
        let _ = std::fs::remove_dir(to);
    }
    done
}

fn cannot(at: &Path, e: std::io::Error) -> Error {
    Error::io(format!("cannot write {}", at.display()), e)
}

/// `why`, and what else is to be known of it.
fn also(why: Error, more: &str) -> Error {
    match why {
        Error::Io(what, e) => Error::Io(format!("{what}, and {more}"), e),
        Error::Invalid(what) => Error::Invalid(format!("{what}; {more}")),
        why => why,
    }
}

/// `path`, as an index has it, below `dir`.
fn below(dir: &Path, path: &str) -> PathBuf {
    path.split('/').fold(dir.to_path_buf(), |d, n| d.join(n))
}

/// The directory that `path` is in, as the index has it: an empty text
/// for the one that files are restored to.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

/// A directory on the way to a file.
struct Directory {
    path: String,
    /// Whether it was made for this path, and is not one by another
    /// name that is the same one to the system, as `A` and `a` may be.
    made: bool,
    which: Option<Identity>,
}

/// A file with the bytes that the index has of it, where it is mapped.
struct File<'a> {
    path: String,
    bytes: Payload<'a>,
    which: Option<Identity>,
}

/// What was written to the staging directory. What else is there is of
/// someone else: it gets no place, and is not removed.
#[derive(Default)]
struct Staged<'a> {
    top: Option<Identity>,
    /// Each after the one it is in.
    directories: Vec<Directory>,
    /// The paths of those.
    known: HashSet<String>,
    files: Vec<File<'a>>,
}

impl Staged<'_> {
    /// Makes the directories on the way to `path` that are not there.
    fn directories_to(&mut self, path: &str, within: &Path) -> std::io::Result<()> {
        if self.known.contains(parent(path)) {
            return Ok(());
        }
        for (at, _) in path.match_indices('/') {
            let path = &path[..at];
            if self.known.contains(path) {
                continue;
            }
            let at = below(within, path);
            let made = match std::fs::create_dir(&at) {
                Ok(()) => true,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
                Err(e) => return Err(e),
            };
            self.known.insert(path.to_string());
            self.directories.push(Directory {
                path: path.to_string(),
                made,
                which: Identity::at(&at),
            });
        }
        Ok(())
    }

    /// Removes what was staged and the directory. It is an error if the
    /// directory has anything else, or is another by now.
    fn remove(&self, within: &Path) -> std::io::Result<()> {
        if crate::hook::fails("restore-clean") {
            return Err(std::io::Error::other("a test says so"));
        }
        // where the system does not say which is which, the directory
        // is still of this run alone
        let same =
            |at: &Path, which: &Option<Identity>| which.is_none() || Identity::at(at) == *which;
        if !same(within, &self.top) {
            return Err(std::io::Error::other("it is another directory by now"));
        }
        for file in &self.files {
            let at = below(within, &file.path);
            if same(&at, &file.which) {
                let _ = std::fs::remove_file(at);
            }
        }
        for directory in self.directories.iter().rev().filter(|d| d.made) {
            let at = below(within, &directory.path);
            if same(&at, &directory.which) {
                let _ = std::fs::remove_dir(at);
            }
        }
        std::fs::remove_dir(within)
    }
}

/// Every file that the index keeps, written below `within`.
fn write<'a>(
    index: &'a Index,
    to: &Path,
    within: &Path,
    staged: &mut Staged<'a>,
) -> Result<Restored> {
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
        staged.files.push(File {
            path: path.to_string(),
            bytes,
            which: Identity::of(&file),
        });
        write_to(&mut file, &bytes).map_err(failed)?;
        done.files += 1;
        done.bytes += bytes.len();
        Ok(())
    })?;
    Ok(done)
}

/// What was placed, in its order.
enum Placed {
    Directory(PathBuf, Option<Identity>),
    /// A file and which one it is, and for a second name the staged
    /// file that it is one of.
    File(PathBuf, Option<Identity>, Option<PathBuf>),
}

/// What was staged placed below `to`, which was the directory `top` and
/// empty when it was looked at, and may not be any more: nothing takes
/// the place of what is there. After an error what was placed is taken
/// away again, and nothing else.
fn place(within: &Path, staged: &Staged, to: &Path, top: &Option<Identity>) -> Result<()> {
    let mut placed = Vec::new();
    let done = place_all(within, staged, to, top, &mut placed);
    let Err(why) = done else {
        return Ok(());
    };
    let mut left = 0;
    for one in placed.into_iter().rev() {
        // another may have the name by now
        let at = match one {
            Placed::Directory(at, which) => {
                if which.is_some() && Identity::at(&at) == which {
                    // one that someone wrote a file to is not empty
                    let _ = std::fs::remove_dir(&at);
                }
                at
            }
            Placed::File(at, which, staged) => {
                let ours = match (&which, staged) {
                    (Some(_), _) => Identity::at(&at) == which,
                    (None, Some(staged)) => same_file::is_same_file(&at, staged).unwrap_or(false),
                    (None, None) => false,
                };
                if ours {
                    let _ = std::fs::remove_file(&at);
                }
                at
            }
        };
        left += u64::from(std::fs::symlink_metadata(&at).is_ok());
    }
    Err(match left {
        0 => why,
        left => also(
            why,
            &format!(
                "{left} of the names that were placed in {} stay: someone else wrote there, or what has the name is not known to be what was placed",
                to.display()
            ),
        ),
    })
}

fn place_all(
    within: &Path,
    staged: &Staged,
    to: &Path,
    top: &Option<Identity>,
    placed: &mut Vec<Placed>,
) -> Result<()> {
    // which directory each path of one is, by which a file is known to
    // be placed there and not in another that got its name
    let mut which: HashMap<&str, Option<Identity>> = HashMap::from([("", top.clone())]);
    let same = |path: &str, which: &HashMap<&str, Option<Identity>>| {
        let at = below(to, path);
        let known = which.get(path).and_then(Option::as_ref);
        match known.is_none() || Identity::at(&at).as_ref() == known {
            true => Ok(()),
            false => Err(cannot(
                &at,
                std::io::Error::other("another directory has that name now"),
            )),
        }
    };
    for directory in &staged.directories {
        let at = below(to, &directory.path);
        same(parent(&directory.path), &which)?;
        if directory.made {
            std::fs::create_dir(&at).map_err(|e| cannot(&at, e))?;
        }
        let this = Identity::at(&at);
        if directory.made {
            placed.push(Placed::Directory(at, this.clone()));
        } else if this.is_some() && !which.values().any(|w| *w == this) {
            return Err(cannot(
                &at,
                std::io::Error::other("another directory has that name now"),
            ));
        }
        which.insert(&directory.path, this);
        same(parent(&directory.path), &which)?;
    }
    for file in &staged.files {
        let (from, at) = (below(within, &file.path), below(to, &file.path));
        same(parent(&file.path), &which)?;
        if file.which.is_some() && Identity::at(&from) != file.which {
            return Err(cannot(
                &at,
                std::io::Error::other("another file has the name of the staged one now"),
            ));
        }
        // a second name for the file, which is an error if the name is
        // taken: a rename would put the file in the place of that one
        let named = match crate::hook::fails("restore-name") {
            true => Err(std::io::ErrorKind::Unsupported.into()),
            false => std::fs::hard_link(&from, &at),
        };
        let unread = |e| Error::io(format!("cannot read {} again", at.display()), e);
        let this = match named {
            Ok(()) => {
                let which = file.which.clone();
                placed.push(Placed::File(at.clone(), which, Some(from.clone())));
                same_file::Handle::from_path(&from)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(cannot(&at, e)),
            // a file system without such names, as FAT
            Err(_) => {
                let mut copy = std::fs::File::create_new(&at).map_err(|e| cannot(&at, e))?;
                placed.push(Placed::File(at.clone(), Identity::of(&copy), None));
                write_to(&mut copy, &file.bytes).map_err(|e| cannot(&at, e))?;
                same_file::Handle::from_file(copy)
            }
        }
        .map_err(unread)?;
        crate::hook::stop("restore-placed");
        // the directory may have become another as the file was placed,
        // the file another, and the bytes others since they were staged
        same(parent(&file.path), &which)?;
        let mut now = std::fs::File::open(&at).map_err(unread)?;
        let named = now.try_clone().and_then(same_file::Handle::from_file);
        let why = if named.map_err(unread)? != this {
            "another file has that name now"
        } else if !has(&mut now, &file.bytes).map_err(unread)? {
            "it has other bytes than were written"
        } else {
            continue;
        };
        return Err(cannot(&at, std::io::Error::other(why)));
    }
    Ok(())
}

/// The bytes written to `to`, a piece at a time.
fn write_to(to: &mut std::fs::File, bytes: &Payload) -> std::io::Result<()> {
    let mut pieces = bytes.pieces();
    while let Some(piece) = pieces.next_piece().map_err(as_io)? {
        to.write_all(piece)?;
    }
    Ok(())
}

/// Whether the file has these bytes and no more.
fn has(file: &mut std::fs::File, bytes: &Payload) -> std::io::Result<bool> {
    if file.metadata()?.len() != bytes.len() {
        return Ok(false);
    }
    let mut part = Vec::new();
    let mut pieces = bytes.pieces();
    while let Some(piece) = pieces.next_piece().map_err(as_io)? {
        part.resize(piece.len(), 0);
        let part = &mut part[..];
        match file.read_exact(part) {
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
            read => read?,
        }
        if part != piece {
            return Ok(false);
        }
    }
    Ok(true)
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
