//! The error type of the library.

use std::path::PathBuf;

/// Everything that can go wrong while reading game data or building a set.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// A file does not have the expected layout.
    #[error("{file}: {message}")]
    Format { file: String, message: String },
    /// The user asked for something that cannot be done with the data at hand.
    #[error("{0}")]
    Input(String),
}

impl Error {
    /// A read error for `path`.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    /// A layout error in `file`.
    pub fn format(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Format {
            file: file.into(),
            message: message.into(),
        }
    }
}
