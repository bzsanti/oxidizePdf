//! T6-pattern adversarial tier for the #950 P1 JPX decoder (M5).
//!
//! Invariants (same contract as `t6_adversarial.rs`): zero panics, no
//! hangs, explicit errors — malformed JPX input must fail gracefully
//! through the `/JPXDecode` dispatch, never half-decode. Mutations are
//! deterministic (fixed PRNG seed), so CI failures reproduce byte for
//! byte. The real-corpus pass feeds the JPX-bearing PDFs already pinned
//! in `test-corpus/t3-stress` through the public extraction API; it
//! skips gracefully when that (gitignored) corpus is absent.

mod corpus_support;

use corpus_support::corpus_root;
use oxidize_pdf::parser::filters::decode_stream_with_limit;
use oxidize_pdf::parser::objects::{PdfDictionary, PdfName, PdfObject};
use oxidize_pdf::parser::ParseOptions;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Same per-case bound as the t6 adversarial tier's hang guard, scaled
/// down: the JpxPlan budgets cap single-stream work far below a second.
const CASE_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);

fn gate_streams() -> Vec<(&'static str, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .join("dev-tools/jpx/data/input");
    ["01", "11", "12", "14", "16"]
        .iter()
        .filter_map(|name| {
            std::fs::read(dir.join(format!("p0_{name}.j2k")))
                .ok()
                .map(|bytes| (*name, bytes))
        })
        .collect()
}

fn jpx_dict() -> PdfDictionary {
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JPXDecode".into())),
    );
    dict
}

/// xorshift64* — deterministic mutation source, no test-only deps.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

fn check_case(label: &str, bytes: &[u8], expect_error: bool) {
    let started = Instant::now();
    let result = decode_stream_with_limit(bytes, &jpx_dict(), &ParseOptions::default(), 1 << 24);
    let elapsed = started.elapsed();
    assert!(
        elapsed < CASE_BUDGET,
        "{label}: took {elapsed:?}, exceeds the {CASE_BUDGET:?} bound"
    );
    match result {
        Ok(raster) => {
            // Content mutations inside an MQ codeword legitimately decode
            // (lengths come from the headers): a success is allowed, but
            // never an empty/partial one. Structural cuts are not.
            assert!(!expect_error, "{label}: mutated stream decoded to a raster");
            assert!(!raster.is_empty(), "{label}: empty success");
        }
        Err(error) => {
            let msg = error.to_string();
            assert!(
                msg.contains("JPXDecode") || msg.contains("limit"),
                "{label}: unexplained error text: {msg}"
            );
        }
    }
}

#[test]
fn jpx_gate_mutations_never_panic_never_hang_and_fail_explicitly() {
    let streams = gate_streams();
    if streams.is_empty() {
        eprintln!("jpx adversarial: dev-tools corpus absent, skipping");
        return;
    }
    for (name, stream) in &streams {
        // Prefix truncations: a 64-step ladder plus the last 32 bytes
        // (packet and EOC boundaries where header states end).
        let len = stream.len();
        // 1..64: the full-length prefix would be the unmutated stream.
        let mut prefixes: Vec<usize> = (1..64).map(|i| len * i / 64).collect();
        prefixes.extend((len.saturating_sub(32)..len).step_by(1));
        for cut in prefixes {
            check_case(&format!("p0_{name} prefix {cut}"), &stream[..cut], true);
        }

        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (name.as_bytes()[0] as u64) << 8);
        // Single bit flips across the whole stream.
        for _ in 0..64 {
            let mut mutated = stream.clone();
            let pos = (rng.next() as usize) % mutated.len();
            let bit = rng.next() % 8;
            mutated[pos] ^= 1 << bit;
            check_case(&format!("p0_{name} bitflip {pos}:{bit}"), &mutated, false);
        }
        // Byte substitutions with adversarial values (marker bytes, zero).
        for _ in 0..32 {
            let mut mutated = stream.clone();
            let pos = (rng.next() as usize) % mutated.len();
            let replacement = match rng.next() % 3 {
                0 => 0xFF,
                1 => 0x00,
                _ => 0x9C,
            };
            mutated[pos] = replacement;
            check_case(
                &format!("p0_{name} byte {pos}={replacement:02X}"),
                &mutated,
                false,
            );
        }
    }
}

#[test]
fn jpx_control_gate_stream_still_decodes_bounded() {
    let streams = gate_streams();
    let Some((_, stream)) = streams.iter().find(|(name, _)| *name == "11") else {
        eprintln!("jpx adversarial: corpus absent, skipping control");
        return;
    };
    // The unmutated gate stream must succeed through the SAME entry
    // point the mutations use (not only via the unit tests).
    let raster = decode_stream_with_limit(stream, &jpx_dict(), &ParseOptions::default(), 1 << 24)
        .expect("control gate stream must decode");
    assert_eq!(raster.len(), 128, "p0_11 is 128x1 8-bit single component");
}

/// The JPX-bearing PDFs pinned for #950 (issue comment, 2026-12-23): two
/// pdfium files with `/JPXDecode` images and three format-corpus files
/// (one is a JP2K balloon image). Missing files skip gracefully.
fn jpx_pdfs() -> Vec<PathBuf> {
    const JPX_FILES: [&str; 5] = [
        "pdfium/pdfium_FRC_10_8.2.4_View_C.pdf",
        "pdfium/pdfium_123.pdf",
        "format-corpus/preserve_me450f12project10_report.pdf",
        "format-corpus/preserve_digitally_signed_3D_Portfolio.pdf",
        "format-corpus/preserve_balloon_a1b_jp2k.pdf",
    ];
    let root = corpus_root().join("t3-stress");
    JPX_FILES
        .iter()
        .map(|rel| root.join(rel))
        .filter(|path| path.exists())
        .collect()
}

#[test]
fn jpx_real_corpus_pdfs_extract_without_panic_or_hang() {
    let pdfs = jpx_pdfs();
    if pdfs.is_empty() {
        eprintln!("jpx adversarial: t3-stress JPX corpus absent, skipping");
        return;
    }
    let out = std::env::temp_dir().join("oxidize_jpx_adversarial_out");
    let mut inspected = 0;
    for pdf in &pdfs {
        let started = Instant::now();
        // The extraction pipeline (bounded decode -> raster -> samples)
        // must terminate gracefully on every JPX-bearing PDF, whether or
        // not the file's individual profile is inside P1.
        let options = oxidize_pdf::operations::ExtractImagesOptions {
            output_dir: out.clone(),
            name_pattern: "jpxadv_{page}_{index}.{format}".to_string(),
            extract_inline: false,
            min_size: Some(1),
            create_dir: true,
            ..Default::default()
        };
        let _ = oxidize_pdf::operations::extract_images_from_pdf(pdf, options);
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(60),
            "{}: extraction exceeded the t6 60 s bound ({elapsed:?})",
            pdf.display()
        );
        inspected += 1;
    }
    let _ = std::fs::remove_dir_all(&out);
    eprintln!("jpx adversarial: {inspected} JPX-bearing corpus PDFs passed");
}

/// JPX image streams lifted from the t3-stress corpus PDFs (pinned in
/// `fixtures/issue950/manifest.json`). All are P2 profiles — lossy 9-7,
/// one RPCL — so P1 must reject each with an explicit boundary error
/// after peeling their JP2 containers: never a panic, a hang, or a
/// half-raster. Real production data on the rejection path.
#[test]
fn jpx_real_world_streams_reject_at_p1_boundaries() {
    // (fixture, expected rejection substring)
    const FIXTURES: [(&str, &str); 3] = [
        ("pdfium-123-rlcp-97.jp2", "9-7"),
        ("pdfium-frc-10-view-c-rlcp-97.jp2", "9-7"),
        ("preserve-balloon-a1b-rpcl-97.jp2", "RPCL/PCRL/CPRL"),
    ];
    for (name, boundary) in FIXTURES {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/issue950")
            .join(name);
        let bytes = std::fs::read(&path).expect("fixture present");
        assert!(
            bytes[4..8] == *b"jP  " || bytes.starts_with(b"\xFF\x4F"),
            "{name}: expected JP2 container or raw SOC"
        );
        let started = Instant::now();
        let result =
            decode_stream_with_limit(&bytes, &jpx_dict(), &ParseOptions::default(), 1 << 24);
        assert!(started.elapsed() < CASE_BUDGET, "{name}: slow rejection");
        let msg = result
            .expect_err("{name}: P2-profile stream must not decode under P1")
            .to_string();
        assert!(
            msg.contains("profile not supported yet") && msg.contains(boundary),
            "{name}: expected an explicit {boundary} boundary error, got: {msg}"
        );
    }
}

#[test]
fn jp2_container_lies_are_refused_explicitly() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/issue950")
        .join("pdfium-frc-10-view-c-rlcp-97.jp2");
    let Ok(jp2) = std::fs::read(&path) else {
        eprintln!("jpx adversarial: fixture absent, skipping container lies");
        return;
    };
    // Cut inside the jp2c payload (structural truncation).
    check_case("jp2 truncated box", &jp2[..jp2.len() - 20], true);
    // Lie about the jp2c box length (claims bytes past the file end).
    let mut lied = jp2.clone();
    for pos in 0..lied.len() - 7 {
        if lied[pos + 4..pos + 8] == *b"jp2c" {
            lied[pos..pos + 4].copy_from_slice(&u32::MAX.to_be_bytes());
            break;
        }
    }
    let result = decode_stream_with_limit(&lied, &jpx_dict(), &ParseOptions::default(), 1 << 24);
    let msg = result
        .expect_err("oversized jp2c box must be refused")
        .to_string();
    assert!(msg.contains("JPXDecode"), "unexpected error: {msg}");
}
