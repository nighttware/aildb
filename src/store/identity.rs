//! Which file a file is, whatever name it has: what is removed is the
//! file that was made, and not another that has its name by now.

use std::fs::File;
use std::path::Path;

/// The number that the file system gives a file and the time the file
/// was made, as text: a number is given again once its file is gone,
/// and not with the same time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity(String);

impl Identity {
    /// Of a file that is open; nothing where the system does not say
    /// when a file was made.
    pub fn of(file: &File) -> Option<Identity> {
        let about = file.metadata().ok()?;
        let made = about.created().ok()?;
        let made = made.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        #[cfg(unix)]
        let number = std::os::unix::fs::MetadataExt::ino(&about);
        // the standard library has no number of a file there
        #[cfg(not(unix))]
        let number = {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            let file = file.try_clone().ok()?;
            same_file::Handle::from_file(file).ok()?.hash(&mut hasher);
            hasher.finish()
        };
        Some(Identity(format!("{number:x}.{made:x}")))
    }

    /// Of the file that has the name now; nothing for a link and for
    /// what is no file.
    pub fn at(path: &Path) -> Option<Identity> {
        let file = std::fs::symlink_metadata(path).ok()?.is_file();
        file.then(|| File::open(path).ok())
            .flatten()
            .and_then(|file| Identity::of(&file))
    }

    /// The identity that `text` is, as `as_str` gives it.
    pub fn parse(text: &str) -> Option<Identity> {
        let (number, made) = text.split_once('.')?;
        let number = u64::from_str_radix(number, 16).ok()?;
        let made = u128::from_str_radix(made, 16).ok()?;
        Some(Identity(format!("{number:x}.{made:x}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
