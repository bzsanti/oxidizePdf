//! Shared plumbing for the benchmark export examples (#947/#948 gates).
//!
//! Both `t7_export` and `corpusgen_export` go through [`run`], so the two
//! gates consume one envelope with one profile semantics: per-page failures
//! are recorded as data (`page_errors`, with the slot kept as an empty page)
//! instead of either being silently dropped (old t7) or aborting the whole
//! profile (first corpusgen revision). Usage errors exit with code 2.
//!
//! Cargo auto-discovers every file in `examples/` as its own target, so this
//! module carries a stub main; the real entry points are `t7_export` and
//! `corpusgen_export`, which `mod export_common;` and call [`run`].

use oxidize_pdf::parser::{ParseOptions, PdfDocument, PdfReader};
use oxidize_pdf::text::plaintext::{PlainTextConfig, PlainTextExtractor};
use serde::Serialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[allow(dead_code)] // used only when cargo builds this file as its own example target
fn main() {
    eprintln!(
        "export_common is a shared module, not an example: run t7_export or corpusgen_export"
    );
    std::process::exit(2);
}

#[derive(serde::Deserialize)]
pub struct Job {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Serialize)]
pub struct ProfileResult {
    pub ok: bool,
    pub error: Option<String>,
    pub page_count: usize,
    /// Per-page extraction failures ("{index}: {error}"); the failed slot
    /// keeps an empty string in `pages` so indexes stay aligned.
    pub page_errors: Vec<String>,
    pub pages: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ExtractionConfig {
    pub api: &'static str,
    pub preserve_layout: bool,
    pub leaf_order: &'static str,
    pub line_break_mode: &'static str,
    pub space_threshold: f64,
    pub tj_space_threshold: f64,
    pub newline_threshold: f64,
}

#[derive(Debug, Serialize)]
pub struct ExportResult {
    pub strict: ProfileResult,
    pub recovery: ProfileResult,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: &'static str,
    pub crate_version: &'static str,
    pub extraction_config: ExtractionConfig,
    /// (job name, per-profile results)
    pub results: Vec<(String, ExportResult)>,
}

fn extraction_config() -> ExtractionConfig {
    let config = PlainTextConfig::preserve_layout();
    ExtractionConfig {
        // #957: the facade pins stream-ordered leaves; the sealed protocol
        // records it so bands-mode runs can never be silently compared.
        api: "PlainTextExtractor::with_config(preserve_layout())",
        preserve_layout: config.preserve_layout,
        leaf_order: "stream",
        line_break_mode: "PreserveAll",
        space_threshold: config.space_threshold,
        tj_space_threshold: config.tj_space_threshold,
        newline_threshold: config.newline_threshold,
    }
}

fn extract_pages(path: &Path, options: ParseOptions) -> ProfileResult {
    let outcome = (|| -> Result<(Vec<String>, Vec<String>), String> {
        let reader =
            PdfReader::open_with_options(path, options).map_err(|error| error.to_string())?;
        let document = PdfDocument::new(reader);
        let count = document.page_count().map_err(|error| error.to_string())?;
        let mut extractor = PlainTextExtractor::with_config(PlainTextConfig::preserve_layout());
        let mut pages = Vec::with_capacity(count as usize);
        let mut page_errors = Vec::new();
        for index in 0..count {
            match extractor.extract(&document, index) {
                Ok(result) => pages.push(result.text),
                Err(error) => {
                    pages.push(String::new());
                    page_errors.push(format!("{index}: {error}"));
                }
            }
        }
        Ok((pages, page_errors))
    })();
    match outcome {
        Ok((pages, page_errors)) => ProfileResult {
            ok: true,
            error: None,
            page_count: pages.len(),
            page_errors,
            pages,
        },
        Err(error) => ProfileResult {
            ok: false,
            error: Some(error),
            page_count: 0,
            page_errors: Vec::new(),
            pages: Vec::new(),
        },
    }
}

/// CLI entry shared by the export examples: `usage: <example> <jobs.json>
/// <out.json>`; missing arguments exit 2 (usage), failures exit 1.
pub fn run(schema: &'static str) -> std::process::ExitCode {
    let args: Vec<String> = env::args().collect();
    let (Some(jobs_path), Some(out_path)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: {} <jobs.json> <out.json>", schema);
        std::process::exit(2);
    };
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let jobs: Vec<Job> = serde_json::from_str(&fs::read_to_string(jobs_path)?)?;
        let mut results = Vec::with_capacity(jobs.len());
        for job in jobs {
            let path = Path::new(&job.path);
            let entry = ExportResult {
                strict: extract_pages(path, ParseOptions::strict()),
                recovery: extract_pages(path, ParseOptions::tolerant()),
            };
            results.push((job.name, entry));
        }
        let report = Report {
            schema,
            crate_version: env!("CARGO_PKG_VERSION"),
            extraction_config: extraction_config(),
            results,
        };
        fs::write(out_path, serde_json::to_string(&report)?)?;
        Ok(())
    })();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("export failed: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
