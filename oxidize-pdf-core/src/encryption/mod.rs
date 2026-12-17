//! PDF encryption support according to ISO 32000-1 Chapter 7.6
//!
//! This module provides encryption using RC4 40-bit and 128-bit algorithms,
//! AES-128 and AES-256 primitives and the password-based Standard Security
//! Handler (Revision 2, 3, 4, 5, and 6). Document read/write support depends on
//! the selected revision and API; these primitives do not imply every writer profile.
//!
//! Experimental feature `recipient-encryption` implements Adobe.PubSec via
//! `RecipientEncryption`: RSA-OAEP SHA-256 and AES-256-CBC. It provides
//! confidentiality, not authenticated integrity. The dependency finding that
//! originally blocked it (RUSTSEC-2023-0071 on `rsa 0.9`) is closed: this crate
//! resolves `rsa 0.10` and recovers recipient keys blinded. What remains open is
//! the independent security assessment of #642, so this is **not** a supported-use
//! declaration.
//! The legacy API remains unsupported.
//! [`PublicKeySecurityHandler`] is retained for source compatibility, but all
//! its cryptographic operations return an explicit error and permission checks
//! deny access. Its dictionary helpers only represent caller-supplied metadata;
//! they do not produce or validate a protected document.
//!
//! Certificate validation for digital signatures is a separate capability in
//! the `signatures` module (with the `signatures` feature). It does not enable
//! the separate `recipient-encryption` feature. [`SecurityHandler`] is a low-level extension interface
//! for crypt filters, not a certificate-aware document reader/writer integration.

mod aes;
mod crypt_filters;
mod embedded_files;
mod encryption_dict;
mod object_encryption;
mod permissions;
mod permissions_enforcement;
mod public_key;
mod rc4;
#[cfg(feature = "recipient-encryption")]
pub(crate) mod recipient;
#[cfg(feature = "recipient-encryption")]
pub use recipient::RecipientEncryption;
mod standard_security;

pub use aes::{generate_iv, try_generate_iv, Aes, AesError, AesKey, AesKeySize};
pub use crypt_filters::{AuthEvent, CryptFilterManager, FunctionalCryptFilter, SecurityHandler};
pub use embedded_files::{EmbeddedFileEncryption, ExtendedEncryptionDict};
pub use encryption_dict::{
    CryptFilter, CryptFilterMethod, EncryptionAlgorithm, EncryptionDictionary, StreamFilter,
    StringFilter,
};
pub use object_encryption::{DocumentEncryption, ObjectEncryptor};
pub use permissions::{PermissionFlags, Permissions};
pub use permissions_enforcement::{
    LogLevel, PermissionCallback, PermissionCheckResult, PermissionEvent, PermissionOperation,
    PermissionsValidator, RuntimePermissions, RuntimePermissionsBuilder,
};
pub use public_key::{PublicKeyEncryptionDict, PublicKeySecurityHandler, Recipient, SubFilter};
pub use rc4::{Rc4, Rc4Key};
pub use standard_security::{
    compute_hash_r6_algorithm_2b, EncryptionKey, OwnerPassword, SecurityHandlerRevision,
    StandardSecurityHandler, UserPassword,
};

#[cfg(test)]
mod tests;
