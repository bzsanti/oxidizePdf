//! Deterministic text exporter for the T7 enterprise gate (#948, AC3).
//!
//! All envelope/profile logic lives in `export_common.rs` so every gate
//! consumes the same contract: per-page text under `strict`
//! (`ParseOptions::strict()`) and `recovery` (`ParseOptions::tolerant()`),
//! per-page failures recorded as `page_errors` data, no panics.
//!
//! Usage: `t7_export <jobs.json> <out.json>`

mod export_common;

const SCHEMA: &str = "oxidize-pdf-t7-export/v1";

fn main() -> std::process::ExitCode {
    export_common::run(SCHEMA)
}
