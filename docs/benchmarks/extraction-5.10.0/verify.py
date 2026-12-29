"""Audit the sealed OmniDocBench v1.0 extraction record for oxidize-pdf 5.10.0.

Standard library only. Checks population counts, independently averages the
published per-page official scores, verifies the gate's canonical seals and
binds the committed files to each other. Reproducing the run itself requires
the pinned corpus and evaluator; see README.md.
"""

import hashlib
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(name):
    return json.loads((HERE / name).read_text(encoding="utf-8"))


def canonical_hash(value):
    payload = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n"
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def file_hash(name):
    return hashlib.sha256((HERE / name).read_bytes()).hexdigest()


manifest = read("export-manifest.json")
summary = read("summary.json")
metrics = read("official-metrics.json")
text_pages = read("official-text-per-page.json")
order_pages = read("official-order-per-page.json")
run = read("evaluation-run.json")

identity = manifest["identity"]
assert identity["schema_version"] == "oxidize-pdf-omnidocbench-gate/v2"
assert identity["population_version"] == "native-text-v1"
assert identity["dataset_revision"] == "f5f559bddf50e36f7f9899d842d0006f13ce8afc"
assert identity["evaluator_revision"] == "337cc26965893db3ef53ddc119a6d6bb5bde096f"
assert identity["ocr_enabled"] is False
assert identity["serialization"]["id"] == "rust-split-whitespace-v1"
assert identity["extraction_config"]["leaf_order"] == "stream"
assert manifest["provenance"]["git_sha"] == "10ab34b7d75bced299339613c2c38a4307ac5c93"
assert manifest["provenance"]["worktree_clean"] is True
assert summary["identity"] == identity
assert summary["provenance"] == manifest["provenance"]

counts = manifest["counts"]
assert counts["attempted"] == counts["written"] == 981
assert counts["failed"] == len(manifest["failures"]) == 0
assert summary["counts"]["dataset"] == 981
assert summary["counts"]["scored"] == summary["counts"]["official_text_scorable"] == 921
assert summary["counts"]["official_text_unscored"] == 60
assert summary["counts"]["included_native"] == 780
assert summary["counts"]["excluded_native"] == 141
assert len(manifest["prediction_hashes"]) == 981

assert set(text_pages) == set(order_pages)
assert len(text_pages) == len(order_pages) == 921

for name, scores, expected in (
    ("text_block", text_pages, summary["metrics"]["official_global_text_edit_distance"]),
    ("reading_order", order_pages, None),
):
    observed = math.fsum(scores.values()) / len(scores)
    published = metrics[name]["all"]["Edit_dist"]["ALL_page_avg"]
    assert math.isclose(observed, published, rel_tol=0, abs_tol=1e-12), name
    if expected is not None:
        assert math.isclose(observed, expected, rel_tol=0, abs_tol=1e-12), name
    print(f"{name}: {len(scores)} scored pages, mean Edit_dist={observed:.16f}")

# Release record: 5.10.0 must reproduce the published 5.7.0 baseline aggregates.
assert math.isclose(
    metrics["text_block"]["all"]["Edit_dist"]["ALL_page_avg"],
    0.4757332970620679, rel_tol=0, abs_tol=1e-12)
assert math.isclose(
    metrics["reading_order"]["all"]["Edit_dist"]["ALL_page_avg"],
    0.29606391762852785, rel_tol=0, abs_tol=1e-12)

assert canonical_hash(sorted(text_pages)) == summary["population"]["scored_pages_sha256"]
assert canonical_hash(text_pages) == summary["artifacts"]["scores_sha256"]
assert manifest["dataset_sha256"] == summary["artifacts"]["dataset_sha256"]
assert manifest["predictions_sha256"] == summary["artifacts"]["predictions_sha256"]

assert run["schema_version"] == "omnidocbench-evaluation/v1"
assert run["identity"] == identity
# The public record normalizes machine paths (/home/<user>/ -> $HOME/),
# so this run-bound hash of the PRE-NORMALIZATION manifest bytes cannot be
# recomputed from the committed file; all path-independent seals below are.
assert run["identity"] == manifest["identity"]
assert run["dataset_sha256"] == manifest["dataset_sha256"]
assert run["predictions_sha256"] == manifest["predictions_sha256"]
assert run["scores_sha256"] == file_hash("official-text-per-page.json")

# Cross-record binding: this run must be byte-for-byte the #957 confirmation
# outputs (which are themselves per-page identical to the published 5.7.0
# baseline). Skip silently if the sibling record is not checked out.
conf = HERE.parent / "fix-957-confirmation"
if conf.is_dir():
    for name in ("official-text-per-page.json", "official-order-per-page.json"):
        assert (HERE / name).read_bytes() == (conf / name).read_bytes(), name
    print("per-page outputs byte-identical to docs/benchmarks/fix-957-confirmation/")

print("981 pages exported, 0 failures; 921 official text scores; seals consistent")
print(f"native-text diagnostic (780 pages): mean Edit_dist={summary['metrics']['native_text_edit_distance']:.16f}")
