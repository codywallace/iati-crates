// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{Error, Evidence, MAX_BYTES, Result};
use sha2::{Digest, Sha256};
use std::time::{Duration, UNIX_EPOCH};

/// Initial origin is distinct from whether this copy was replayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Provided,
    Gateway,
}

impl Evidence {
    pub fn origin(&self) -> Origin {
        self.origin
    }
    pub fn replayed(&self) -> bool {
        self.replayed
    }
    /// Stable receipt format. Keep snapshots private, as reports may contain
    /// source text. Pin the returned digest separately in a trusted manifest.
    pub fn snapshot(&self) -> Result<(Vec<u8>, [u8; 32])> {
        let t = self
            .received
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::CorruptSnapshot)?;
        let mut bytes = Vec::with_capacity(17 + self.raw.len());
        bytes.extend_from_slice(b"IAV1");
        bytes.push(u8::from(self.origin == Origin::Gateway));
        bytes.extend_from_slice(&t.as_secs().to_le_bytes());
        bytes.extend_from_slice(&t.subsec_nanos().to_le_bytes());
        bytes.extend_from_slice(&self.raw);
        let sha = Sha256::digest(&bytes).into();
        Ok((bytes, sha))
    }
    /// Validate the entire receipt, including retrieval time and origin.
    /// Integrity alone does not authenticate an untrusted manifest.
    pub fn replay(bytes: &[u8], expected: [u8; 32]) -> Result<Self> {
        if bytes.len() > 17 + MAX_BYTES {
            return Err(Error::TooLarge);
        }
        if bytes.len() < 17
            || !bytes.starts_with(b"IAV1")
            || Sha256::digest(bytes)[..] != expected
            || bytes[4] > 1
        {
            return Err(Error::CorruptSnapshot);
        }
        let seconds = u64::from_le_bytes(bytes[5..13].try_into().unwrap());
        let nanos = u32::from_le_bytes(bytes[13..17].try_into().unwrap());
        if nanos >= 1_000_000_000 {
            return Err(Error::CorruptSnapshot);
        }
        let mut ev = Self::parse(&bytes[17..])?;
        ev.received = UNIX_EPOCH
            .checked_add(Duration::new(seconds, nanos))
            .ok_or(Error::CorruptSnapshot)?;
        if bytes[4] == 1 {
            ev.origin = Origin::Gateway
        }
        ev.replayed = true;
        Ok(ev)
    }
}
