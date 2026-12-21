use std::io::{self, Read, Write};

use aws_lc_rs::digest::{Context, SHA256, SHA512};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const BUFFER: usize = 1024 * 1024;

/// Two independent digests, so a future break of one does not void the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Digests {
    pub sha256: String,
    pub sha512: String,
    pub size: u64,
}

pub fn hash_reader(reader: impl Read) -> io::Result<Digests> {
    copy_and_hash(reader, io::sink())
}

/// Hashes the bytes in the same pass that copies them, so the recorded digest
/// describes what was read from the source and not a later re-read.
pub(crate) fn copy_and_hash(mut reader: impl Read, mut writer: impl Write) -> io::Result<Digests> {
    let mut sha256 = Context::new(&SHA256);
    let mut sha512 = Context::new(&SHA512);
    let mut size = 0u64;
    let mut buffer = vec![0u8; BUFFER];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let chunk = &buffer[..read];
        sha256.update(chunk);
        sha512.update(chunk);
        writer.write_all(chunk)?;
        size += read as u64;
    }
    Ok(Digests { sha256: hex::encode(sha256.finish()), sha512: hex::encode(sha512.finish()), size })
}

pub fn normalize_sha256(value: &str) -> Result<String> {
    let value = value.trim().to_ascii_lowercase();
    match hex::decode(&value) {
        Ok(bytes) if bytes.len() == 32 => Ok(value),
        _ => Err(Error::BadDigest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_published_test_vectors() {
        let digests = hash_reader(&b"abc"[..]).unwrap();
        assert_eq!(digests.size, 3);
        assert_eq!(
            digests.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(digests.sha512.starts_with("ddaf35a193617abacc417349ae204131"));
    }

    #[test]
    fn rejects_malformed_digests() {
        assert!(normalize_sha256("abc").is_err());
        assert!(normalize_sha256(&"g".repeat(64)).is_err());
        assert_eq!(normalize_sha256(&"AB".repeat(32)).unwrap(), "ab".repeat(32));
    }
}
