//! Fast 128-bit identities for the rebuildable analysis cache. Saved reviews, training
//! attempts and downloaded originals keep the SHA-256 identifiers stored with them.
use crate::Result;
use rusqlite::{ToSql, types::ToSqlOutput};
use serde::Serialize;
use std::{io::Read, path::Path};
use xxhash_rust::xxh3::{Xxh3, xxh3_128};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fingerprint([u8; 16]);
impl Fingerprint {
    pub(crate) fn of(value: &impl Serialize) -> Result<Self> {
        Ok(xxh3_128(&serde_json::to_vec(value)?).into())
    }
    pub(crate) fn file(path: &Path) -> Result<Self> {
        let mut file = std::fs::File::open(path)?;
        let mut hash = Xxh3::new();
        let mut buffer = vec![0; 1 << 20];
        loop {
            match file.read(&mut buffer)? {
                0 => return Ok(hash.digest128().into()),
                size => hash.update(&buffer[..size]),
            }
        }
    }
    /// The identity of what follows this one, such as the next position in a game.
    pub(crate) fn then(self, step: &[u8]) -> Self {
        let mut hash = Xxh3::new();
        hash.update(&self.0);
        hash.update(step);
        hash.digest128().into()
    }
}
impl From<u128> for Fingerprint {
    fn from(hash: u128) -> Self {
        Self(hash.to_be_bytes())
    }
}
impl std::fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&hex::encode(self.0))
    }
}
impl ToSql for Fingerprint {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.0[..].into())
    }
}
