import importlib.util
import json
import tempfile
import unittest
from argparse import Namespace
from pathlib import Path

MODULE_PATH = Path(__file__).with_name("non_regression_gate.py")
SPEC = importlib.util.spec_from_file_location("non_regression_gate", MODULE_PATH)
assert SPEC and SPEC.loader
GATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GATE)


def make_fixture():
    """A tiny but internally consistent baseline + run.

    Four officially scored pages (two english, two simplified_chinese) plus a
    fifth dataset page (en_ch_mixed) that carries no official score, mirroring
    the sealed records where 60 of 981 pages score nothing.
    """
    pages = [
        {"page_info": {"image_path": f"img/{name}.jpg", "page_attribute": {"language": language}}}
        for name, language in (
            ("a.pdf_1", "english"),
            ("b.pdf_2", "english"),
            ("c.pdf_3", "simplified_chinese"),
            ("d.pdf_4", "simplified_chinese"),
            ("e.pdf_5", "en_ch_mixed"),
        )
    ]
    # keys are the image basenames, as in the evaluator per-page files
    text_scores = {Path(p["page_info"]["image_path"]).name: 0.4 for p in pages[:4]}
    order_scores = {key: 0.2 for key in text_scores}
    scored_hash = GATE.canonical_hash(sorted(text_scores))
    summary = {
        "identity": {
            "schema_version": "test-schema",
            "population_version": "test-population",
            "serialization": {"id": "test-serialization"},
            "dataset_revision": "rev-dataset",
            "evaluator_revision": "rev-evaluator",
            "ocr_enabled": False,
        },
        "counts": {"dataset": 5, "scored": 4},
        "population": {"scored_pages_sha256": scored_hash},
        "metrics": {
            "official_global_text_edit_distance": 0.4,
            "native_text_edit_distance": 0.35,
        },
    }
    baseline = {
        "schema_version": "oxidize-pdf-extraction-non-regression/v1",
        "sealed_from": {"record": "docs/benchmarks/x", "tag": "v0.0.0"},
        "protocol": {
            "gate_schema_version": "test-schema",
            "population_version": "test-population",
            "serialization": "test-serialization",
            "dataset_revision": "rev-dataset",
            "evaluator_revision": "rev-evaluator",
            "ocr_enabled": False,
            "submitted_pages": 5,
            "scored_pages": 4,
            "scored_pages_sha256": scored_hash,
        },
        "margins": {"fail_above_baseline": 0.01, "warn_above_baseline": 0.003},
        "metrics": {
            "text_global": {"gated": True, "baseline": 0.4},
            "order_global": {"gated": True, "baseline": 0.2},
            "text_en": {"gated": True, "baseline": 0.4},
            "text_zh": {"gated": True, "baseline": 0.4},
            "text_mixed": {"gated": False, "baseline": 0.4},
            "order_en": {"gated": False, "baseline": 0.2},
            "order_zh": {"gated": False, "baseline": 0.2},
            "order_mixed": {"gated": False, "baseline": 0.2},
            "native_text_diagnostic": {"gated": False, "baseline": 0.35},
        },
    }
    return baseline, summary, pages, text_scores, order_scores


def write_run(tmpdir, baseline, summary, pages, text_scores, order_scores):
    root = Path(tmpdir)
    paths = {}
    for name, payload in (
        ("baseline.json", baseline),
        ("summary.json", summary),
        ("dataset.json", pages),
        ("text.json", text_scores),
        ("order.json", order_scores),
    ):
        target = root / name
        target.write_text(json.dumps(payload), encoding="utf-8")
        paths[name.split(".")[0]] = str(target)
    return Namespace(
        baseline=paths["baseline"],
        summary=paths["summary"],
        dataset=paths["dataset"],
        text_scores=paths["text"],
        order_scores=paths["order"],
    )


class ObservedMetricsTest(unittest.TestCase):
    def test_bucket_join_and_globals(self):
        _, summary, pages, text_scores, order_scores = make_fixture()
        observed = GATE.observed_metrics(summary, text_scores, order_scores, pages)
        self.assertAlmostEqual(observed["text_global"], 0.4)
        self.assertAlmostEqual(observed["order_global"], 0.2)
        self.assertAlmostEqual(observed["text_en"], 0.4)
        self.assertAlmostEqual(observed["text_zh"], 0.4)
        self.assertAlmostEqual(observed["native_text_diagnostic"], 0.35)

    def test_empty_bucket_is_skipped_not_divided(self):
        _, summary, pages, text_scores, order_scores = make_fixture()
        # no scored page is en_ch_mixed, so the mixed buckets must be absent
        observed = GATE.observed_metrics(summary, text_scores, order_scores, pages)
        self.assertNotIn("text_mixed", observed)
        self.assertNotIn("order_mixed", observed)

    def test_language_means_follow_the_join(self):
        _, summary, pages, text_scores, order_scores = make_fixture()
        for key in list(text_scores)[:2]:
            text_scores[key] = 1.0
        observed = GATE.observed_metrics(summary, text_scores, order_scores, pages)
        self.assertAlmostEqual(observed["text_en"], 1.0)
        self.assertAlmostEqual(observed["text_zh"], 0.4)

    def test_text_global_uses_the_sealed_summary_value(self):
        # text_global is taken from the gate summary (the sealed official
        # figure), not re-derived from the join; per-page values alone must
        # not move it.
        _, summary, pages, text_scores, order_scores = make_fixture()
        for key in list(text_scores)[:2]:
            text_scores[key] = 1.0
        observed = GATE.observed_metrics(summary, text_scores, order_scores, pages)
        self.assertAlmostEqual(observed["text_global"], 0.4)


class ProtocolTest(unittest.TestCase):
    def test_matching_run_has_no_problems(self):
        baseline, summary, _, text_scores, order_scores = make_fixture()
        self.assertEqual(GATE.check_protocol(baseline, summary, text_scores, order_scores), [])

    def test_revision_mismatch_is_invalid(self):
        baseline, summary, _, text_scores, order_scores = make_fixture()
        summary["identity"]["dataset_revision"] = "other"
        problems = GATE.check_protocol(baseline, summary, text_scores, order_scores)
        self.assertTrue(any("dataset revision" in p for p in problems))

    def test_population_change_is_invalid(self):
        baseline, summary, _, text_scores, order_scores = make_fixture()
        del text_scores[list(text_scores)[0]]
        problems = GATE.check_protocol(baseline, summary, text_scores, order_scores)
        self.assertTrue(any("population hash" in p for p in problems))
        self.assertTrue(any("per-page" in p for p in problems))

    def test_key_set_divergence_is_invalid(self):
        baseline, summary, _, text_scores, order_scores = make_fixture()
        order_scores["alien.jpg"] = 0.5
        problems = GATE.check_protocol(baseline, summary, text_scores, order_scores)
        self.assertTrue(any("key sets differ" in p for p in problems))


class VerdictTest(unittest.TestCase):
    def _rows(self, observed=None):
        baseline = make_fixture()[0]
        obs = observed or {name: spec["baseline"] for name, spec in baseline["metrics"].items()}
        return GATE.verdict_rows(baseline, obs)

    def test_baseline_reproduction_passes(self):
        rows, errors = self._rows()
        self.assertEqual(errors, [])
        self.assertTrue(all(row[5] == "pass" for row in rows))

    def test_regression_beyond_fail_margin(self):
        rows, _ = self._rows({"text_global": 0.4 + 0.02})
        statuses = {row[0]: row[5] for row in rows}
        self.assertEqual(statuses["text_global"], "FAIL")

    def test_bands_around_the_fail_margin(self):
        rows, _ = self._rows({"text_global": 0.4 + 0.0101})
        statuses = {row[0]: row[5] for row in rows}
        self.assertEqual(statuses["text_global"], "FAIL")
        rows, _ = self._rows({"text_global": 0.4 + 0.0099})
        statuses = {row[0]: row[5] for row in rows}
        self.assertEqual(statuses["text_global"], "WARN")

    def test_warn_band(self):
        rows, _ = self._rows({"text_global": 0.4 + 0.005})
        statuses = {row[0]: row[5] for row in rows}
        self.assertEqual(statuses["text_global"], "WARN")

    def test_improvement_passes(self):
        rows, _ = self._rows({"text_global": 0.4 - 0.05})
        statuses = {row[0]: row[5] for row in rows}
        self.assertEqual(statuses["text_global"], "pass")

    def test_reference_metrics_never_fail(self):
        rows, _ = self._rows({"order_en": 0.2 + 0.5})
        statuses = {row[0]: row[5] for row in rows}
        self.assertEqual(statuses["order_en"], "pass")

    def test_missing_metric_is_reported(self):
        rows, errors = self._rows({"text_global": 0.4})
        self.assertTrue(any("missing" in e for e in errors))


class EndToEndTest(unittest.TestCase):
    def test_pass_exit_zero(self):
        bundle = make_fixture()
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(GATE.run_check(write_run(tmp, *bundle)), 0)

    def test_regression_exit_one(self):
        baseline, summary, pages, text_scores, order_scores = make_fixture()
        summary["metrics"]["official_global_text_edit_distance"] = 0.4 + 0.02
        for key in text_scores:
            text_scores[key] += 0.02
        bundle = (baseline, summary, pages, text_scores, order_scores)
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(GATE.run_check(write_run(tmp, *bundle)), 1)

    def test_protocol_drift_exit_two(self):
        baseline, summary, pages, text_scores, order_scores = make_fixture()
        summary["identity"]["ocr_enabled"] = True
        bundle = (baseline, summary, pages, text_scores, order_scores)
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(GATE.run_check(write_run(tmp, *bundle)), 2)


if __name__ == "__main__":
    unittest.main()
