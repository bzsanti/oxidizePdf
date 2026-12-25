//! JPEG 2000 (JPX) decoding internals (#950).
//!
//! An own, pure-Rust decoder built under the maintainer decision recorded in
//! #950: third-party decoders are oracles, never product dependencies. P1 scope
//! is single-tile, lossless (5/3 wavelet) Part-1 codestreams; each submodule is
//! a transcription of Rec. ITU-T T.800 | ISO/IEC 15444-1 Annexes A-D,
//! validated against the committee conformance vectors pinned under
//! `dev-tools/jpx/`.

// M2 landed the codestream layer, M3 the packet layer, M4 the Tier-1
// bit-model. Nothing is wired into `filters.rs` until P1 is complete (M5),
// so until then the items are intentionally unreferenced from the crate
// root. Remove all four attributes together with the P1 dispatch merge.
#[allow(dead_code)]
pub(crate) mod codestream;
#[allow(dead_code)]
pub(crate) mod decoder;
#[allow(dead_code)]
pub(crate) mod dwt;
#[allow(dead_code)]
pub(crate) mod ebcot;
#[allow(dead_code)]
pub(crate) mod mq;
#[allow(dead_code)]
pub(crate) mod packet;
