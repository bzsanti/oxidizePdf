"""Audit the published numerical OmniDocBench 5.7.0 record."""

import json
import math
import statistics
from pathlib import Path


HERE = Path(__file__).resolve().parent


def read(name):
    return json.loads((HERE / name).read_text(encoding="utf-8"))


summary = read("summary.json")
report = read("export-report.json")
native = read("native-subset-summary.json")
metrics = read("official-metrics.json")

assert summary["version"] == "5.7.0"
assert summary["evaluated"] == report["evaluated"] == 981
assert summary["extraction_errors"] == report["extraction_errors"] == 0
assert report["failures"] == []
assert native["evaluated"] == 636
assert sum(1 for _ in (HERE / "native-subset-pages.jsonl").open(encoding="utf-8")) == 636

for filename, category, field in (
    ("official-text-per-page.json", "text_block", "text_edit_distance"),
    ("official-order-per-page.json", "reading_order", "reading_order_edit_distance"),
):
    pages = read(filename)
    assert len(pages) == 921
    observed = math.fsum(pages.values()) / len(pages)
    expected = metrics[category]["all"]["Edit_dist"]["ALL_page_avg"]
    assert math.isclose(observed, expected, rel_tol=0, abs_tol=1e-12)
    assert math.isclose(observed, summary[field], rel_tol=0, abs_tol=1e-12)
    print(f"{category}: {len(pages)} scored pages, mean Edit_dist={observed:.16f}")

print("981 exported pages, 0 extraction errors; separate native diagnostic: 636 pages")

performance = read("reading-performance-summary.json")
performance_manifest = read("reading-performance-manifest.json")
assert performance["protocol"] == performance_manifest["protocol"] == "pdf-reading-v1"
samples = [json.loads(line) for line in (HERE / "reading-performance-samples.jsonl").open(encoding="utf-8")]
assert len(samples) == 40
for row in performance["rows"]:
    group = [sample for sample in samples if sample["scenario"] == row["scenario"]]
    assert len(group) == row["samples"] == 20
    assert all(sample["reading_text_validated"] for sample in group)
    assert all(sample["validation"]["exact_text"] for sample in group)
    median_ms = statistics.median(sample["elapsed_ns"] / sample["documents"] / 1e6 for sample in group)
    median_throughput = statistics.median(
        1e9 * sample["documents"] / sample["elapsed_ns"] for sample in group
    )
    assert math.isclose(median_ms, row["median_ms_per_document"], rel_tol=0, abs_tol=1e-12)
    assert math.isclose(median_throughput, row["median_documents_per_second"], rel_tol=0, abs_tol=1e-9)
    print(f"{row['scenario']}: {len(group)} samples, median={median_throughput:.1f} documents/s")
