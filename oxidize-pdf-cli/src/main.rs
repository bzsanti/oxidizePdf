mod output;
mod pages;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use oxidize_pdf::operations::existing_document::{
    merge_pdfs, split_pdf, ExistingDocumentMergeInput, ExistingDocumentPolicy,
};
use oxidize_pdf::operations::{
    mutate_pdf_pages_lossless, PageMutation, PageMutationBatch, PageRange,
};
use oxidize_pdf::parser::PdfReader;
use oxidize_pdf::text::ExtractionOptions;
use oxidize_pdf::{Color, Document, Font, Page};
use std::num::NonZeroUsize;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "oxidizePdf",
    version,
    about = "Process PDF files with oxidize-pdf"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a one-page PDF containing text.
    Create {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(short, long)]
        text: String,
    },
    /// Create a one-page PDF demonstrating text and vector graphics.
    Demo {
        #[arg(short, long, default_value = "demo.pdf")]
        output: PathBuf,
    },
    /// Show PDF version, page count, and document metadata.
    Info {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Extract page text to stdout or a new file.
    ExtractText {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// One-based pages, for example 1,3-5. Defaults to all pages.
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        preserve_layout: bool,
    },
    /// Merge two or more PDFs, preserving the first document's structure.
    Merge {
        #[arg(required = true, num_args = 2..)]
        inputs: Vec<PathBuf>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Split a PDF into consecutive pages or groups in a new directory.
    Split {
        input: PathBuf,
        #[arg(long)]
        output_dir: PathBuf,
        #[arg(long, default_value_t = NonZeroUsize::new(1).unwrap())]
        group_size: NonZeroUsize,
    },
    /// Rotate selected pages clockwise while preserving the original PDF.
    Rotate {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, allow_hyphen_values = true)]
        angle: i32,
        /// One-based pages, for example 1,3-5. Defaults to all pages.
        #[arg(long)]
        pages: Option<String>,
    },
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Create { output, text } => {
            let mut document = Document::new();
            let mut page = Page::a4();
            page.text()
                .set_font(Font::Helvetica, 24.0)
                .at(50.0, 750.0)
                .write(&text)
                .context("cannot draw requested text")?;
            document.add_page(page);
            output::save_new_pdf(&mut document, &output)?;
            println!("{}", output.display());
        }
        Command::Demo { output } => {
            let mut document = Document::new();
            let mut page = Page::a4();
            page.graphics()
                .set_stroke_color(Color::red())
                .set_line_width(2.0)
                .rect(50.0, 50.0, 200.0, 100.0)
                .stroke()
                .set_fill_color(Color::blue())
                .circle(300.0, 400.0, 50.0)
                .fill();
            page.text()
                .set_font(Font::HelveticaBold, 36.0)
                .at(100.0, 700.0)
                .write("oxidizePdf Demo")
                .context("cannot draw demo text")?;
            document.add_page(page);
            document.set_title("oxidizePdf Demo");
            document.set_author("oxidizePdf CLI");
            output::save_new_pdf(&mut document, &output)?;
            println!("{}", output.display());
        }
        Command::Info { input, json } => {
            let document = PdfReader::open_document(&input)
                .with_context(|| format!("cannot open PDF {}", input.display()))?;
            let page_count = document.page_count().context("cannot read page tree")?;
            let version = document
                .effective_version()
                .context("cannot read PDF version")?;
            let metadata = document.metadata().context("cannot read PDF metadata")?;
            if json {
                let info = serde_json::json!({
                    "version": version.to_string(),
                    "pages": page_count,
                    "title": metadata.title,
                    "author": metadata.author,
                    "subject": metadata.subject,
                    "keywords": metadata.keywords,
                    "creator": metadata.creator,
                    "producer": metadata.producer,
                });
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!("PDF version: {version}");
                println!("Pages: {page_count}");
                for (label, value) in [
                    ("Title", metadata.title),
                    ("Author", metadata.author),
                    ("Subject", metadata.subject),
                    ("Keywords", metadata.keywords),
                    ("Creator", metadata.creator),
                    ("Producer", metadata.producer),
                ] {
                    if let Some(value) = value {
                        println!("{label}: {value}");
                    }
                }
            }
        }
        Command::ExtractText {
            input,
            output,
            pages,
            preserve_layout,
        } => {
            let document = PdfReader::open_document(&input)
                .with_context(|| format!("cannot open PDF {}", input.display()))?;
            let count = document.page_count().context("cannot read page tree")?;
            let selected = pages::select(pages.as_deref(), count)?;
            let options = ExtractionOptions {
                preserve_layout,
                ..Default::default()
            };
            let mut extracted = Vec::with_capacity(selected.len());
            for index in selected {
                let text = document
                    .extract_text_from_page_with_options(index, options.clone())
                    .with_context(|| format!("cannot extract page {}", index + 1))?;
                if text.truncated {
                    anyhow::bail!("text from page {} was truncated", index + 1);
                }
                extracted.push(text.text);
            }
            let text = extracted.join("\n\n");
            if let Some(output) = output {
                output::save_new_bytes(&text, &output)?;
                println!("{}", output.display());
            } else {
                println!("{text}");
            }
        }
        Command::Merge { inputs, output } => {
            let sources: Vec<_> = inputs
                .into_iter()
                .map(ExistingDocumentMergeInput::new)
                .collect();
            output::with_new_output(&output, |temporary| {
                merge_pdfs(&sources, temporary, ExistingDocumentPolicy::preserve_base())
                    .context("cannot merge PDFs")
            })?;
            println!("{}", output.display());
        }
        Command::Split {
            input,
            output_dir,
            group_size,
        } => {
            let document = PdfReader::open_document(&input)
                .with_context(|| format!("cannot open PDF {}", input.display()))?;
            let page_count =
                usize::try_from(document.page_count().context("cannot read page tree")?)?;
            anyhow::ensure!(page_count > 0, "cannot split a PDF with no pages");
            output::with_new_directory(&output_dir, |staging| {
                let mut ranges = Vec::new();
                let mut paths = Vec::new();
                for start in (0..page_count).step_by(group_size.get()) {
                    let end = start.saturating_add(group_size.get()).min(page_count) - 1;
                    ranges.push(PageRange::Range(start, end));
                    paths.push(staging.join(format!("pages-{:04}-{:04}.pdf", start + 1, end + 1)));
                }
                split_pdf(
                    &input,
                    &ranges,
                    &paths,
                    ExistingDocumentPolicy::preserve_base(),
                )
                .context("cannot split PDF")?;
                Ok(())
            })?;
            println!("{}", output_dir.display());
        }
        Command::Rotate {
            input,
            output,
            angle,
            pages,
        } => {
            anyhow::ensure!(
                angle.rem_euclid(90) == 0,
                "angle must be a multiple of 90 degrees"
            );
            let document = PdfReader::open_document(&input)
                .with_context(|| format!("cannot open PDF {}", input.display()))?;
            let count = document.page_count().context("cannot read page tree")?;
            let selected = pages::select(pages.as_deref(), count)?;
            anyhow::ensure!(!selected.is_empty(), "cannot rotate a PDF with no pages");
            let batch = PageMutationBatch {
                operations: selected
                    .into_iter()
                    .map(|page| PageMutation::Rotate {
                        page: page as usize,
                        degrees: angle,
                    })
                    .collect(),
            };
            output::with_new_output(&output, |temporary| {
                mutate_pdf_pages_lossless(&input, temporary, &batch)
                    .context("cannot rotate PDF pages")
            })?;
            println!("{}", output.display());
        }
    }
    Ok(())
}
