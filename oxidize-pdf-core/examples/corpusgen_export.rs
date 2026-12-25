//! Deterministic text exporter for the corpusgen gate (#948, AC3/AC4).
//!
//! Thin main over the shared `export_common.rs` envelope so both benchmark
//! gates consume one contract: per-page text under the two profiles the
//! contract grades (`strict` = ParseOptions::strict(), `recovery` =
//! ParseOptions::tolerant()), per-page failures recorded as `page_errors`
//! data, no panics.
//!
//! Usage: `corpusgen_export <jobs.json> <out.json>`

mod export_common;

const SCHEMA: &str = "oxidize-pdf-corpusgen-export/v1";

fn main() -> std::process::ExitCode {
    export_common::run(SCHEMA)
}
