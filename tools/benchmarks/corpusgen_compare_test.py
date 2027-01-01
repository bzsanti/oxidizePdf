"""Unit tests for corpusgen_compare.py (synthetic records; no corpus required)."""

import importlib.util
import json
import unittest
from pathlib import Path

MODULE_PATH = Path(__file__).with_name("corpusgen_compare.py")
SPEC = importlib.util.spec_from_file_location("corpusgen_compare", MODULE_PATH)
assert SPEC and SPEC.loader
cc = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cc)


def record(rows, means=None, fold=False):
    per_cell = {"schema": cc.GATE_SCHEMA, "fold_typography": fold, "cells": rows}
    profiles = {}
    for claim in cc.CLAIMS:
        profiles[claim] = {
            "profiles": {
                profile: {
                    "scored": 1,
                    "unscored": 0,
                    "mean_content_edit_dist": (means or {}).get((claim, profile), 0.0),
                    "mean_stream_edit_dist": 0.0,
                }
                for profile in cc.PROFILE_KEYS
            }
        }
    summary = {
        "schema": cc.GATE_SCHEMA,
        "cells_total": len(rows),
        "fold_typography": fold,
        **profiles,
    }
    return per_cell, summary


def cell(page, cell_name, dist, ok=True, artifact="a" * 64):
    profiles = {}
    for profile in cc.PROFILE_KEYS:
        profiles[profile] = {"ok": ok, "content_edit_dist": dist, "stream_edit_dist": 0.0}
    return {
        "page": page,
        "cell": cell_name,
        "claim": "C1",
        "artifact_sha256": artifact,
        "profiles": profiles,
    }


class CompareTest(unittest.TestCase):
    def _write(self, root, per_cell, summary):
        root.mkdir(parents=True, exist_ok=True)
        (root / "per-cell.json").write_text(json.dumps(per_cell), encoding="utf-8")
        (root / "summary.json").write_text(json.dumps(summary), encoding="utf-8")

    def test_detects_improvement_and_regression(self):
        import tempfile

        base = cell("p0", "c0", 0.10)
        cand_better = cell("p0", "c0", 0.02)
        cand_worse = cell("p0", "c0", 0.30)
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            b, c1, c2 = root / "b", root / "c1", root / "c2"
            self._write(b, *record([base], {("C1", "strict"): 0.10, ("C1", "recovery"): 0.10}))
            self._write(c1, *record([cand_better], {("C1", "strict"): 0.02, ("C1", "recovery"): 0.02}))
            self._write(c2, *record([cand_worse], {("C1", "strict"): 0.30, ("C1", "recovery"): 0.30}))
            improved = cc.compare(b, c1)
            regressed = cc.compare(b, c2)
        self.assertEqual(improved["per_cell"]["counts"], {"improved": 2, "regressed": 0, "unchanged": 0})
        self.assertEqual(regressed["per_cell"]["counts"], {"improved": 0, "regressed": 2, "unchanged": 0})
        self.assertEqual(improved["aggregate"][0]["verdict"], "improved")
        self.assertEqual(regressed["aggregate"][0]["verdict"], "regressed")

    def test_population_identity_mismatch_aborts(self):
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            b, c = root / "b", root / "c"
            self._write(b, *record([cell("p0", "c0", 0.0)]))
            self._write(c, *record([cell("p0", "c0", 0.0, artifact="b" * 64)]))
            with self.assertRaises(ValueError):
                cc.compare(b, c)

    def test_fold_contract_mismatch_aborts(self):
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            b, c = root / "b", root / "c"
            self._write(b, *record([cell("p0", "c0", 0.0)], fold=False))
            self._write(c, *record([cell("p0", "c0", 0.0)], fold=True))
            with self.assertRaises(ValueError):
                cc.compare(b, c)

    def test_scored_status_change_is_counted(self):
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            b, c = root / "b", root / "c"
            self._write(b, *record([cell("p0", "c0", 0.0, ok=False)]))
            self._write(c, *record([cell("p0", "c0", 0.0, ok=True)]))
            report = cc.compare(b, c)
        self.assertEqual(report["per_cell"]["scored_status_changes"], 2)


if __name__ == "__main__":
    unittest.main()
