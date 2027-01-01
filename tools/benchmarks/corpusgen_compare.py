#!/usr/bin/env python3
"""Compare two corpusgen gate records over the same sealed cell population.

One responsibility: report aggregate and per-cell improvements/regressions
between a sealed baseline record and a candidate run of the product over the
same sealed corpus. No network, no corpus bytes, standard library only.

Population identity is the contract: both records must contain the exact same
``(page, cell, artifact_sha256)`` set and the same ``fold_typography`` flag.
A mismatch aborts instead of comparing different corpora or silently dropping
cells. Gating remains ``floors_gate.py``; this tool only measures deltas.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

SCHEMA = "oxidize-pdf-corpusgen-compare/v1"
GATE_SCHEMA = "oxidize-pdf-corpusgen-gate/v1"
CLAIMS = ("C1", "C2", "C3")
PROFILE_KEYS = ("strict", "recovery")
DELTA_TOL = 1e-12


def _load_record(directory: Path) -> tuple[dict, dict]:
    per_cell = json.loads((directory / "per-cell.json").read_text(encoding="utf-8"))
    summary = json.loads((directory / "summary.json").read_text(encoding="utf-8"))
    if per_cell.get("schema") != GATE_SCHEMA or summary.get("schema") != GATE_SCHEMA:
        raise ValueError(f"{directory}: unexpected corpusgen gate schema")
    if per_cell.get("fold_typography") != summary.get("fold_typography"):
        raise ValueError(f"{directory}: per-cell vs summary fold_typography mismatch")
    return per_cell, summary


def _index(per_cell: dict) -> dict[tuple[str, str, str], dict]:
    rows = per_cell["cells"]
    index = {}
    for row in rows:
        key = (row["page"], row["cell"], row["artifact_sha256"])
        if key in index:
            raise ValueError(f"duplicate cell identity: {key}")
        index[key] = row
    return index


def _direction(metric: str) -> str:
    return "higher_better" if metric in ("scored",) else "lower_better"


def _verdict(delta: float, metric: str) -> str:
    if abs(delta) <= DELTA_TOL:
        return "unchanged"
    improved = delta < 0 if _direction(metric) == "lower_better" else delta > 0
    return "improved" if improved else "regressed"


def compare(baseline_dir: Path, candidate_dir: Path) -> dict:
    base_cells, base_summary = _load_record(Path(baseline_dir))
    cand_cells, cand_summary = _load_record(Path(candidate_dir))
    if base_summary.get("fold_typography") != cand_summary.get("fold_typography"):
        raise ValueError("baseline and candidate fold_typography contracts differ")
    base_index, cand_index = _index(base_cells), _index(cand_cells)
    if set(base_index) != set(cand_index):
        only_base = sorted(set(base_index) - set(cand_index))[:5]
        only_cand = sorted(set(cand_index) - set(base_index))[:5]
        raise ValueError(
            f"population identity mismatch: baseline={len(base_index)} "
            f"candidate={len(cand_index)}; only_baseline={only_base} only_candidate={only_cand}"
        )

    aggregate = []
    for claim in CLAIMS:
        for profile in PROFILE_KEYS:
            b = base_summary[claim]["profiles"][profile]
            c = cand_summary[claim]["profiles"][profile]
            for metric in ("mean_content_edit_dist", "mean_stream_edit_dist", "scored", "unscored"):
                if b.get(metric) is None or c.get(metric) is None:
                    continue
                delta = c[metric] - b[metric]
                aggregate.append(
                    {
                        "claim": claim,
                        "profile": profile,
                        "metric": metric,
                        "baseline": b[metric],
                        "candidate": c[metric],
                        "delta": delta,
                        "direction": _direction(metric),
                        "verdict": _verdict(delta, metric),
                    }
                )

    counts = {"improved": 0, "regressed": 0, "unchanged": 0}
    changed = []
    scored_status_changes = 0
    for key in sorted(base_index):
        b_row, c_row = base_index[key], cand_index[key]
        for profile in PROFILE_KEYS:
            b = b_row["profiles"][profile]
            c = c_row["profiles"][profile]
            if bool(b.get("ok")) != bool(c.get("ok")):
                scored_status_changes += 1
            b_dist, c_dist = b.get("content_edit_dist"), c.get("content_edit_dist")
            if b_dist is None or c_dist is None:
                continue
            delta = c_dist - b_dist
            verdict = _verdict(delta, "content_edit_dist")
            counts[verdict] += 1
            if verdict != "unchanged":
                changed.append(
                    {
                        "page": key[0],
                        "cell": key[1],
                        "claim": b_row["claim"],
                        "profile": profile,
                        "baseline": b_dist,
                        "candidate": c_dist,
                        "delta": delta,
                        "verdict": verdict,
                    }
                )
    changed.sort(key=lambda item: (abs(item["delta"]), item["page"], item["cell"]), reverse=True)
    return {
        "schema": SCHEMA,
        "cells_total": len(base_index),
        "fold_typography": base_summary["fold_typography"],
        "aggregate": aggregate,
        "per_cell": {
            "counts": counts,
            "scored_status_changes": scored_status_changes,
            "top_regressions": [i for i in changed if i["verdict"] == "regressed"][:10],
            "top_improvements": [i for i in changed if i["verdict"] == "improved"][:10],
        },
    }


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    report = compare(args.baseline, args.candidate)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    agg = [r for r in report["aggregate"] if r["metric"] == "mean_content_edit_dist"]
    print(json.dumps({"cells_total": report["cells_total"], "per_cell_counts": report["per_cell"]["counts"],
                      "content_delta": [{"claim": r["claim"], "profile": r["profile"], "delta": r["delta"],
                                         "verdict": r["verdict"]} for r in agg]}, indent=2))
    print(f"wrote comparison under {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
