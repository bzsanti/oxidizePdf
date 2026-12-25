#!/usr/bin/env python3
"""Score a sealed corpusgen run against oxidize-pdf text recovery (#948).

The instrument contract (oxidize-pdf-corpusgen, docs/reports/2026-12-24-*):
every cell's `manifest.json` (schema oxidize-pdf-corpusgen/manifest/v1) pins
the pagespec bytes (source.sha256), the artifact bytes (outputs[].sha256),
and which claim (C1/C2/C3) the cell serves; results may be phrased only
against those claims. This gate:

  1. verifies the seal (manifest hashes vs the bytes on disk) BEFORE scoring;
  2. runs the product's committed exporter (examples/corpusgen_export.rs)
     over every artifact, producing text per page under two profiles:
     `strict` (ParseOptions::strict) and `recovery` (ParseOptions::tolerant);
  3. scores each cell with two character-level edit distances over code
     points after Unicode NFC:
     - `content_edit_dist` (primary): over the sorted whitespace-token
       multiset of the pagespec text (blocks with expected `text`, plus
       table cell text parsed from the block `html`) vs the extracted
       text; 0.0 iff the same content was recovered regardless of
       segmentation or reading order.
     - `stream_edit_dist` (secondary): positional, between the
       whitespace-normalized joins (pagespec blocks by reading `order`,
       extraction in stream order); it also charges order and
       segmentation, so it is a conservative upper bound.
     Ground truth excludes figures/equations, which the generator embeds
     as image crops by construction (no expected text).
     Every scored pair also carries mutation controls (`controls`): dropping
     one token or corrupting one character of the extraction must score >0;
     a control scoring 0.0 aborts the run (dead comparison). Cells whose
     ground truth has no expected text are unscored, never vacuously 0.0.

Reading order is NOT claimed by either metric: the pagespec `order` is
layout order while extraction follows the content stream; the record
states this limit (order claims belong to the OmniDocBench gate line).

Normalization (deterministic, documented, versioned in the output schema):
Unicode NFC; every run of whitespace becomes a single space; result trimmed.
Edit distance is the classic Levenshtein distance over code points; the
reported per-cell value is distance / max(len(a), len(b)) so an empty-vs-empty
pair is 0.0 (lower is better).

Reading order is NOT scored here: the normalization collapses line structure,
so this record is a text-recovery baseline only (documented limit).

Standard library only, matching the non_regression_gate.py convention.
Run its unit tests with:
    python3 -m unittest tools/benchmarks/corpusgen_gate_test.py
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import unicodedata
from html.parser import HTMLParser
from pathlib import Path

SCHEMA = "oxidize-pdf-corpusgen-gate/v1"
MANIFEST_SCHEMA = "oxidize-pdf-corpusgen/manifest/v1"
CLAIMS = ("C1", "C2", "C3")


def normalize(text: str) -> str:
    """NFC, whitespace runs collapsed to one space, trimmed."""
    text = unicodedata.normalize("NFC", text)
    return " ".join(text.split())


def edit_distance(a: str, b: str) -> int:
    """Levenshtein distance over code points (two-row DP)."""
    if a == b:
        return 0
    if not a:
        return len(b)
    if not b:
        return len(a)
    previous = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        current = [i]
        for j, cb in enumerate(b, 1):
            cost = 0 if ca == cb else 1
            current.append(min(previous[j] + 1, current[j - 1] + 1, previous[j - 1] + cost))
        previous = current
    return previous[-1]


def normalized_edit_distance(expected: str, extracted: str) -> float:
    a, b = normalize(expected), normalize(extracted)
    span = max(len(a), len(b))
    if span == 0:
        return 0.0
    return edit_distance(a, b) / span


def canonical_multiset(text: str) -> str:
    """Whitespace tokens, NFC, sorted, one per line: two passages map to
    equal strings iff they carry the same token multiset. This isolates
    CONTENT recovery from segmentation and reading order (the pagespec
    `order` is layout order; extraction follows the content stream)."""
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


class _TableCellText(HTMLParser):
    """Collect the text of table cells (`td`/`th`) in document order."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.cells: list[str] = []
        self._inside = 0
        self._current: list[str] = []

    def handle_starttag(self, tag, attrs):
        if tag in ("td", "th"):
            self._inside += 1
            self._current = []

    def handle_endtag(self, tag):
        if tag in ("td", "th") and self._inside:
            self._inside -= 1
            text = " ".join("".join(self._current).split())
            if text:
                self.cells.append(text)
            self._current = []

    def handle_data(self, data):
        if self._inside:
            self._current.append(data)


def block_text(block: dict) -> str:
    """The text content a cell's PDF is built from: `text` when present;
    table cell text from the GT `html` when the block is a table (the
    generator renders tables as real PDF structure, so their text is
    extractable and belongs to the answer). Equations/figures are image
    crops by construction and contribute no expected text."""
    text = (block.get("text") or "").strip()
    if text:
        return text
    if block.get("kind") == "table" and block.get("html"):
        parser = _TableCellText()
        parser.feed(block["html"])
        return " ".join(parser.cells)
    return ""


def pagespec_text(pagespec: dict) -> str:
    """Ground truth for the text claim: blocks with expected text, joined
    by reading order. Blocks without text (figure crops, equations)
    contribute nothing by construction."""
    blocks = [(b, block_text(b)) for b in pagespec.get("blocks", [])]
    blocks = [(b, t) for b, t in blocks if t]
    blocks.sort(key=lambda pair: pair[0].get("order", 0))
    return "\n".join(t for _, t in blocks)


def discover_cells(run_root: Path) -> list[dict]:
    """Every <page>/<cell>/document.pdf + manifest.json in the run root."""
    cells = []
    for manifest_path in sorted(run_root.glob("*/*/manifest.json")):
        cell_dir = manifest_path.parent
        artifact = cell_dir / "document.pdf"
        pagespec_path = cell_dir.parent / "pagespec.json"
        if not artifact.is_file() or not pagespec_path.is_file():
            continue
        cells.append(
            {
                "page": cell_dir.parent.name,
                "cell": cell_dir.name,
                "artifact": artifact,
                "manifest": manifest_path,
                "pagespec": pagespec_path,
            }
        )
    return cells


def verify_seal(cell: dict) -> None:
    """Fail loudly if the manifest does not match the bytes on disk."""
    manifest = json.loads(cell["manifest"].read_text())
    if manifest.get("schema") != MANIFEST_SCHEMA:
        raise ValueError(f"{cell['cell']}: manifest schema is {manifest.get('schema')!r}")
    claim = manifest.get("claim")
    if claim not in CLAIMS:
        raise ValueError(f"{cell['cell']}: unknown claim {claim!r}")
    outputs = {o["path"]: o for o in manifest.get("outputs", [])}
    artifact = outputs.get("document.pdf")
    if artifact is None:
        raise ValueError(f"{cell['cell']}: manifest has no document.pdf output")
    if sha256_file(cell["artifact"]) != artifact["sha256"]:
        raise ValueError(f"{cell['cell']}: document.pdf bytes differ from the seal")
    if sha256_file(cell["pagespec"]) != manifest["source"]["sha256"]:
        raise ValueError(f"{cell['cell']}: pagespec bytes differ from the seal")
    cell["claim"] = claim
    cell["producer"] = f"{manifest['producer']['tool']} {manifest['producer']['version']}"
    cell["artifact_sha256"] = artifact["sha256"]
    cell["manifest_sha256"] = sha256_file(cell["manifest"])


def run_exporter(repo_root: Path, cells: list[dict], work_dir: Path) -> dict:
    jobs = []
    for cell in cells:
        jobs.append(
            {
                "name": f"{cell['page']}/{cell['cell']}",
                "path": str(cell["artifact"]),
            }
        )
    jobs_path = work_dir / "jobs.json"
    out_path = work_dir / "export.json"
    jobs_path.write_text(json.dumps(jobs))
    binary = env_binary(repo_root)
    command = (
        [str(binary), str(jobs_path), str(out_path)]
        if binary
        else [
            "cargo",
            "run",
            "--release",
            "-q",
            "-p",
            "oxidize-pdf",
            "--example",
            "corpusgen_export",
            "--",
            str(jobs_path),
            str(out_path),
        ]
    )
    subprocess.run(command, check=True, cwd=repo_root)
    export = json.loads(out_path.read_text())
    # full page text must not linger on disk inside the record (rule 1):
    # the committed export-raw keeps SHA-256 only, written at the end
    out_path.unlink(missing_ok=True)
    jobs_path.unlink(missing_ok=True)
    work_dir.rmdir()
    return export


def env_binary(repo_root: Path):
    override = os.environ.get("CORPUSGEN_EXPORT_BIN")
    if override:
        return Path(override)
    for profile in ("debug", "release"):
        candidate = repo_root / "target" / profile / "examples" / "corpusgen_export"
        if candidate.is_file():
            return candidate
    return None


def metric_sensitivity_controls(expected: str, extracted: str) -> dict | None:
    """Per-pair alive-check for the content metric (0.0 must never come from a
    degenerate pair). Mutations of the extraction MUST score >0:
    - drop_token: loses one token occurrence (multiset differs);
    - corrupt_char: changes one character (breaks one token).
    Returns None when nothing can be mutated (extraction has no tokens; that
    pair already scores 1.0 against a non-empty expectation). Raises on a dead
    metric: a mutation scoring 0.0 means the comparison is not measuring the
    bytes it was handed."""
    toks = extracted.split()
    if not toks:
        return None
    drop = content_edit_distance(expected, " ".join(toks[:-1]))
    corrupt = content_edit_distance(expected, " ".join([toks[0] + "\ufffe"] + toks[1:]))
    if drop == 0.0 or corrupt == 0.0:
        raise ValueError(
            f"degenerate metric pair: mutation controls scored {drop}/{corrupt} "
            "(expected >0); refusing to publish a 0.0 from a dead comparison"
        )
    return {"drop_token": drop, "corrupt_char": corrupt}


def score(run_root: Path, repo_root: Path, work_dir: Path) -> dict:
    cells = discover_cells(run_root)
    if not cells:
        raise ValueError(f"no sealed cells under {run_root}")
    for cell in cells:
        verify_seal(cell)
    export = run_exporter(repo_root, cells, work_dir)
    per_cell = []
    for cell in cells:
        name = f"{cell['page']}/{cell['cell']}"
        expected = pagespec_text(json.loads(cell["pagespec"].read_text()))
        # a cell without expected text is unscoreable, never a vacuous 0.0
        has_expected = bool(normalize(expected))
        result = dictexport(export, name)
        row = {
            "page": cell["page"],
            "cell": cell["cell"],
            "claim": cell["claim"],
            "producer": cell["producer"],
            "artifact_sha256": cell["artifact_sha256"],
            "manifest_sha256": cell["manifest_sha256"],
            "gt_chars": len(normalize(expected)),
            "profiles": {},
        }
        for profile in ("strict", "recovery"):
            data = result.get(profile, {})
            pages = data.get("pages") or []
            joined = "\n".join(pages)
            scoreable = data.get("ok", False) and has_expected
            entry = {
                "ok": data.get("ok", False),
                "error": data.get("error"),
                "chars": len(normalize(joined)),
                # primary: token-multiset content recovery (0 <=> same content)
                "content_edit_dist": content_edit_distance(expected, joined) if scoreable else None,
                # secondary: positional stream edit distance (includes reading
                # order and segmentation effects; conservative)
                "stream_edit_dist": normalized_edit_distance(expected, joined) if scoreable else None,
                # alive-check for the content metric on this exact pair
                "controls": (
                    metric_sensitivity_controls(expected, joined)
                    if scoreable and normalize(joined)
                    else None
                ),
            }
            row["profiles"][profile] = entry
        per_cell.append(row)
    return {"schema": SCHEMA, "cells": per_cell, "export": export}


def dictexport(export: dict, name: str) -> dict:
    for entry_name, result in export["results"]:
        if entry_name == name:
            return result
    raise ValueError(f"exporter did not produce a result for {name}")


def summarize(report: dict) -> dict:
    summary = {}
    for claim in CLAIMS:
        rows = [c for c in report["cells"] if c["claim"] == claim]
        entry = {"cells": len(rows), "profiles": {}}
        for profile in ("strict", "recovery"):
            scored = [c["profiles"][profile]["content_edit_dist"] for c in rows
                      if c["profiles"][profile]["content_edit_dist"] is not None]
            streams = [c["profiles"][profile]["stream_edit_dist"] for c in rows
                       if c["profiles"][profile]["stream_edit_dist"] is not None]
            entry["profiles"][profile] = {
                "scored": len(scored),
                "unscored": len(rows) - len(scored),
                "mean_content_edit_dist": sum(scored) / len(scored) if scored else None,
                "max_content_edit_dist": max(scored) if scored else None,
                "mean_stream_edit_dist": sum(streams) / len(streams) if streams else None,
            }
        summary[claim] = entry
    return summary


def export_for_record(export: dict) -> dict:
    """Instrument rule 1 (no derived corpus bytes in git): the committed
    raw export keeps every number and error, but page texts are replaced
    by their SHA-256 so the record stays checkable without shipping
    ground-truth content."""
    slim = dict(export)
    results = []
    for name, result in export["results"]:
        entry = {}
        for profile in ("strict", "recovery"):
            data = dict(result.get(profile, {}))
            pages = data.pop("pages", [])
            data["pages_sha256"] = [sha256_bytes(p.encode()) for p in pages]
            entry[profile] = data
        results.append([name, entry])
    slim["results"] = results
    return slim


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("run_root", type=Path, help="sealed corpusgen run directory")
    parser.add_argument("--out", type=Path, required=True, help="record directory to write")
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parents[2],
        help="product repository root",
    )
    args = parser.parse_args(argv)
    work = args.out / "_work"
    work.mkdir(parents=True, exist_ok=True)
    report = score(args.run_root, args.repo_root, work)
    summary = summarize(report)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "export-raw.json").write_text(
        json.dumps(export_for_record(report["export"]), indent=2, ensure_ascii=False) + "\n"
    )
    (args.out / "per-cell.json").write_text(
        json.dumps({"schema": SCHEMA, "cells": report["cells"]}, indent=2, ensure_ascii=False) + "\n"
    )
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    shutil.rmtree(work, ignore_errors=True)
    print(json.dumps(summary, indent=2))
    print(f"\nwrote record JSONs under {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
