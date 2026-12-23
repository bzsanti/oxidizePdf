//! JPEG 2000 (JPX) decoding internals (#950).
//!
//! An own, pure-Rust decoder built under the maintainer decision recorded in
//! #950: third-party decoders are oracles, never product dependencies. P1 scope
//! is single-tile, lossless (5/3 wavelet) Part-1 codestreams; each submodule is
//! a transcription of Rec. ITU-T T.800 | ISO/IEC 15444-1 Annex C, validated
//! against the committee conformance vectors pinned under `dev-tools/jpx/`.

// M2 (codestream layer) consumes this module; until that lands the items are
// intentionally unreferenced. Remove this attribute together with the M2 merge.
#[allow(dead_code)]
pub(crate) mod mq;
