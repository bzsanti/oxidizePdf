"""Audit the sealed OmniDocBench v1.6 extraction record for oxidize-pdf 5.10.0.

Standard library only. Checks population counts, independently averages the
published per-page official scores, verifies the gate's canonical seals and
binds the committed files to each other and to the committed v1.6 config
fixture. Reproducing the run itself requires the pinned corpora; see README.md.
"""

import hashlib
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]


def read(name):
    return json.loads((HERE / name).read_text(encoding="utf-8"))


def canonical_hash(value):
    payload = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n"
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def file_hash(path: Path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


manifest = read("export-manifest.json")
summary = read("summary.json")
metrics = read("official-metrics.json")
text_pages = read("official-text-per-page.json")
order_pages = read("official-order-per-page.json")
run = read("evaluation-run.json")
language = read("language-split.json")

identity = manifest["identity"]
assert identity["schema_version"] == "oxidize-pdf-omnidocbench-gate/v2"
assert identity["population_version"] == "native-text-v1"
assert identity["protocol"] == "OmniDocBench-v1.6/end2end_eval/quick_match/text"
assert identity["dataset_revision"] == "aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec"
assert identity["evaluator_revision"] == "66489b1cba746369d3312e8238248143e086d130"
assert identity["ocr_enabled"] is False
assert identity["serialization"]["id"] == "rust-split-whitespace-v1"
assert identity["extraction_config"]["leaf_order"] == "stream"
# The sealed config hash must equal the fixture committed in this repository.
assert identity["evaluator_config_sha256"] == file_hash(
    REPO / "tools/benchmarks/fixtures/omnidocbench-v1.6-official.yaml")
assert manifest["provenance"]["git_sha"] == "e3e1755bb4159665f0fd38c4320c8d0254e4f463"
assert manifest["provenance"]["worktree_clean"] is True
assert summary["identity"] == identity
assert summary["provenance"] == manifest["provenance"]

# Subset provenance: the measured population is the deterministic PDF-available
# subset of the pinned v1.6 annotation (981 of 1651 pages; the rest have no
# published source PDF). The full annotation hash binds it to revision aa1ee96.
dataset_repo = manifest["provenance"]["dataset_repository"]
assert dataset_repo["source_annotation_sha256"] == (
    "a45cd84b04ad8b793e775089640e6b681209abea33ead54c1828ddca35fae496")
assert dataset_repo["source_pages"] == 1651
assert dataset_repo["derived_pages"] == 981

counts = manifest["counts"]
assert counts["attempted"] == counts["written"] == 981
assert counts["failed"] == len(manifest["failures"]) == 0
assert summary["counts"]["dataset"] == 981
assert summary["counts"]["scored"] == summary["counts"]["official_text_scorable"] == 921
assert summary["counts"]["official_text_unscored"] == 60
assert summary["counts"]["included_native"] == 780
assert summary["counts"]["excluded_native"] == 141
assert len(manifest["prediction_hashes"]) == 981

# v1.6 official denominators differ per metric: 921 text, 973 reading order.
assert len(text_pages) == 921
assert len(order_pages) == 973
assert set(text_pages) <= set(order_pages)
expected_order_counts = {"en": 288, "zh": 606, "mixed": 79}
expected_text_counts = {"en": 275, "zh": 568, "mixed": 78}
for name, expected in (("text_block", expected_text_counts), ("reading_order", expected_order_counts)):
    for bucket, pages in expected.items():
        assert language[name][bucket]["pages"] == pages, (name, bucket)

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

# Release baseline figures (headline v1.6, PDF-available subset of 981 pages).
assert math.isclose(
    metrics["text_block"]["all"]["Edit_dist"]["ALL_page_avg"],
    0.4919018598454114, rel_tol=0, abs_tol=1e-12)
assert math.isclose(
    metrics["reading_order"]["all"]["Edit_dist"]["ALL_page_avg"],
    0.38107815361642217, rel_tol=0, abs_tol=1e-12)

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
assert run["scores_sha256"] == file_hash(HERE / "official-text-per-page.json")

print("981 pages exported (981 = v1.6 PDF-available subset of 1651), 0 failures;")
print("921 official text scores, 973 official reading-order scores; seals consistent")
print(f"native-text diagnostic (780 pages): mean Edit_dist={summary['metrics']['native_text_edit_distance']:.16f}")
