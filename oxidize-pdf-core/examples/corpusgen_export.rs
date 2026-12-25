//! Text-recovery exporter for the sealed corpusgen runs (#948 scoring).
//!
//! Input: a JSON array of jobs `[{"name": "...", "path": "..."}]`.
//! Output: a JSON document with, per job, the page texts of the whole
//! document under the two product profiles the corpusgen contract grades
//! (see `oxidize-pdf-corpusgen` docs/reports/2026-12-24-multi-producer-*):
//!
//! - `strict`: `ParseOptions::strict()` - the #637/#638 no-recovery floor.
//! - `recovery`: `ParseOptions::tolerant()` - the documented opt-in
//!   structural-recovery profile.
//!
//! Extraction uses `PlainTextExtractor::with_config(preserve_layout())`,
//! the same API and leaf order sealed by the OmniDocBench gate, so the
//! numbers here are comparable per page. Failures are captured as data
//! (no panic, no partial success is possible from this tool either):
//! a profile that cannot open a document records the error and empty
//! pages.

use oxidize_pdf::parser::{ParseOptions, PdfDocument, PdfReader};
use oxidize_pdf::text::plaintext::{PlainTextConfig, PlainTextExtractor};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::process::ExitCode;

#[derive(Debug, Deserialize)]
struct Job {
    name: String,
    path: String,
}

#[derive(Debug, Serialize)]
struct ProfileResult {
    ok: bool,
    pages: Vec<String>,
    page_count: Option<usize>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct JobResult {
    strict: ProfileResult,
    recovery: ProfileResult,
}

#[derive(Debug, Serialize)]
struct Export {
    schema: &'static str,
    crate_version: &'static str,
    profiles: serde_json::Value,
    extraction: serde_json::Value,
    results: Vec<(String, JobResult)>,
}

fn extract_profile(path: &str, options: ParseOptions) -> ProfileResult {
    let failure = |error: String| ProfileResult {
        ok: false,
        pages: Vec::new(),
        page_count: None,
        error: Some(error),
    };
    let reader = match PdfReader::open_with_options(path, options) {
        Ok(reader) => reader,
        Err(error) => return failure(error.to_string()),
    };
    let document = PdfDocument::new(reader);
    let page_count = match document.page_count() {
        Ok(count) => count as usize,
        Err(error) => return failure(error.to_string()),
    };
    // Structural errors above are separate from per-page extraction errors;
    // any page failure aborts this profile for the document (recorded).
    let mut extractor = PlainTextExtractor::with_config(PlainTextConfig::preserve_layout());
    let mut pages = Vec::with_capacity(page_count);
    for index in 0..page_count {
        match extractor.extract(&document, index as u32) {
            Ok(result) => pages.push(result.text),
            Err(error) => {
                let mut result = failure(format!("page {index}: {error}"));
                result.page_count = Some(page_count);
                return result;
            }
        }
    }
    ProfileResult {
        ok: true,
        pages,
        page_count: Some(page_count),
        error: None,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let (Some(jobs_path), Some(out_path)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: corpusgen_export <jobs.json> <out.json>");
        return ExitCode::FAILURE;
    };
    let jobs: Vec<Job> = match fs::read_to_string(jobs_path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
    {
        Ok(jobs) => jobs,
        Err(error) => {
            eprintln!("jobs input invalid: {error}");
            return ExitCode::FAILURE;
        }
    };
    let results: Vec<(String, JobResult)> = jobs
        .iter()
        .map(|job| {
            (
                job.name.clone(),
                JobResult {
                    strict: extract_profile(&job.path, ParseOptions::strict()),
                    recovery: extract_profile(&job.path, ParseOptions::tolerant()),
                },
            )
        })
        .collect();
    let export = Export {
        schema: "oxidize-pdf-corpusgen-export/v1",
        crate_version: env!("CARGO_PKG_VERSION"),
        profiles: serde_json::json!({
            "strict": "ParseOptions::strict()",
            "recovery": "ParseOptions::tolerant()",
        }),
        extraction: serde_json::json!({
            "api": "PlainTextExtractor::with_config(PlainTextConfig::preserve_layout())",
            "leaf_order": "stream",
        }),
        results,
    };
    match serde_json::to_string_pretty(&export) {
        Ok(text) => match fs::write(out_path, text) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("write failed: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("serialize failed: {error}");
            ExitCode::FAILURE
        }
    }
}
