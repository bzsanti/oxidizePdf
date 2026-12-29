#!/usr/bin/env python3
"""Non-regression gate for the OmniDocBench v1.0 extraction baseline (#947 AC4).

Checks a sealed gate run (summary.json + the two official per-page score files +
the pinned dataset annotation) against docs/benchmarks/extraction-non-regression.json:

  * protocol pins (gate schema, dataset/evaluator revisions, serialization,
    population hash) must match exactly - a mismatch means the run is not
    comparable and is reported as INVALID, not as a regression;
  * every gated metric (Edit_dist, lower is better) may worsen by at most
    margins.fail_above_baseline (hard release gate) and is warned on from
    margins.warn_above_baseline; any improvement passes silently.

Standard library only. Exit codes: 0 pass (warnings allowed), 1 regression,
2 invalid run. GitHub Actions annotations (::error::/::warning::) are emitted
when GITHUB_ACTIONS=true so the failing metric is visible in the run UI.

Usage:
  python3 tools/benchmarks/non_regression_gate.py check \
    --baseline docs/benchmarks/extraction-non-regression.json \
    --summary  "$RUN/summary.json" \
    --dataset  ~/datasets/omnidocbench-v1.0-f5f559b/OmniDocBench.json \
    --text-scores  "$RUN/evaluation/result/predictions_quick_match_text_block_per_page_edit.json" \
    --order-scores "$RUN/evaluation/result/predictions_quick_match_reading_order_per_page_edit.json"
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import sys
from pathlib import Path

LANGUAGE_BUCKETS = {
    "english": "en",
    "simplified_chinese": "zh",
    "en_ch_mixed": "mixed",
}


def load_json(path: str | Path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def canonical_hash(value) -> str:
    payload = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n"
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def bucket_means(per_page: dict, dataset_pages: list) -> dict[str, list[float]]:
    """Join official per-page scores to dataset page languages."""
    language_by_key: dict[str, str] = {}
    for entry in dataset_pages:
        key = os.path.basename(entry["page_info"]["image_path"])
        language_by_key.setdefault(key, entry["page_info"].get("page_attribute", {}).get("language"))
    buckets: dict[str, list[float]] = {"en": [], "zh": [], "mixed": []}
    for key, value in per_page.items():
        bucket = LANGUAGE_BUCKETS.get(language_by_key.get(key))
        if bucket is not None:
            buckets[bucket].append(value)
    return buckets


def observed_metrics(summary: dict, text_scores: dict, order_scores: dict, dataset_pages: list) -> dict[str, float]:
    text_buckets = bucket_means(text_scores, dataset_pages)
    order_buckets = bucket_means(order_scores, dataset_pages)
    metrics = {
        "text_global": summary["metrics"]["official_global_text_edit_distance"],
        "order_global": math.fsum(order_scores.values()) / len(order_scores),
        "native_text_diagnostic": summary["metrics"]["native_text_edit_distance"],
    }
    for prefix, buckets in (("text", text_buckets), ("order", order_buckets)):
        for name, values in buckets.items():
            # An empty bucket must not crash the gate: it is skipped and the
            # baseline entry then reports n/a (reference) or invalid (gated).
            if values:
                metrics[f"{prefix}_{name}"] = math.fsum(values) / len(values)
    return metrics


def check_protocol(baseline: dict, summary: dict, text_scores: dict, order_scores: dict) -> list[str]:
    """Return the list of reasons this run is not comparable to the baseline."""
    pins = baseline["protocol"]
    identity = summary["identity"]
    counts = summary["counts"]
    problems = []
    checks = [
        ("gate schema", identity.get("schema_version"), pins["gate_schema_version"]),
        ("population version", identity.get("population_version"), pins["population_version"]),
        ("serialization", (identity.get("serialization") or {}).get("id"), pins["serialization"]),
        ("dataset revision", identity.get("dataset_revision"), pins["dataset_revision"]),
        ("evaluator revision", identity.get("evaluator_revision"), pins["evaluator_revision"]),
        ("ocr disabled", identity.get("ocr_enabled"), pins["ocr_enabled"]),
        ("submitted pages", counts.get("dataset"), pins["submitted_pages"]),
        ("scored pages", counts.get("scored"), pins["scored_pages"]),
        ("population hash", summary["population"].get("scored_pages_sha256"), pins["scored_pages_sha256"]),
    ]
    for label, observed, expected in checks:
        if observed != expected:
            problems.append(f"{label}: run has {observed!r}, baseline pins {expected!r}")
    if set(text_scores) != set(order_scores):
        problems.append("text and reading-order per-page key sets differ")
    if len(text_scores) != pins["scored_pages"]:
        problems.append(f"text per-page file has {len(text_scores)} entries, baseline pins {pins['scored_pages']}")
    if canonical_hash(sorted(text_scores)) != pins["scored_pages_sha256"]:
        problems.append("sorted per-page keys hash differs from the baseline population hash")
    return problems


def verdict_rows(baseline: dict, observed: dict) -> tuple[list[tuple], list[str]]:
    fail_margin = baseline["margins"]["fail_above_baseline"]
    warn_margin = baseline["margins"]["warn_above_baseline"]
    rows = []
    errors = []
    for name, spec in baseline["metrics"].items():
        gated = spec.get("gated", False)
        if name not in observed:
            # A missing gated metric invalidates the run; a missing reference
            # metric (e.g. an empty language bucket) is reported as n/a.
            if gated:
                errors.append(f"gated metric {name} missing from the run")
            else:
                rows.append((name, "reference", spec["baseline"], None, None, "n/a"))
            continue
        base_value = spec["baseline"]
        value = observed[name]
        delta = value - base_value
        if gated and delta > fail_margin:
            status = "FAIL"
        elif gated and delta > warn_margin:
            status = "WARN"
        else:
            status = "pass"
        rows.append((name, "gated" if gated else "reference", base_value, value, delta, status))
    return rows, errors


def annotate(status: str, row) -> None:
    if os.environ.get("GITHUB_ACTIONS") != "true":
        return
    level = {"FAIL": "error", "WARN": "warning"}[status]
    name, _, base_value, value, delta, _ = row
    print(f"::{level}::Extraction non-regression ({name}): {value:.6f} vs baseline "
          f"{base_value:.6f} (delta +{delta:.6f})")


def run_check(args) -> int:
    baseline = load_json(args.baseline)
    summary = load_json(args.summary)
    text_scores = load_json(args.text_scores)
    order_scores = load_json(args.order_scores)
    dataset_pages = load_json(args.dataset)
    if not isinstance(dataset_pages, list):
        print("INVALID: expected the OmniDocBench annotation as a list of page objects")
        return 2

    problems = check_protocol(baseline, summary, text_scores, order_scores)
    if problems:
        print("INVALID: run is not comparable to the sealed baseline (#947 AC4):")
        for problem in problems:
            print(f"  - {problem}")
        print("Fix the protocol/population mismatch or re-seal the baseline from a "
              "new docs/benchmarks/extraction-<version>/ record; do not edit baselines "
              "to silence the gate.")
        return 2

    observed = observed_metrics(summary, text_scores, order_scores, dataset_pages)
    rows, missing = verdict_rows(baseline, observed)
    if missing:
        print("INVALID: baseline metrics missing from the run:", ", ".join(missing))
        return 2

    print(f"protocol and population match the sealed baseline "
          f"(sealed from {baseline['sealed_from']['record']} @ {baseline['sealed_from']['tag']})")
    print(f"{'metric':24} {'role':10} {'baseline':>12} {'observed':>12} {'delta':>10}  verdict")
    failures = 0
    for row in rows:
        name, role, base_value, value, delta, status = row
        if value is None:
            print(f"{name:24} {role:10} {base_value:12.6f} {'n/a':>12} {'n/a':>10}  n/a")
            continue
        sign = "+" if delta > 0 else ""
        print(f"{name:24} {role:10} {base_value:12.6f} {value:12.6f} {sign}{delta:9.6f}  {status}")
        if status in ("FAIL", "WARN"):
            annotate(status, row)
        failures += status == "FAIL"
    margins = baseline["margins"]
    print(f"margins: fail above baseline +{margins['fail_above_baseline']}, "
          f"warn above baseline +{margins['warn_above_baseline']}")
    if failures:
        print(f"REGRESSION: {failures} gated metric(s) exceeded the release margin")
        return 1
    print("non-regression gate: PASS")
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    check = sub.add_parser("check", help="check a sealed run against the baseline")
    check.add_argument("--baseline", required=True)
    check.add_argument("--summary", required=True)
    check.add_argument("--dataset", required=True)
    check.add_argument("--text-scores", required=True)
    check.add_argument("--order-scores", required=True)
    check.set_defaults(func=run_check)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
