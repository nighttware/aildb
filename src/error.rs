//! The error of the library. A function returns it; only the command
//! turns it into a line and an exit status.

use std::fmt;
use std::io;

use crate::status;

#[derive(Debug)]
pub enum Error {
    /// The arguments are not those of a command.
    Usage(String),
    /// A file of aildb or an input is not valid.
    Invalid(String),
    /// The system refused something; the text says what was being done.
    Io(String, io::Error),
    /// Another process is writing the same file.
    Busy(String),
    /// The file was written and its durability could not be confirmed.
    Unconfirmed(String, io::Error),
    /// The embedding engine failed.
    Embedding(String),
    /// The embedding engine could not read an image it was given:
    /// its bytes are no picture that it makes one of. It is of the
    /// image and not of the model, which embeds the next one, and
    /// of the bytes alone: what the machine lacked at that moment,
    /// as memory, is `Embedding`.
    Image(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn invalid(text: impl Into<String>) -> Error {
        Error::Invalid(text.into())
    }

    pub fn io(doing: impl Into<String>, e: io::Error) -> Error {
        Error::Io(doing.into(), e)
    }

    /// The exit status of a command that ends with this error.
    pub fn status(&self) -> i32 {
        match self {
            Error::Usage(_) => status::USAGE,
            Error::Invalid(_) => status::INVALID,
            Error::Io(..) => status::IO,
            Error::Busy(_) => status::BUSY,
            Error::Unconfirmed(..) => status::UNCONFIRMED,
            Error::Embedding(_) => status::EMBEDDING,
            Error::Image(_) => status::INVALID,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usage(t)
            | Error::Invalid(t)
            | Error::Busy(t)
            | Error::Embedding(t)
            | Error::Image(t) => f.write_str(t),
            Error::Io(t, e) | Error::Unconfirmed(t, e) => write!(f, "{t}: {e}"),
        }
    }
}

impl std::error::Error for Error {}
