"""Unit tests for the release floors gate (stdlib only, no network, no cargo).

Also includes a real-data test: the committed sealed records themselves must
pass the floors file, i.e. the release gate would not block the release that
sealed them.
"""

from __future__ import annotations

import importlib.util
import json
import unittest
from pathlib import Path

# Loaded by path, not by name: this test also runs standalone from the repo
# root (local pre-release validation) where tools/benchmarks is not on
# sys.path, the same way non_regression_gate_test.py loads its module.
MODULE_PATH = Path(__file__).with_name("floors_gate.py")
SPEC = importlib.util.spec_from_file_location("floors_gate", MODULE_PATH)
assert SPEC and SPEC.loader
fg = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fg)

REPO = Path(__file__).resolve().parents[2]
FLOORS = REPO / "docs" / "benchmarks" / "floors-non-regression.json"


def t7_summary(coverage=0.9957, proxy=0.9995, f1=0.9976, scored=196, unscored=0):
    prof = {
        "docs_scored": scored,
        "docs_unscored": unscored,
        "micro_coverage": coverage,
        "micro_precision_proxy": proxy,
        "micro_f1": f1,
    }
    return {"schema": "oxidize-pdf-t7-gate/v1", "strict": dict(prof), "recovery": dict(prof)}


def corpusgen_summary(c1=0.0, c3_scored=7, c3_dist=0.001, unscored=0):
    return {
        "schema": "oxidize-pdf-corpusgen-gate/v1",
        "fold_typography": False,
        "C1": {"profiles": {"strict": {"mean_content_edit_dist": c1, "unscored": unscored},
                             "recovery": {"mean_content_edit_dist": c1, "unscored": unscored}}},
        "C2": {"profiles": {"strict": {"mean_content_edit_dist": c1, "unscored": unscored},
                            "recovery": {"mean_content_edit_dist": c1, "unscored": unscored}}},
        "C3": {
            "profiles": {
                "strict": {"scored": c3_scored, "mean_content_edit_dist": c3_dist},
                "recovery": {"scored": c3_scored, "mean_content_edit_dist": c3_dist},
            }
        },
    }


class FloorsGateTest(unittest.TestCase):
    def _run(self, t7=None, cg=None, cg_gt=None):
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            summaries = {}
            if t7 is not None:
                p = Path(td) / "t7.json"
                p.write_text(json.dumps(t7), encoding="utf-8")
                summaries["t7_cuad"] = p
            if cg is not None:
                p = Path(td) / "cg.json"
                p.write_text(json.dumps(cg), encoding="utf-8")
                summaries["corpusgen_multi_producer"] = p
            if cg_gt is not None:
                p = Path(td) / "cg_gt.json"
                p.write_text(json.dumps(cg_gt), encoding="utf-8")
                summaries["corpusgen_gt_expansion"] = p
            return fg.run(FLOORS, summaries)

    def test_happy_path_passes(self):
        results, overall = self._run(t7_summary(), corpusgen_summary(), corpusgen_summary(c3_scored=5886))
        self.assertEqual(overall, "PASS")
        self.assertTrue(all(r["status"] == "pass" for r in results))

    def test_coverage_below_floor_fails(self):
        results, overall = self._run(t7_summary(coverage=0.98), corpusgen_summary(), corpusgen_summary(c3_scored=5886))
        self.assertEqual(overall, "FAIL")
        self.assertIn("t7.strict.micro_coverage", [r["check"] for r in results if r["status"] == "fail"])

    def test_warn_band_reports_but_passes(self):
        # 0.992: above the 0.99 floor but within the 0.005 warn band.
        results, overall = self._run(t7_summary(coverage=0.992, proxy=0.992, f1=0.992), corpusgen_summary(), corpusgen_summary(c3_scored=5886))
        self.assertEqual(overall, "WARN")
        self.assertTrue(any(r["status"] == "warn" for r in results))
        self.assertFalse(any(r["status"] == "fail" for r in results))

    def test_corpusgen_c3_recovery_shortfall_fails(self):
        _, overall = self._run(t7_summary(), corpusgen_summary(c3_scored=6), corpusgen_summary(c3_scored=5886))
        self.assertEqual(overall, "FAIL")

    def test_unscored_violation_fails(self):
        _, overall = self._run(t7_summary(), corpusgen_summary(unscored=1), corpusgen_summary(c3_scored=5886))
        self.assertEqual(overall, "FAIL")

    def test_schema_mismatch_is_structural_error(self):
        bad = t7_summary()
        bad["schema"] = "oxidize-pdf-t7-gate/v0"
        with self.assertRaises(ValueError):
            self._run(bad, corpusgen_summary(), corpusgen_summary(c3_scored=5886))

    def test_missing_summary_is_structural_error(self):
        with self.assertRaises(ValueError):
            self._run(t7_summary(), None)

    def test_fold_typography_contract_mismatch_is_error(self):
        cg = corpusgen_summary()
        cg["fold_typography"] = True
        with self.assertRaises(ValueError):
            self._run(t7_summary(), cg, corpusgen_summary(c3_scored=5886))

    def test_committed_records_pass_their_own_floors(self):
        summaries = {
            "t7_cuad": REPO / "docs/benchmarks/t7-enterprise-2026-12/summary.json",
            "corpusgen_multi_producer": REPO / "docs/benchmarks/corpusgen-2026-12-24-multi-producer/summary.json",
            "corpusgen_gt_expansion": REPO / "docs/benchmarks/corpusgen-2026-12-25-gt-expansion/summary.json",
        }
        for path in summaries.values():
            self.assertIsInstance(fg.load_json(path), dict)
        results, overall = fg.run(FLOORS, summaries)
        self.assertEqual(overall, "PASS", json.dumps(results, indent=2))


if __name__ == "__main__":
    unittest.main()
