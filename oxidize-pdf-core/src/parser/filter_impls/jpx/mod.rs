//! JPEG 2000 (JPX) decoding internals (#950).
//!
//! An own, pure-Rust decoder built under the maintainer decision recorded in
//! #950: third-party decoders are oracles, never product dependencies. P1 scope
//! is single-tile, lossless (5/3 wavelet) Part-1 codestreams; each submodule is
//! a transcription of Rec. ITU-T T.800 | ISO/IEC 15444-1 Annexes A-C,
//! validated against the committee conformance vectors pinned under
//! `dev-tools/jpx/`.

// M2 lands the codestream layer: marker parsing, tile geometry and strict
// scope rejections. Nothing is wired into `filters.rs` until P1 is complete
// (M4/M5), so until then the items are intentionally unreferenced. Remove
// both attributes together with the P1 dispatch merge; `mq` gets its first
// real consumer in M3, whose packet layer slices code-block codewords for it.
#[allow(dead_code)]
pub(crate) mod codestream;
#[allow(dead_code)]
pub(crate) mod mq;
