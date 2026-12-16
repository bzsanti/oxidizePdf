//! SHA-256 helpers for contract fixtures.
//!
//! The `digest 0.11` output type (`crypto_common::Array`) does not implement
//! `core::fmt::LowerHex`, so `format!("{:x}", Sha256::digest(..))` no longer
//! compiles. Fixtures that compare lowercase hex digests use this helper.

use sha2::{Digest, Sha256};

/// Lowercase hex representation of the SHA-256 digest of `data`.
pub fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
