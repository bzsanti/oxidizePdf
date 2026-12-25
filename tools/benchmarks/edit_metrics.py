"""Shared edit metrics for the benchmark gates (issue #948 lineage).

Pure functions, standard library only. The corpusgen gate currently ships
its own inline copies (predates this module); consolidation into this
single source is scheduled with the next change to that gate.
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


def normalize_typo(text: str) -> str:
    """normalize() plus typographic equivalence folding: curly quotes/dashes
    and straight ones are the same CONTENT. Corpora whose gold text was
    ASCII-normalized (CUAD) must not be scored against glyph choices, or the
    metric charges typography instead of content loss."""
    return normalize(text).translate(TYPOGRAPHIC_EQUIV)


def edit_distance(a: str, b: str) -> int:
    """Levenshtein distance over code points (two-row DP)."""
    if a == b:
        return 0
    previous = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        current = [i]
        for j, cb in enumerate(b, 1):
            current.append(min(previous[j] + 1, current[j - 1] + 1, previous[j - 1] + (ca != cb)))
        previous = current
    return previous[-1]


def normalized_edit_distance(expected: str, extracted: str) -> float:
    a, b = normalize(expected), normalize(extracted)
    span = max(len(a), len(b))
    if span == 0:
        return 0.0
    return edit_distance(a, b) / span


def canonical_multiset(text: str) -> str:
    """Whitespace tokens, NFC, sorted, one per line: equal strings iff the
    same token multiset. Isolates CONTENT from segmentation and order."""
    return "\n".join(sorted(unicodedata.normalize("NFC", t) for t in text.split()))


def content_edit_distance(expected: str, extracted: str) -> float:
    a, b = canonical_multiset(expected), canonical_multiset(extracted)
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
    integrity value for non-LFS files in the T7 manifests."""
    digest = hashlib.sha1()
    digest.update(b"blob %d\0" % len(data))
    digest.update(data)
    return digest.hexdigest()
