//! Lossless output and resource policy for the full-format decoder.
pub(crate) use crate::parser::filter_impls::decode_budget::DecodeResult;
pub use crate::parser::filter_impls::decode_budget::{DecodeError, DecodeLimits, LimitKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpace {
    Rgb,
    Srgb,
    AdobeRgb,
}

/// Component integers are preserved exactly; they are never normalized to 8 bits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentSamples {
    U8([u8; 3]),
    U16([u16; 3]),
    U32([u32; 3]),
}

/// One palette value, retaining the source palette's space and precision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteColor {
    pub color_space: ColorSpace,
    pub samples: ComponentSamples,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PagePixels {
    /// Packed rows, MSB first, 1 = black; row padding bits are zero.
    Bilevel { data: Vec<u8> },
    /// Row-major palette indices. False coverage means a transparent pixel.
    /// Per-entry metadata permits palettes with different spaces and precision.
    Color {
        palette: Vec<PaletteColor>,
        indices: Vec<u32>,
        coverage: Vec<bool>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPage {
    pub number: u32,
    pub width: u32,
    pub height: u32,
    /// T.88 page resolution, in pixels per metre; zero means unspecified.
    pub x_resolution: u32,
    pub y_resolution: u32,
    pub pixels: PagePixels,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDocument {
    /// Pages in document order, with owned storage independent of input bytes.
    pub pages: Vec<DecodedPage>,
}
