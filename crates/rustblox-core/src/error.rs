//! A single, small error type shared by every RustBlox crate.
//!
//! Parsing a corrupt place file, a bad command line flag and a failed HTTP request all end
//! up here. Using one string-carrying error type instead of a `thiserror`-style enum keeps
//! the dependency-free promise of the project while still being pleasant to read in a CLI.

use std::fmt;

/// The error type used across RustBlox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    /// Creates an error from anything string-like.
    pub fn new(message: impl Into<String>) -> Self {
        Error { message: message.into() }
    }

    /// The human readable message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Prefixes the message with some context, e.g. `"parse chunk INST"`.
    pub fn context(self, context: impl AsRef<str>) -> Self {
        Error::new(format!("{}: {}", context.as_ref(), self.message))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Error::new(message)
    }
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Error::new(message)
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::new(error.to_string())
    }
}

impl From<std::num::ParseIntError> for Error {
    fn from(error: std::num::ParseIntError) -> Self {
        Error::new(error.to_string())
    }
}

impl From<std::num::ParseFloatError> for Error {
    fn from(error: std::num::ParseFloatError) -> Self {
        Error::new(error.to_string())
    }
}

impl From<std::string::FromUtf8Error> for Error {
    fn from(error: std::string::FromUtf8Error) -> Self {
        Error::new(error.to_string())
    }
}

/// `Result` with RustBlox's [`Error`] as the error type.
pub type Result<T> = std::result::Result<T, Error>;

/// Fails with a formatted message.
///
/// ```
/// # use rustblox_core::{err, Error};
/// let error = err!("bad value {}", 3);
/// assert_eq!(error.to_string(), "bad value 3");
/// ```
#[macro_export]
macro_rules! err {
    ($($arg:tt)*) => {
        $crate::error::Error::new(format!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_wraps_message() {
        let error = Error::new("boom").context("while parsing");
        assert_eq!(error.to_string(), "while parsing: boom");
    }

    #[test]
    fn converts_from_io_error() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "nope");
        let error = Error::from(io);
        assert!(error.message().contains("nope"));
    }
}
