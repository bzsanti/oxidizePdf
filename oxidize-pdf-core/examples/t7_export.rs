//! Deterministic text exporter for the T7 enterprise gate (#948, AC3).
//!
//! Reads a jobs file (`[{ "name": ..., "path": ... }]`) and, for each PDF,
//! emits the per-page text under the two product profiles the contract
//! grades: `strict` (`ParseOptions::strict()`) and `recovery`
//! (`ParseOptions::tolerant()`). Extraction uses
//! `PlainTextExtractor::with_config(preserve_layout())` (leaf order
//! `stream`), matching the sealed OmniDocBench protocol and the corpusgen
//! gate. Failures are data (error strings), never panics.
//!
//! Usage: `t7_export <jobs.json> <out.json>`

use oxidize_pdf::parser::{ParseOptions, PdfDocument, PdfReader};
use oxidize_pdf::text::plaintext::{PlainTextConfig, PlainTextExtractor};
use serde::Serialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA: &str = "oxidize-pdf-t7-export/v1";

#[derive(serde::Deserialize)]
struct Job {
    name: String,
    path: PathBuf,
}

#[derive(Serialize)]
struct ProfileResult {
    ok: bool,
    error: Option<String>,
    pages: Vec<String>,
}

#[derive(Serialize)]
struct ExtractionConfig {
    api: &'static str,
    preserve_layout: bool,
    leaf_order: &'static str,
}

#[derive(Serialize)]
struct Report {
    schema: &'static str,
    crate_version: &'static str,
    extraction_config: ExtractionConfig,
    /// (job name, { "strict": ProfileResult, "recovery": ProfileResult })
    results: Vec<(String, serde_json::Value)>,
}

fn extract_pages(path: &Path, options: ParseOptions) -> ProfileResult {
    let outcome = (|| -> Result<Vec<String>, String> {
        let reader = PdfReader::open_with_options(path, options)
            .map_err(|error| error.to_string())?;
        let document = PdfDocument::new(reader);
        let count = document
            .page_count()
            .map_err(|error| error.to_string())?;
        let mut extractor = PlainTextExtractor::with_config(PlainTextConfig::preserve_layout());
        let mut pages = Vec::with_capacity(count as usize);
        for index in 0..count {
            // A failing page is data, not a lost document: it surfaces as an
            // empty page text and the page count keeps the alignment.
            let text = extractor
                .extract(&document, index)
                .map(|result| result.text)
                .unwrap_or_default();
            pages.push(text);
        }
        Ok(pages)
    })();
    match outcome {
        Ok(pages) => ProfileResult {
            ok: true,
            error: None,
            pages,
        },
        Err(error) => ProfileResult {
            ok: false,
            error: Some(error),
            pages: Vec::new(),
        },
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let (Some(jobs_path), Some(out_path)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: t7_export <jobs.json> <out.json>");
        std::process::exit(2);
    };
    let jobs: Vec<Job> = serde_json::from_str(&fs::read_to_string(jobs_path)?)?;
    let mut results = Vec::with_capacity(jobs.len());
    for job in jobs {
        let path = Path::new(&job.path);
        let entry = serde_json::json!({
            "strict": extract_pages(path, ParseOptions::strict()),
            "recovery": extract_pages(path, ParseOptions::tolerant()),
        });
        results.push((job.name.clone(), entry));
    }
    let report = Report {
        schema: SCHEMA,
        crate_version: env!("CARGO_PKG_VERSION"),
        extraction_config: ExtractionConfig {
            api: "PlainTextExtractor::with_config(preserve_layout())",
            preserve_layout: true,
            leaf_order: "stream",
        },
        results,
    };
    fs::write(out_path, serde_json::to_string(&report)?)?;
    Ok(())
}
