//! JPEG 2000 (JPX) decoding internals (#950).
//!
//! An own, pure-Rust decoder built under the maintainer decision recorded in
//! #950: third-party decoders are oracles, never product dependencies. P1 scope
//! is single-tile, lossless (5/3 wavelet) Part-1 codestreams; each submodule is
//! a transcription of Rec. ITU-T T.800 | ISO/IEC 15444-1 Annexes A-D,
//! validated against the committee conformance vectors pinned under
//! `dev-tools/jpx/`.
//!
//! M5 wires the pipeline into `filters.rs` (`Filter::JPXDecode`), so every
//! layer is now referenced from the crate root. P2 will add the lossy 9-7
//! transform, multi-tile and the remaining progression orders.
pub(crate) mod codestream;
pub(crate) mod decoder;
pub(crate) mod dwt;
pub(crate) mod ebcot;
pub(crate) mod mq;
pub(crate) mod packet;
