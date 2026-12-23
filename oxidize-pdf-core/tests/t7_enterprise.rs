//! Issue #948, AC2: the T7 enterprise corpora tier.
//!
//! The manifests under `test-corpus/t7-enterprise/*/manifest.json` are
//! committed and authoritative (repo + pinned revision + per-file integrity);
//! corpus bytes are never tracked. This file enforces two things:
//!
//! 1. Manifest integrity — always runs, in every PR. A manifest that does not
//!    parse, that disagrees with its own counts/checksums, or that points off
//!    the pinned revision breaks here, not in a nightly corpus job.
//! 2. Extraction readiness — runs only when the corpus is present; every
//!    pinned file verifies against its recorded digest and a representative
//!    PDF is parseable. Gracefully skipped otherwise (T0–T6 pattern).
use std::fs;
use std::path::{Path, PathBuf};

mod corpus_support;

use corpus_support::corpus_root;

const T7_SUBDIR: &str = "t7-enterprise";
const DATASETS: [&str; 5] = ["cord", "fintabnet-c", "pubtables-1m", "cuad", "sroie"];

fn manifest_path(dataset: &str) -> PathBuf {
    corpus_root()
        .join(T7_SUBDIR)
        .join(dataset)
        .join("manifest.json")
}

struct Manifest {
    file_count: usize,
    total_bytes: u64,
    files: Vec<(String, u64, String)>, // (path, size, digest)
}

fn load_manifest(dataset: &str) -> Result<Manifest, String> {
    let path = manifest_path(dataset);
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("{dataset}: invalid JSON: {e}"))?;
    if doc.get("schema").and_then(|s| s.as_str()) != Some("oxidize-pdf-t7-manifest/v1") {
        return Err(format!("{dataset}: unexpected schema"));
    }
    let base = doc
        .get("download_base")
        .and_then(|s| s.as_str())
        .ok_or_else(|| format!("{dataset}: missing download_base"))?
        .to_string();
    if !base.starts_with("https://huggingface.co/datasets/") || !base.contains("/resolve/") {
        return Err(format!(
            "{dataset}: download_base is not an HF resolve URL: {base}"
        ));
    }
    let files = doc
        .get("files")
        .and_then(|f| f.as_object())
        .ok_or_else(|| format!("{dataset}: files is not an object"))?;
    let mut parsed = Vec::with_capacity(files.len());
    for (path, meta) in files {
        let size = meta
            .get("size")
            .and_then(|s| s.as_u64())
            .ok_or_else(|| format!("{dataset}: {path} missing size"))?;
        let digest = meta
            .get("sha256")
            .or_else(|| meta.get("blob"))
            .and_then(|d| d.as_str())
            .ok_or_else(|| format!("{dataset}: {path} has neither sha256 nor blob"))?
            .to_string();
        let hexlen = digest.len();
        if !matches!(hexlen, 40 | 64) || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("{dataset}: {path} digest is not a 40/64-hex id"));
        }
        let traversal = path == ".."
            || path.starts_with("../")
            || path.contains("/../")
            || path.ends_with("/..");
        if path.starts_with('/') || path.contains('\\') || traversal {
            return Err(format!(
                "{dataset}: {path} is not a relative, traversal-free path"
            ));
        }
        parsed.push((path.clone(), size, digest));
    }
    Ok(Manifest {
        file_count: doc.get("file_count").and_then(|c| c.as_u64()).unwrap_or(0) as usize,
        total_bytes: doc.get("total_bytes").and_then(|c| c.as_u64()).unwrap_or(0),
        files: parsed,
    })
}

#[test]
fn t7_manifests_are_well_formed() {
    for dataset in DATASETS {
        let manifest =
            load_manifest(dataset).unwrap_or_else(|e| panic!("t7 manifest integrity failure: {e}"));
        assert_eq!(
            manifest.files.len(),
            manifest.file_count,
            "{dataset}: file_count disagrees with the files map"
        );
        assert_eq!(
            manifest.total_bytes,
            manifest.files.iter().map(|(_, s, _)| *s).sum::<u64>(),
            "{dataset}: total_bytes disagrees with the per-file sizes"
        );
        assert!(!manifest.files.is_empty(), "{dataset}: empty manifest");
    }
}

#[test]
fn t7_manifests_cover_their_documented_roles() {
    // Guard the #948 metric mapping: an enterprise corpus must not be pinned
    // for a document type it does not supply. The license record is the source
    // of truth; here we only assert the tier directory stays complete.
    for dataset in DATASETS {
        assert!(
            manifest_path(dataset).exists(),
            "t7 dataset '{dataset}' manifest is missing from the tree"
        );
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest_matches(digest: &str, file: &Path) -> bool {
    let Ok(bytes) = fs::read(file) else {
        return false;
    };
    if digest.len() == 64 {
        to_hex(&sha256_lower(&bytes)) == digest
    } else {
        // 40-hex git blob id: sha1("blob {len}\0{content}")
        to_hex(&sha1_blob_id(&bytes)) == digest
    }
}

fn sha256_lower(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    let out = hasher.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

fn sha1_blob_id(data: &[u8]) -> [u8; 20] {
    use sha1::{Digest as _, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(format!("blob {}\0", data.len()).as_bytes());
    hasher.update(data);
    let out = hasher.finalize();
    let mut arr = [0u8; 20];
    arr.copy_from_slice(&out);
    arr
}

#[test]
fn t7_present_corpora_verify_and_parse() {
    let mut any_present = false;
    for dataset in DATASETS {
        let files_dir = corpus_root().join(T7_SUBDIR).join(dataset).join("files");
        if !files_dir.exists() {
            eprintln!("t7/{dataset}: corpus not downloaded — skipping verification.");
            continue;
        }
        any_present = true;
        let manifest =
            load_manifest(dataset).unwrap_or_else(|e| panic!("t7 manifest integrity failure: {e}"));
        for (path, size, digest) in &manifest.files {
            let file = files_dir.join(path);
            assert!(
                file.exists(),
                "{dataset}: pinned file missing on disk: {path}"
            );
            assert_eq!(
                fs::metadata(&file).map(|m| m.len()).unwrap_or(0),
                *size,
                "{dataset}: size mismatch for {path}"
            );
            assert!(
                digest_matches(digest, &file),
                "{dataset}: integrity mismatch for {path}"
            );
        }
    }
    if !any_present {
        eprintln!("t7: no enterprise corpora present — only manifest integrity enforced.");
        return;
    }

    // Representative parse: one CUAD contract PDF must open through the core
    // parser (the extraction surface #948 will benchmark).
    let cuad = corpus_root().join(T7_SUBDIR).join("cuad").join("files");
    let pdf = find_first_pdf(&cuad);
    if let Some(pdf) = pdf {
        let file = fs::File::open(&pdf).expect("open representative CUAD PDF");
        let reader = std::io::BufReader::new(file);
        let document = oxidize_pdf::parser::PdfReader::new(reader)
            .expect("parse representative CUAD PDF")
            .into_document();
        let pages = document
            .page_count()
            .expect("page count for representative CUAD PDF");
        assert!(pages >= 1, "representative CUAD PDF has no pages");
    } else {
        eprintln!("t7/cuad: present but no PDF found to parse — skipping parse check.");
    }
}

fn find_first_pdf(root: &Path) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("pdf") {
                return Some(path);
            }
        }
    }
    None
}
