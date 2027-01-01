//! The index of a repository of git that is not on the disk
//! (`docs/index.md`, "A repository"): a copy of its last commit is
//! made for the run and removed after it, and the index is a file of
//! its own, which keeps the repository and the commit it is of.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

use crate::error::{Error, Result};
use crate::store::Index;
use crate::store::writer::held;

use super::tree::git_alone;
use super::{Options, Progress, Summary, as_it_is, run_at, state};

/// The section of the root that says what repository an index is of.
pub const REPOSITORY: &str = "repository";

/// The repository an index is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// Where it is, with no password and no token.
    pub url: String,
    /// The commit the index is of, in hexadecimal; empty while a run
    /// has not come to its end.
    pub commit: String,
    /// The version of aildb that wrote it: another one may read a
    /// file otherwise, and looks at every file again.
    pub aildb: String,
}

impl Origin {
    /// The section, with how many names of the commit are no file that
    /// is indexed: no list of the index has them, and a run that
    /// fetches nothing says their number too.
    pub(super) fn encode(&self, no_files: u64) -> Vec<u8> {
        json!({
            "url": self.url,
            "commit": self.commit,
            "aildb": self.aildb,
            "no_files": no_files,
        })
        .to_string()
        .into_bytes()
    }
}

/// How many names of its commit the sections of an index say are no
/// file; nothing where they do not say it, as those of the index of a
/// directory, and of one that was made before 0.5.0 was released.
pub(super) fn no_files(sections: &BTreeMap<String, Vec<u8>>) -> Result<Option<u64>> {
    let Some(bytes) = sections.get(REPOSITORY) else {
        return Ok(None);
    };
    let section: Json = serde_json::from_slice(bytes).map_err(|_| not_valid())?;
    match section.get("no_files") {
        None => Ok(None),
        Some(n) => n.as_u64().map(Some).ok_or_else(not_valid),
    }
}

fn not_valid() -> Error {
    Error::invalid("the section of the repository of the index is not valid")
}

/// The repository that the sections of an index say it is of; nothing
/// for the index of a directory.
pub fn origin(sections: &BTreeMap<String, Vec<u8>>) -> Result<Option<Origin>> {
    let Some(bytes) = sections.get(REPOSITORY) else {
        return Ok(None);
    };
    let read = || {
        let v: Json = serde_json::from_slice(bytes).ok()?;
        let text = |key: &str| v.get(key)?.as_str().map(str::to_string);
        Some(Origin {
            url: text("url")?,
            commit: text("commit")?,
            aildb: text("aildb")?,
        })
    };
    read().map(Some).ok_or_else(not_valid)
}

/// Whether the index at `file` is of a repository: it is refreshed
/// from there, and never from a directory it lies in.
pub fn of_repository(file: &Path) -> Result<bool> {
    match is_there(file)? {
        true => Ok(origin(&Index::open(file)?.root().sections)?.is_some()),
        false => Ok(false),
    }
}

/// Whether anything has the name; that it cannot be looked at is an
/// error, and does not say that nothing has.
pub(super) fn is_there(file: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(file) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io(format!("cannot look at {}", file.display()), e)),
    }
}

/// What an index was when a run on a repository began. An append gives
/// it another sequence, and whatever makes it anew, which begins the
/// sequence again, puts another file in its place: the file is held
/// open, so that no other is given its number.
#[derive(PartialEq, Eq)]
pub(super) struct Seen {
    origin: Origin,
    sequence: u64,
    file: same_file::Handle,
}

impl Seen {
    /// The index `file` and what it is, which must be of the repository
    /// `url`. Where another file gets the name between the two, they
    /// are not of each other, and no later look finds the same.
    fn open(file: &Path, url: &str) -> Result<(Seen, Index)> {
        let held = held(file)?;
        let index = Index::open(file)?;
        let seen = Seen {
            origin: ours(&index, file, url)?,
            sequence: index.root().sequence,
            file: held,
        };
        Ok((seen, index))
    }
}

fn written_meanwhile(file: &Path) -> Error {
    Error::Busy(format!(
        "another process wrote or moved {} while the repository was asked for: the command again refreshes it",
        file.display()
    ))
}

/// What a run on a repository gives the writer of the index: what the
/// files are of, and what the index was before they were fetched.
pub(super) struct Fetched<'a> {
    pub origin: &'a Origin,
    seen: Option<Seen>,
}

impl Fetched<'_> {
    /// Asked under the lock, where nothing changes any more: an error
    /// if the index that is there now is not the one that was seen,
    /// since another run may have made it of something else or of a
    /// later commit while this one fetched.
    pub fn may_write(&self, file: &Path) -> Result<()> {
        let (now, _) = Seen::open(file, &self.origin.url)?;
        match self.seen.as_ref() == Some(&now) {
            true => Ok(()),
            false => Err(written_meanwhile(file)),
        }
    }

    /// The same, where no index is there now.
    pub fn may_make(&self, file: &Path) -> Result<()> {
        match self.seen {
            None => Ok(()),
            Some(_) => Err(written_meanwhile(file)),
        }
    }
}

/// What a run on a repository did.
pub struct Indexed {
    pub summary: Summary,
    pub file: PathBuf,
    pub origin: Origin,
}

/// The index of the repository at `from`, an address that git takes
/// or a path, made or refreshed as `run` does it for a directory. It
/// is the file `to`, or one of the name of the repository with
/// `.aildb` after it in the directory the program is in.
///
/// An index that is of the last commit already is left as it is, and
/// nothing is fetched. Otherwise the last commit is fetched whole, and
/// of its files those that the index has not with the same bytes are
/// embedded. A file that is there and is not an index of this
/// repository is never written.
pub fn run_repository(
    from: &str,
    to: Option<&Path>,
    options: &Options,
    progress: &mut dyn FnMut(Progress),
) -> Result<Indexed> {
    if from.is_empty() {
        return Err(Error::Usage("the repository has no name".into()));
    }
    // a path is kept whole, so that the same repository has the same
    // name from every directory
    let local = std::fs::canonicalize(from).ok().filter(|p| p.is_dir());
    // nothing of git is there, but a token may be, which would be in
    // the index, in its name and in what is said of an error
    if local.is_none() && from.contains("://") && from.contains(['?', '#']) {
        return Err(Error::Usage(
            "the address of a repository has no ? and no #: what follows one may be a password, \
             and git has other ways to be given it; one that is of a name is written %3F or %23"
                .into(),
        ));
    }
    let whole = match &local {
        Some(path) => path
            .to_str()
            .map(usual)
            .ok_or_else(|| Error::Usage(format!("{} is not UTF-8", path.display())))?,
        None => from.to_string(),
    };
    let url = match &local {
        Some(_) => whole.clone(),
        None => without_secret(from),
    };
    let file = match to {
        Some(to) => to.to_path_buf(),
        None => PathBuf::from(format!("{}.aildb", name_of(&whole)?)),
    };
    let had = match is_there(&file)? {
        true => Some(Seen::open(&file, &url)?.0),
        false => None,
    };
    if had.is_none() && options.model.is_none() {
        return Err(Error::Usage(
            "a repository that has no index needs a model: -m FILE".into(),
        ));
    }
    let git = Git {
        from: &whole,
        url: &url,
    };
    let commit = git.last()?;
    crate::hook::stop("repository-asked");
    let origin = Origin {
        url: url.clone(),
        commit,
        aildb: env!("CARGO_PKG_VERSION").to_string(),
    };
    if had.as_ref().is_some_and(|h| h.origin == origin) {
        // what is said is of the index that has this commit
        let (now, index) = Seen::open(&file, &url)?;
        if had.as_ref() != Some(&now) {
            return Err(written_meanwhile(&file));
        }
        if let Some(summary) = as_it_is(&index, options)? {
            return Ok(Indexed {
                summary,
                file,
                origin,
            });
        }
    }
    let copy = Copy::new()?;
    // the commit that came is the one the index is of: another may
    // have been pushed since the first was asked for
    let origin = Origin {
        commit: git.fetch(&copy.files())?,
        ..origin
    };
    crate::hook::stop("repository-fetched");
    let fetched = Fetched {
        origin: &origin,
        seen: had,
    };
    let summary = run_at(
        &copy.files(),
        &file,
        Some(&fetched),
        options,
        None,
        progress,
    )?;
    // a run that was told to end has a part of the commit alone
    let origin = match summary.stopped {
        true => Origin {
            commit: String::new(),
            ..origin
        },
        false => origin,
    };
    Ok(Indexed {
        summary,
        file,
        origin,
    })
}

/// What the index `file` is of, which must be the repository `url`.
fn ours(index: &Index, file: &Path, url: &str) -> Result<Origin> {
    let sections = &index.root().sections;
    match origin(sections)? {
        Some(o) if o.url == url => {
            state(sections, file)?;
            Ok(o)
        }
        Some(o) => Err(Error::Usage(format!(
            "{} is the index of the repository {}: -o names another file",
            file.display(),
            o.url
        ))),
        None => Err(Error::Usage(format!(
            "{} is no index of a repository: -o names another file",
            file.display()
        ))),
    }
}

/// A whole path as git takes it: Windows gives one with `\\?\` before
/// it, which git does not read. No path of another system begins so.
fn usual(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_string(),
        },
        None => path.to_string(),
    }
}

/// An address without what opens it: the name and the password of an
/// address of HTTP, where a token may be either, and the password of
/// any other.
fn without_secret(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (host, path) = match rest.find(['/', '?', '#']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let Some((user, place)) = host.rsplit_once('@') else {
        return url.to_string();
    };
    let http = scheme.to_ascii_lowercase().starts_with("http");
    match user.split_once(':') {
        _ if http => format!("{scheme}://{place}{path}"),
        Some((name, _)) => format!("{scheme}://{name}@{place}{path}"),
        None => url.to_string(),
    }
}

/// What git said of the repository `from`, which is shown as `url`.
/// Git names a part of an address too, and not only the whole of it:
/// what opens it is taken out wherever it is.
fn without_secrets(said: &str, from: &str, url: &str) -> String {
    let said = said.replace(from, url);
    let Some((scheme, rest)) = from.split_once("://") else {
        return said;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let Some((user, _)) = host.rsplit_once('@') else {
        return said;
    };
    let (name, password) = user.split_once(':').unwrap_or((user, ""));
    let http = scheme.to_ascii_lowercase().starts_with("http");
    let mut said = match http {
        true => said.replace(&format!("{user}@"), ""),
        false => said.replace(&format!("{user}@"), &format!("{name}@")),
    };
    if !password.is_empty() {
        said = said.replace(password, "***");
    }
    // a token may be the name; a short one is a word of any sentence
    if http && name.len() >= 16 {
        said = said.replace(name, "***");
    }
    said
}

/// The last name of an address or of a path, without `.git`.
fn name_of(url: &str) -> Result<String> {
    let url = url.trim_end_matches(['/', '\\']);
    let url = url
        .strip_suffix("/.git")
        .or_else(|| url.strip_suffix(r"\.git"))
        .unwrap_or(url);
    let last = url.rsplit(['/', '\\', ':']).next().unwrap_or("");
    let name = last.strip_suffix(".git").unwrap_or(last);
    match name {
        "" | "." | ".." => Err(Error::Usage(format!(
            "{} says no name for the index: -o names its file",
            without_secret(url)
        ))),
        name => Ok(name.to_string()),
    }
}

/// The attributes of a file that git writes with the bytes it has.
const AS_IT_IS: &str = "* -text !eol !ident !filter !working-tree-encoding\n";

/// The commands of git that a run needs, of one repository.
struct Git<'a> {
    from: &'a str,
    url: &'a str,
}

impl Git<'_> {
    /// What git prints for `args`. It may ask for a password on the
    /// terminal; what it says of an error has no secret of the address.
    fn run(&self, args: &[&std::ffi::OsStr]) -> Result<String> {
        let out = git_alone()
            .args(args)
            .output()
            .map_err(|e| Error::io("cannot start git, which reads a repository", e))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        let said = without_secrets(&String::from_utf8_lossy(&out.stderr), self.from, self.url);
        let said: Vec<&str> = said
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        Err(Error::io(
            format!("git cannot read {}", self.url),
            std::io::Error::other(said.join("; ")),
        ))
    }

    /// The last commit of the branch that the repository names.
    fn last(&self) -> Result<String> {
        let said = self.run(&[
            "ls-remote".as_ref(),
            "--".as_ref(),
            self.from.as_ref(),
            "HEAD".as_ref(),
        ])?;
        // the name is looked for in every one that ends with it, as
        // that of a branch `topic/HEAD`
        let head = said
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, name)| *name == "HEAD");
        match head {
            Some((commit, _)) => Ok(commit.to_string()),
            None => Err(Error::invalid(format!("{} has no commit", self.url))),
        }
    }

    /// The files of the last commit in the directory `to`, with the
    /// bytes the commit has, and the commit.
    fn fetch(&self, to: &Path) -> Result<String> {
        self.run(&[
            "clone".as_ref(),
            "--quiet".as_ref(),
            "--depth=1".as_ref(),
            // one on the disk is fetched as any other: git would take
            // its whole history, whatever the depth
            "--no-local".as_ref(),
            "--no-tags".as_ref(),
            "--no-checkout".as_ref(),
            "--".as_ref(),
            self.from.as_ref(),
            to.as_os_str(),
        ])?;
        // git changes a file as it writes it, by what the files
        // `.gitattributes` of the commit and the system say: its ends
        // of line, its encoding, or all of it by a program. What this
        // file says is before all of them
        let info = to.join(".git").join("info");
        std::fs::create_dir_all(&info)
            .and_then(|()| std::fs::write(info.join("attributes"), AS_IT_IS))
            .map_err(|e| Error::io(format!("cannot write below {}", info.display()), e))?;
        self.run(&[
            "-C".as_ref(),
            to.as_os_str(),
            "reset".as_ref(),
            "--quiet".as_ref(),
            "--hard".as_ref(),
        ])?;
        let said = self.run(&[
            "-C".as_ref(),
            to.as_os_str(),
            "rev-parse".as_ref(),
            "HEAD".as_ref(),
        ])?;
        Ok(said.trim().to_string())
    }
}

/// Makes a directory that no other user may read; the directory of
/// temporary files of Windows is of one user already.
pub(super) fn private_directory(at: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(at)
    }
    #[cfg(not(unix))]
    std::fs::create_dir(at)
}

/// How the name of a directory for a copy begins.
const COPY: &str = "aildb-repository.";

/// What the file `lock` of such a directory says: no other directory
/// is one, whatever its name.
const MARK: &str = "aildb keeps the copy of a repository here while it reads it\n";

/// A directory for the copy of a repository, which no one else may
/// read and which is removed when it is let go. The file `lock` in it
/// is locked for as long: the system lets go of it when a process is
/// killed, and the next run removes what such a one left. The file has
/// its mark once it is locked, so that a directory that is being made
/// is never taken for one that was left.
struct Copy {
    at: PathBuf,
    lock: Option<std::fs::File>,
}

impl Copy {
    fn new() -> Result<Copy> {
        let top = std::env::temp_dir();
        remove_left(&top);
        let mut n = 0u32;
        loop {
            let at = top.join(format!("{COPY}{}.{n}", std::process::id()));
            let cannot = |e| Error::io(format!("cannot make {}", at.display()), e);
            match private_directory(&at) {
                Ok(()) => {
                    // dropped, it takes the directory away
                    let mut copy = Copy { at, lock: None };
                    let cannot = |e| Error::io(format!("cannot make {}", copy.at.display()), e);
                    let mut lock =
                        std::fs::File::create_new(copy.at.join("lock")).map_err(cannot)?;
                    lock.try_lock()
                        .map_err(|e| cannot(e.into()))
                        .and_then(|()| lock.write_all(MARK.as_bytes()).map_err(cannot))?;
                    copy.lock = Some(lock);
                    return Ok(copy);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(cannot(e)),
            }
            n += 1;
        }
    }

    /// Where the files of the repository are.
    fn files(&self) -> PathBuf {
        self.at.join("files")
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        // a system may not remove a file that is open; nothing more
        // can be done for one that is not removed
        self.lock = None;
        let _ = std::fs::remove_dir_all(&self.at);
    }
}

/// Whether a name is one that `Copy` gives: its two numbers and no
/// more after how it begins.
fn names_a_copy(name: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    name.strip_prefix(COPY)
        .and_then(|rest| rest.split_once('.'))
        .is_some_and(|(process, n)| number(process) && number(n))
}

/// Removes the copies that runs which were killed left in `top`: those
/// of such a name whose lock has the mark and is held by none. One of
/// another user cannot be opened and stays, as does all that cannot be
/// removed, and one whose run was killed before the mark was written,
/// which has no file of a repository.
fn remove_left(top: &Path) {
    let Ok(listing) = std::fs::read_dir(top) else {
        return;
    };
    for item in listing.flatten() {
        let ours = item.file_name().to_str().is_some_and(names_a_copy);
        // a link is none: what it leads to is not looked at
        if !ours || !item.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        // another thing of the name `lock`, as a pipe, is not opened
        let at = item.path().join("lock");
        if !std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let Ok(mut lock) = std::fs::File::open(at) else {
            continue;
        };
        // the mark is read first: it is there only if the run that made
        // the directory has the lock or ended. Windows does not let a
        // file that is locked be read, which says the same
        let mut said = String::new();
        let marked = (&mut lock)
            .take(MARK.len() as u64 + 1)
            .read_to_string(&mut said)
            .is_ok_and(|_| said == MARK);
        if marked && lock.try_lock().is_ok() {
            drop(lock);
            let _ = std::fs::remove_dir_all(item.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Git, git_alone, name_of, usual, without_secret, without_secrets};

    /// A repository on the disk is fetched without its history, and
    /// the file that only the history has is not in the copy.
    #[test]
    fn a_path_is_fetched_without_its_history() {
        let top = tempfile::tempdir().unwrap();
        let (dir, to) = (top.path().join("a"), top.path().join("copy"));
        std::fs::create_dir(&dir).unwrap();
        let git = |at: &std::path::Path, args: &[&str]| {
            let out = git_alone()
                .arg("-C")
                .arg(at)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(out.status.success(), "{said}");
            String::from_utf8(out.stdout).unwrap()
        };
        git(&dir, &["init", "-q"]);
        for name in ["one", "two"] {
            std::fs::write(dir.join(name), name).unwrap();
            git(&dir, &["add", "."]);
            git(&dir, &["commit", "-qm", name]);
            if name == "one" {
                git(&dir, &["rm", "-q", name]);
            }
        }
        let from = usual(dir.canonicalize().unwrap().to_str().unwrap());
        let commit = Git {
            from: &from,
            url: &from,
        }
        .fetch(&to)
        .unwrap();
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]).trim(), commit);
        assert_eq!(git(&to, &["rev-list", "--count", "HEAD"]).trim(), "1");
        // the commit, its list and its one file
        let count = git(&to, &["count-objects", "-v"]);
        let objects: u32 = count
            .lines()
            .filter_map(|l| l.split_once(": "))
            .filter(|(key, _)| ["count", "in-pack"].contains(key))
            .map(|(_, n)| n.parse::<u32>().unwrap())
            .sum();
        assert_eq!(objects, 3, "{count}");
    }

    #[test]
    fn a_whole_path_is_one_that_git_takes() {
        for (given, taken) in [
            (r"\\?\C:\a\b", r"C:\a\b"),
            (r"\\?\UNC\host\share\b", r"\\host\share\b"),
            ("/srv/b", "/srv/b"),
        ] {
            assert_eq!(usual(given), taken);
        }
    }

    #[test]
    fn an_address_has_no_secret() {
        for (given, kept) in [
            ("https://github.com/a/b", "https://github.com/a/b"),
            (
                "https://token@github.com/a/b.git",
                "https://github.com/a/b.git",
            ),
            ("https://u:p@ss@host:8443/a@b", "https://host:8443/a@b"),
            ("ssh://git@host/a", "ssh://git@host/a"),
            ("ssh://git:secret@host:22/a", "ssh://git@host:22/a"),
            ("git@github.com:a/b.git", "git@github.com:a/b.git"),
        ] {
            assert_eq!(without_secret(given), kept);
        }
    }

    #[test]
    fn what_git_says_has_no_secret() {
        const TOKEN: &str = "ghp_0123456789abcdef";
        for (from, said, shown) in [
            // the whole address, and the part that git for Windows names
            (
                "file://user:secret@/C:/none",
                "fatal: '//user:secret@/C:/none' is none; file://user:secret@/C:/none",
                "fatal: '//user@/C:/none' is none; file://user@/C:/none".to_string(),
            ),
            (
                &format!("https://{TOKEN}@host/a"),
                &format!("no password for 'https://{TOKEN}@host': {TOKEN}"),
                "no password for 'https://host': ***".to_string(),
            ),
            (
                "https://u:p4ss@host/a",
                "u:p4ss@host refused p4ss",
                "host refused ***".to_string(),
            ),
            (
                "ssh://git@host/a",
                "git@host: no",
                "git@host: no".to_string(),
            ),
            ("../b", "'../b' is none", "'../b' is none".to_string()),
        ] {
            assert_eq!(without_secrets(said, from, &without_secret(from)), shown);
        }
    }

    #[test]
    fn the_name_of_a_repository() {
        for (given, name) in [
            ("https://github.com/a/b", "b"),
            ("https://github.com/a/b.git/", "b"),
            ("git@github.com:b.git", "b"),
            ("/srv/b/.git", "b"),
            (r"C:\a\b", "b"),
            (r"C:\a\b\.git", "b"),
            ("../b", "b"),
        ] {
            assert_eq!(name_of(given).unwrap(), name);
        }
        assert!(name_of("/").is_err());
        assert!(name_of("..").is_err());
    }
}
