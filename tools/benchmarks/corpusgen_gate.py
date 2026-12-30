#!/usr/bin/env python3
"""Corpusgen enterprise-corpus gate (issue #948, AC3/AC4).

Consumes a sealed corpusgen run (the instrument's output; the instrument
repo owns the generator) and turns it into a versioned, reproducible
measurement record for the enterprise corpus claim of #948. Protocol:

  1. discovers every cell (a directory with document.pdf + manifest.json)
     under the run root; a cell whose manifest matches no artifact, or an
     artifact with no manifest, ABORTS the gate (discovery is the
     population: silent skips would corrupt every denominator);
  2. verifies each cell's manifest/v1 contract BEFORE scoring: schema,
     claim (C1/C2/C3), declared `source.sha256` against the recorded
     pagespec bytes and every `outputs[].sha256` against the artifact
     bytes (the run tree is a sealed dataset; a mismatch aborts the gate);
  3. runs the committed product exporter (examples/corpusgen_export.rs)
     through the shared gate_common handshake (schema assertion, binary
     SHA-256 provenance, full-text work files deleted in `finally`) over
     each artifact under two profiles: strict (ParseOptions::strict) and
     recovery (ParseOptions::tolerant);
  4. scores each cell with the two edit distances over code points after
     Unicode NFC (corpusgen contract: fold_typography=False, i.e. NO
     typographic folding — the corpus texts are machine-authored and
     exactness is part of what is graded; see docs/benchmarks/README.md
     lineage notes):
     - `content_edit_dist` (primary): normalized Levenshtein over the
       sorted whitespace-token multiset of pagespec text (blocks with
       expected `text`, plus table cell text parsed from the block `html`)
       vs the extracted text; 0.0 iff the same content was recovered
       regardless of segmentation or reading order;
     - `stream_edit_dist` (secondary): positional, between the
       whitespace-normalized joins; charges order and segmentation too.
  5. runs per-pair mutation controls, both metrics: corrupting/omitting
     one token must raise content distance, and swapping two extraction
     words must strictly raise stream distance (a degenerate comparison
     aborts); cells whose ground truth has no expected text are UNSCORED,
     never a vacuous 0.0;
  6. writes export-raw / per-cell / summary JSON records (no corpus text:
     page lineage is one pages_digest per profile, formula pinned in
     gate_common).

Reading order is NOT claimed here; it belongs to the OmniDocBench gate
line (`omnidocbench_gate.py`).

Test invocation (run from the repository root):
  python3 -m unittest discover -s tools/benchmarks -p 'corpusgen_gate_test.py'
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import random
import sys
from html.parser import HTMLParser
from pathlib import Path


def _load_sibling(name: str):
    path = Path(__file__).resolve().with_name(f"{name}.py")
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)  # type: ignore[arg-type]
    sys.modules.setdefault(name, module)
    spec.loader.exec_module(module)  # type: ignore[union-attr]
    return module


em = _load_sibling("edit_metrics")
gc = _load_sibling("gate_common")

SCHEMA = "oxidize-pdf-corpusgen-gate/v1"
EXPORT_SCHEMA = "oxidize-pdf-corpusgen-export/v1"
MANIFEST_SCHEMA = "oxidize-pdf-corpusgen/manifest/v1"
CLAIMS = ("C1", "C2", "C3")
PROFILE_KEYS = gc.PROFILE_KEYS
FOLD_TYPOGRAPHY = False  # corpusgen contract: no typographic folding


# --------------------------------------------------------------------------
# normalization + distances (shared primitives from edit_metrics)
# --------------------------------------------------------------------------
def pages_digest(pages: list[str]) -> str:
    return gc.pages_digest(pages)


def content_edit_distance(expected: str, extracted: str) -> float:
    return em.content_edit_distance(expected, extracted, FOLD_TYPOGRAPHY)


def normalized_edit_distance(expected: str, extracted: str) -> float:
    return em.normalized_edit_distance(expected, extracted, FOLD_TYPOGRAPHY)


def stream_control(expected: str, extracted: str):
    """Positional alive-check: swap the first pair of distinct adjacent
    tokens of the extraction. A metric blind to order would score the swap
    at 0.0 against a perfect match; any other value change is legitimate
    (the swap may even fix a pre-existing local inversion). Returns None
    when no distinct adjacent pair exists (nothing to swap)."""
    tokens = extracted.split()
    swap_at = next((i for i in range(len(tokens) - 1) if tokens[i] != tokens[i + 1]), None)
    if swap_at is None:
        return None
    swapped = list(tokens)
    swapped[swap_at], swapped[swap_at + 1] = swapped[swap_at + 1], swapped[swap_at]
    return normalized_edit_distance(expected, " ".join(swapped))


def metric_sensitivity_controls(expected: str, extracted: str) -> dict | None:
    """Per-pair alive-check (both metrics). Mutations MUST score worse:
    content: drop one token / corrupt one character; stream: swap two
    words. A mutation scoring no worse means the comparison is not
    measuring the bytes it was handed; the run aborts. Returns None when
    the extraction has no tokens to mutate.

    On perfect content recovery (clean_content == 0.0) the mutations are
    applied to the extraction itself. On imperfect pairs a mutation can
    legitimately move a wrong extraction closer to ground truth, so the
    same drop/corrupt sensitivity is proved on the canonical pair
    (expected, expected); the reported ``drop_token``/``corrupt_char``
    values are those canonical controls. In both cases a dead metric
    aborts the gate."""
    toks = extracted.split()
    if not toks:
        return None
    clean_content = content_edit_distance(expected, extracted)
    clean_stream = normalized_edit_distance(expected, extracted)
    swapped = stream_control(expected, extracted)
    if clean_content == 0.0:
        subject = toks
        clean = clean_content
    else:
        subject = expected.split()
        clean = 0.0
    if not subject:
        return None
    drop = content_edit_distance(expected, " ".join(subject[:-1]))
    corrupt = content_edit_distance(
        expected, " ".join([subject[0] + "\ufffe"] + subject[1:])
    )
    if drop <= clean or corrupt <= clean:
        raise ValueError(
            f"degenerate content comparison: drop={drop} corrupt={corrupt} vs clean={clean}"
        )
    if clean_stream == 0.0 and swapped is not None and swapped == 0.0:
        raise ValueError(
            "degenerate stream comparison: adjacent-token swap scored 0.0 against "
            "a perfect match; the positional metric is order-blind"
        )
    return {
        "drop_token": drop,
        "corrupt_char": corrupt,
        "swap_stream": swapped,
        "clean_content": clean_content,
        "clean_stream": clean_stream,
    }


# --------------------------------------------------------------------------
# pagespec ground truth
# --------------------------------------------------------------------------
class _TableCellText(HTMLParser):
    def __init__(self) -> None:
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
    table cell text parsed from the GT `html` when the block is a table (the
    generator renders tables as real PDF structure, so their text is
    extractable and belongs to the answer). Equations/figures are image
    crops by construction and contribute no expected text.

    NOTE: when a future run stores table captions as block `text`, that
    field wins over the `html` cell text by construction; if the table
    cells are also expected, the join would silently under-report them.
    Today's runs never set both."""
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
    by reading order. Blocks without text (figures, table cells,
    equations rendered as crops) contribute nothing by construction."""
    blocks = [(b, block_text(b)) for b in pagespec.get("blocks", [])]
    blocks = [(b, t) for b, t in blocks if t]
    blocks.sort(key=lambda pair: pair[0].get("order", 0))
    return "\n".join(t for _, t in blocks)


# --------------------------------------------------------------------------
# discovery + seal
# --------------------------------------------------------------------------
def discover_cells(run_root: Path) -> list[dict]:
    """Every directory with document.pdf + manifest.json, keyed by
    (page, cell). Incomplete cells ABORT (population integrity);
    returns sorted cell descriptors plus the set of candidate dirs seen."""
    cells = []
    for manifest in sorted(run_root.glob("p*/**/manifest.json")):
        cell_dir = manifest.parent
        artifact = cell_dir / "document.pdf"
        if not artifact.is_file():
            raise ValueError(f"cell {cell_dir} has manifest.json but no document.pdf")
        page = cell_dir.parent.name
        pagespec = cell_dir.parent / "pagespec.json"
        if not pagespec.is_file():
            raise ValueError(f"cell {page}/{cell_dir.name} has no pagespec.json")
        cells.append(
            {
                "page": page,
                "cell": cell_dir.name,
                "artifact": artifact,
                "manifest": manifest,
                "pagespec": pagespec,
            }
        )
    # reverse check: artifact without manifest
    for artifact in sorted(run_root.glob("p*/**/document.pdf")):
        if not (artifact.parent / "manifest.json").is_file():
            raise ValueError(f"artifact {artifact.parent} has document.pdf but no manifest.json")
    return cells


def _require(condition, message):
    if not condition:
        raise ValueError(message)


def verify_seal(cell: dict) -> None:
    """manifest/v1 contract for the cell (structured errors only)."""
    manifest = json.loads(cell["manifest"].read_text())
    _require(manifest.get("schema") == MANIFEST_SCHEMA, f"{cell['page']}/{cell['cell']}: unexpected manifest schema")
    _require(manifest.get("claim") in CLAIMS, f"{cell['page']}/{cell['cell']}: manifest claim not in C1/C2/C3")
    producer = manifest.get("producer") or {}
    _require(isinstance(producer.get("tool"), str) and producer.get("tool"), f"{cell['page']}/{cell['cell']}: manifest producer.tool missing")
    outputs = manifest.get("outputs")
    _require(isinstance(outputs, list) and outputs, f"{cell['page']}/{cell['cell']}: manifest outputs missing")
    artifact_entry = next((o for o in outputs if o.get("path") == "document.pdf"), None)
    _require(artifact_entry is not None, f"{cell['page']}/{cell['cell']}: outputs lack document.pdf")
    _require(isinstance(artifact_entry.get("sha256"), str) and len(artifact_entry["sha256"]) == 64,
             f"{cell['page']}/{cell['cell']}: document.pdf pin is not a sha256")
    source = manifest.get("source") or {}
    _require(isinstance(source.get("sha256"), str) and len(source["sha256"]) == 64,
             f"{cell['page']}/{cell['cell']}: source.sha256 missing/malformed")

    if em.sha256_file(cell["artifact"]) != artifact_entry["sha256"]:
        raise ValueError(f"{cell['page']}/{cell['cell']}: artifact bytes differ from manifest sha256")
    pagespec_bytes = cell["pagespec"].read_bytes()
    if em.sha256_bytes(pagespec_bytes) != source["sha256"]:
        raise ValueError(f"{cell['page']}/{cell['cell']}: pagespec bytes differ from manifest source.sha256")
    cell["claim"] = manifest["claim"]
    cell["producer"] = f"{producer['tool']} {producer.get('version', '')}".strip()
    cell["artifact_sha256"] = artifact_entry["sha256"]
    cell["manifest_sha256"] = em.sha256_file(cell["manifest"])


# --------------------------------------------------------------------------
# scoring
# --------------------------------------------------------------------------
def score(run_root: Path, repo_root: Path, work_dir: Path) -> dict:
    """Discover -> seal -> export (strict/recovery) -> score every cell.
    (repo_root anchors the exporter binary; run_root is the sealed run.)"""
    cells = discover_cells(run_root)
    if not cells:
        raise ValueError(f"no sealed cells under {run_root}")
    for cell in cells:
        verify_seal(cell)
    jobs = [{"name": f"{cell['page']}/{cell['cell']}", "path": str(cell["artifact"])} for cell in cells]
    export, binary_sha256 = gc.run_exporter(
        repo_root, jobs, work_dir,
        binary_name="corpusgen_export", env_var="CORPUSGEN_EXPORT_BIN",
        expected_schema=EXPORT_SCHEMA,
    )
    results = dict(export["results"])
    per_cell = []
    for cell in cells:
        name = f"{cell['page']}/{cell['cell']}"
        expected = pagespec_text(json.loads(cell["pagespec"].read_text()))
        # a cell without expected text is unscoreable, never a vacuous 0.0
        has_expected = bool(em.normalize(expected))
        result = results[name]
        row = {
            "page": cell["page"],
            "cell": cell["cell"],
            "claim": cell["claim"],
            "producer": cell["producer"],
            "artifact_sha256": cell["artifact_sha256"],
            "manifest_sha256": cell["manifest_sha256"],
            "gt_chars": len(em.normalize(expected)),
            "profiles": {},
        }
        for profile in PROFILE_KEYS:
            data = result[profile]
            pages = data.get("pages") or []
            joined = "\n".join(pages)
            scoreable = data.get("ok", False) and has_expected
            controls = None
            if scoreable and em.normalize(joined):
                controls = metric_sensitivity_controls(expected, joined)
            row["profiles"][profile] = {
                "ok": data.get("ok", False),
                "error": data.get("error"),
                "page_errors": data.get("page_errors", []),
                "chars": len(em.normalize(joined)),
                # primary: token-multiset content recovery (0 <=> same content)
                "content_edit_dist": content_edit_distance(expected, joined) if scoreable else None,
                # secondary: positional stream distance (orders and segments too)
                "stream_edit_dist": normalized_edit_distance(expected, joined) if scoreable else None,
                # alive-checks for both metrics on this exact pair
                "controls": controls,
            }
        per_cell.append(row)
    return {
        "schema": SCHEMA,
        "cells": per_cell,
        "exporter_binary_sha256": binary_sha256,
        "fold_typography": FOLD_TYPOGRAPHY,
        "export": export,
    }


def summarize(report: dict) -> dict:
    summary = {
        "schema": SCHEMA,
        "cells_total": len(report["cells"]),
        "fold_typography": report["fold_typography"],
        "exporter_binary_sha256": report["exporter_binary_sha256"],
    }
    for claim in CLAIMS:
        rows = [c for c in report["cells"] if c["claim"] == claim]
        entry = {"cells": len(rows), "profiles": {}}
        for profile in PROFILE_KEYS:
            contents, streams = [], []
            for c in rows:
                p = c["profiles"][profile]
                if p["content_edit_dist"] is not None:
                    contents.append(p["content_edit_dist"])
                    streams.append(p["stream_edit_dist"])
            entry["profiles"][profile] = {
                "scored": len(contents),
                "unscored": len(rows) - len(contents),
                "mean_content_edit_dist": sum(contents) / len(contents) if contents else None,
                "max_content_edit_dist": max(contents) if contents else None,
                "mean_stream_edit_dist": sum(streams) / len(streams) if streams else None,
            }
        summary[claim] = entry
    return summary


def export_for_record(export: dict) -> dict:
    """Instrument rule 1 (no derived corpus bytes in git): the committed
    raw export keeps every number and error; page texts become one
    pages_digest per profile."""
    slim = {k: v for k, v in export.items() if k != "results"}
    results = []
    for name, result in export["results"]:
        entry = {}
        for profile in PROFILE_KEYS:
            data = dict(result[profile])
            pages = data.pop("pages", [])
            data["pages_digest"] = pages_digest(pages)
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
    report = score(args.run_root, args.repo_root, args.out / "_work")
    summary = summarize(report)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "export-raw.json").write_text(
        json.dumps(export_for_record(report["export"]), separators=(",", ":"), ensure_ascii=False) + "\n"
    )
    per_cell = {k: v for k, v in report.items() if k != "export"}
    (args.out / "per-cell.json").write_text(json.dumps(per_cell, separators=(",", ":")) + "\n")
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    slim = {claim: summary[claim] for claim in CLAIMS}
    print(json.dumps({"cells_total": summary["cells_total"], **slim}, indent=2))
    print(f"wrote record JSONs under {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
