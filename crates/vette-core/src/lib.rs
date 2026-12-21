//! Evidence storage and chain of custody. No network, no database, no UI:
//! everything that decides whether evidence is intact lives here.

mod case;
mod hash;
mod ledger;

pub use case::{Case, Evidence, Problem, VerifyReport};
pub use hash::{Digests, hash_reader, normalize_sha256};
pub use ledger::{Action, Event, Head, Record, Role};

use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("ledger entry {seq}: {reason}")]
    Ledger { seq: u64, reason: String },
    #[error("{0} is not an empty directory")]
    CaseExists(PathBuf),
    #[error("{0} is not a regular file")]
    NotAFile(PathBuf),
    #[error("not a SHA-256 value: expected 64 hex characters")]
    BadDigest,
    #[error("acquisition hash mismatch: expected {expected}, read {actual}; evidence not stored")]
    AcquisitionMismatch { expected: String, actual: String },
    #[error("stored object {0} does not match its own name; the evidence store is damaged")]
    DamagedObject(String),
    #[error("actor must not be empty")]
    EmptyActor,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Attaches the path to an I/O error; a bare "permission denied" is useless in a case log.
trait IoContext<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.into(), source })
    }
}
