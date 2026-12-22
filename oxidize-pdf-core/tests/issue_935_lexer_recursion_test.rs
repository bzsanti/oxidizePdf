//! Issue #935 regression: encoding-char recovery must be iterative, not
//! per-byte recursive.
//!
//! RED cause (pre-fix): `next_token` recursed once per problematic byte via
//! `record_or_reject_problematic_char` (then: the handler), so a long run exhausted even a
//! small thread stack and the process aborted with a stack overflow
//! (`fatal runtime error: stack overflow`, SIGABRT) instead of recovering.
//! The small-stack child thread below turns that unbounded growth into a
//! deterministic failure signal; after the fix the same input must complete
//! with O(1) stack per skipped byte.

use oxidize_pdf::parser::lexer::Lexer;
use oxidize_pdf::parser::{lexer::Token, ParseError, ParseOptions, ParseWarning};

/// 64 KiB: the fixed loop needs a handful of frames per call; the old
/// recursion overflows it on the first test input.
const SMALL_STACK: usize = 64 * 1024;

fn run_on_small_stack(input: Vec<u8>) -> bool {
    std::thread::Builder::new()
        .stack_size(SMALL_STACK)
        .spawn(move || {
            let mut lexer = Lexer::new_with_options(input.as_slice(), ParseOptions::default());
            match lexer.next_token() {
                Ok(token) => {
                    // The integer 42 must survive the run.
                    matches!(token, Token::Integer(42))
                }
                Err(_) => false,
            }
        })
        .expect("spawn")
        .join()
        .unwrap_or_else(|_| {
            panic!("recovery panicked");
        })
}

#[test]
fn control_byte_run_recovers_with_bounded_stack() {
    let input = vec![0x1B; 200_000]
        .into_iter()
        .chain(b"42".iter().copied())
        .collect::<Vec<u8>>();
    assert!(run_on_small_stack(input));
}

#[test]
fn latin1_supplement_run_recovers_with_bounded_stack() {
    let input = vec![0x85; 200_000]
        .into_iter()
        .chain(b"42".iter().copied())
        .collect::<Vec<u8>>();
    assert!(run_on_small_stack(input));
}

#[test]
fn mixed_semicolon_and_control_run_recovers_with_bounded_stack() {
    let mut input = Vec::new();
    for _ in 0..100_000 {
        input.push(b';');
        input.push(0x07);
    }
    input.extend_from_slice(b"42");
    assert!(run_on_small_stack(input));
}

#[test]
fn long_run_produces_one_coalesced_invalid_encoding_warning() {
    // Post-fix contract (issue Expected behavior): one coalesced
    // ParseWarning::InvalidEncoding per skipped run, not one per byte.
    let input = vec![0x1B; 5_000]
        .into_iter()
        .chain(b"42".iter().copied())
        .collect::<Vec<u8>>();
    let options = ParseOptions {
        collect_warnings: true,
        ..ParseOptions::default()
    };
    let mut lexer = Lexer::new_with_options(input.as_slice(), options);
    let token = lexer.next_token().expect("run must recover");
    assert!(matches!(token, Token::Integer(42)));
    let encodings: Vec<_> = lexer
        .warnings()
        .iter()
        .filter(|w| matches!(w, ParseWarning::InvalidEncoding { .. }))
        .collect();
    assert_eq!(
        encodings.len(),
        1,
        "one coalesced warning per run, got {}",
        encodings.len()
    );
    match encodings[0] {
        ParseWarning::InvalidEncoding {
            replacement_count, ..
        } => assert_eq!(*replacement_count, 5_000),
        _ => unreachable!(),
    }
}

#[test]
fn trailing_problematic_run_keeps_documented_eof_error() {
    // Pre-fix contract preserved: a problematic byte run at end of input is a
    // SyntaxError, never a fabricated success.
    let input = vec![0x1B; 40];
    let mut lexer = Lexer::new_with_options(input.as_slice(), ParseOptions::default());
    assert!(lexer.next_token().is_err());
}

#[test]
fn single_problematic_byte_still_recovers_and_warns() {
    let mut input = vec![0x07];
    input.extend_from_slice(b"42");
    let options = ParseOptions {
        collect_warnings: true,
        ..ParseOptions::default()
    };
    let mut lexer = Lexer::new_with_options(input.as_slice(), options);
    let token = lexer.next_token().expect("bell must recover leniently");
    assert!(matches!(token, Token::Integer(42)));
    let encodings: Vec<_> = lexer
        .warnings()
        .iter()
        .filter(|w| matches!(w, ParseWarning::InvalidEncoding { .. }))
        .collect();
    assert_eq!(encodings.len(), 1);
    match encodings[0] {
        ParseWarning::InvalidEncoding {
            recovered_text,
            replacement_count,
            ..
        } => {
            assert_eq!(*replacement_count, 1);
            assert!(
                recovered_text.contains("bell"),
                "single-run text must match the previous shape: {recovered_text}"
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn strict_mode_error_unchanged() {
    // lenient_encoding = false keeps CharacterEncodingError on the first byte.
    // ParseOptions::strict() already sets lenient_encoding = false.
    let options = ParseOptions::strict();
    let input = vec![0x1B; 100];
    let mut lexer = Lexer::new_with_options(input.as_slice(), options);
    let err = lexer
        .next_token()
        .expect_err("strict mode must reject problematic bytes");
    assert!(
        matches!(err, ParseError::CharacterEncodingError { .. }),
        "{err:?}"
    );
}

#[test]
fn run_terminated_by_failing_char_flushes_warning_then_errors() {
    // lenient_syntax = false: a regular-but-unexpected byte ends the run.
    // The coalesced warning must be flushed AND the SyntaxError preserved
    // at the same position (QR #935 boundary (i)).
    let options = ParseOptions {
        collect_warnings: true,
        lenient_syntax: false,
        ..ParseOptions::default()
    };
    let mut input = vec![0x1B, 0x1B];
    input.extend_from_slice(b"\xff"); // not problematic without lenient_syntax
    let mut lexer = Lexer::new_with_options(input.as_slice(), options);
    let err = lexer
        .next_token()
        .expect_err("unexpected byte must still error");
    assert!(matches!(err, ParseError::SyntaxError { .. }), "{err:?}");
    let encodings: Vec<_> = lexer
        .warnings()
        .iter()
        .filter(|w| matches!(w, ParseWarning::InvalidEncoding { .. }))
        .collect();
    assert_eq!(encodings.len(), 1, "run must be flushed before the error");
}

#[test]
fn mixed_kind_run_stays_one_warning_with_truthful_text() {
    // bell then latin1-supplement: one coalesced warning (issue text), and
    // the message must not claim a single class (QR #935 finding 3).
    let input: Vec<u8> = vec![0x07, 0x85, 0x07]
        .into_iter()
        .chain(b"42".iter().copied())
        .collect();
    let options = ParseOptions {
        collect_warnings: true,
        ..ParseOptions::default()
    };
    let mut lexer = Lexer::new_with_options(input.as_slice(), options);
    assert!(matches!(lexer.next_token().unwrap(), Token::Integer(42)));
    let encodings: Vec<_> = lexer
        .warnings()
        .iter()
        .filter(|w| matches!(w, ParseWarning::InvalidEncoding { .. }))
        .collect();
    assert_eq!(encodings.len(), 1);
    match encodings[0] {
        ParseWarning::InvalidEncoding {
            recovered_text,
            replacement_count,
            ..
        } => {
            assert_eq!(*replacement_count, 3);
            assert!(
                recovered_text.contains("encoding characters"),
                "mixed run must not claim one class: {recovered_text}"
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn semicolon_after_run_still_reaches_eof() {
    // Pre-fix recursion: problematic run -> ';' -> EOF returned Ok(Eof).
    // The loop must preserve that (QR #935 boundary (iii)).
    let mut input = vec![0x1B];
    input.push(b';');
    let mut lexer = Lexer::new_with_options(input.as_slice(), ParseOptions::default());
    assert!(matches!(lexer.next_token().unwrap(), Token::Eof));
}
