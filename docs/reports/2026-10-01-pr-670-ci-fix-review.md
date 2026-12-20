# #670 — integration failure in the CR policy

## Executive summary

Ubuntu failed three tests in issue_476_carriage_return_policy_test.rs. The prior focused validation omitted this suite. The fixture assigned CR/LF semantics to WinAnsi 0x0D/0x0A, which the independent oracle already recorded as undefined. The normative correction of #668 recovers those codes as U+FFFD; the CR policy acts after Unicode decoding.

Only the fixture is fixed: it declares ASCII and CR/LF via ToUnicode. The three original assertions are kept. Two new controls test NormalizeLineEnding and the case without ToUnicode, where every policy must keep U+FFFD. Tables, normative expectations and product do not change.

## Contracts and evidence

Local RED: 1 PASS/3 FAIL, the same assertions and outputs as Ubuntu. GREEN: 6/6 CR tests and 29/29 encoding contracts. The control without ToUnicode activates the same PDF without associating the CMap; it would detect undefined bytes being treated as controls again. The Remove, ReplaceWithSpace and NormalizeLineEnding outputs are distinct and checked exactly.

The expanded battery selects all versioned integration targets with internal-testing, plus the library. It excludes the unversioned tests of other pending #666 blocks. The pre-existing local helper only adds one function unused by these targets; it is not mixed into the commit. Final integration result: 375 targets and library, 9766 PASS, zero failures, 47 skipped; exit 0. Doctests: 220 PASS/24 skipped. Clippy and format pass. The fix is published as a8b595e; the new remote CI is still running, no failures at last check.

## Findings

1. The old fixture mixed glyph decoding with Unicode text normalization. Fixed via explicit ToUnicode, keeping the policy assertions and adding the negative undefined-bytes control.
2. The PR's earlier validation omitted the #476 suite. It is expanded to all versioned integration targets to record their full result separately.

## Test quality (Kripteia)

93/100, six tests, one file. The expected-constants and missing-product-calls alerts were inspected: the constants are the contract results and the helper calls the real PdfReader/PdfDocument/TextExtractor. Expectations are not replaced with product computations.

## Security analysis (Kripteia Security)

No security issues found. Fixture and tests change; no product code, FFI, unsafe or new dependencies.

## Metrics

One Rust file reviewed; two findings, fixture fixed, and full validation expanded with exit 0. Evidence in 2026-10-01-pr-670-ci-fix-evidence/. Pending: new remote CI. Hook and publication completed.

Skill: [quality-review](~/.codex/skills/quality-review/SKILL.md).
