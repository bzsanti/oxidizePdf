"""Shared pure metrics for the benchmark gates (issue #948 lineage).

Standard library only. Each gate names its OWN equivalence relation at the
call site via ``fold_typography``; a sealed record's contract is fixed by
the flag its README states, and changing a gate's flag is a contract
revision, not a refactor:

- corpusgen gate: ``fold_typography=False`` (NFC + whitespace only);
- t7 gate: ``fold_typography=True`` (CUAD masters are ASCII-normalized
  while the product preserves PDF glyphs; see
  docs/benchmarks/t7-enterprise-design-2026-12-25.md).
"""

from __future__ import annotations

import hashlib
import unicodedata
from pathlib import Path


def normalize(text: str) -> str:
    """Unicode NFC, then all whitespace collapsed to single spaces
    (Python whitespace classes, so NBSP too)."""
    return " ".join(unicodedata.normalize("NFC", text).split())


TYPOGRAPHIC_EQUIV = str.maketrans(
    {
        "‘": "'", "’": "'", "‚": "'", "‛": "'",  # single quotes
        "“": '"', "”": '"', "„": '"', "‟": '"',  # double quotes
        "–": "-", "—": "-", "−": "-",             # dashes
    }
)


def normalize_typographic(text: str) -> str:
    """normalize() plus typographic-equivalence folding: curly vs straight
    quotes/dashes are the same CONTENT. Case is NOT folded. Only use where
    the record's contract declares the fold."""
    return normalize(text).translate(TYPOGRAPHIC_EQUIV)


def fold_text(text: str, fold_typography: bool = False) -> str:
    return (
        normalize_typographic(text) if fold_typography else normalize(text)
    )


def edit_distance(a: str, b: str) -> int:
    """Levenshtein distance over code points (Myers bit-parallel).

    Exact same unit-cost edit distance as the earlier two-row DP: the
    bit-parallel formulation computes O(len(a) * len(b) / word_size)
    operations in Python big integers instead of one Python loop per cell,
    which is what makes scoring 10k+ long cells feasible without changing
    any metric or pulling in a third-party extension.
    """
    if len(a) < len(b):
        a, b = b, a
    m = len(b)
    if m == 0:
        return len(a)
    mask = (1 << m) - 1
    high = 1 << (m - 1)
    peq = {}
    for j, ch in enumerate(b):
        peq[ch] = peq.get(ch, 0) | (1 << j)
    pv = mask
    mv = 0
    score = m
    for ch in a:
        eq = peq.get(ch, 0)
        xv = eq | mv
        xh = ((((eq & pv) + pv) & mask) ^ pv) | eq
        ph = mv | (~(xh | pv) & mask)
        mh = pv & xh
        if ph & high:
            score += 1
        elif mh & high:
            score -= 1
        ph = ((ph << 1) | 1) & mask
        mh = (mh << 1) & mask
        pv = (mh | (~(xv | ph) & mask)) & mask
        mv = (ph & xv) & mask
    return score


def normalized_edit_distance(
    expected: str, extracted: str, fold_typography: bool = False
) -> float:
    a = fold_text(expected, fold_typography)
    b = fold_text(extracted, fold_typography)
    span = max(len(a), len(b))
    if span == 0:
        return 0.0
    return edit_distance(a, b) / span


def canonical_multiset(text: str, fold_typography: bool = False) -> str:
    """Whitespace tokens, NFC (+ typography fold when the contract says
    so), sorted, one per line: equal strings iff the same token multiset.
    Isolates CONTENT from segmentation and order."""
    folded = fold_text(text, fold_typography)
    return "\n".join(sorted(folded.split()))


def content_edit_distance(
    expected: str, extracted: str, fold_typography: bool = False
) -> float:
    a = canonical_multiset(expected, fold_typography)
    b = canonical_multiset(extracted, fold_typography)
    span = max(len(a), len(b))
    if span == 0:
        return 0.0
    return edit_distance(a, b) / span


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def git_blob_id(data: bytes) -> str:
    """git's blob hash (sha1 over 'blob <len>\\0' + data), used as the
    informational integrity value for non-LFS files in the T7 manifests;
    sha256 is the primary pin (SHA-1 collision resistance is no longer a
    release-gating assumption)."""
    return sha1_bytes(b"blob %d\0" % len(data) + data)


def sha1_bytes(data: bytes) -> str:
    return hashlib.sha1(data).hexdigest()
