"""Unit tests for corpusgen_gate.py (fixed vectors, no corpus required)."""

import json
import tempfile
import unittest
from pathlib import Path

import corpusgen_gate as gate
import gate_common as gc


class NormalizeTest(unittest.TestCase):
    def test_collapses_all_whitespace(self):
        self.assertEqual(gate.em.normalize("  a\t b \n c  "), "a b c")

    def test_cjk_untouched(self):
        self.assertEqual(gate.em.normalize("国资 背景"), "国资 背景")

    def test_fold_is_off_for_corpusgen(self):
        self.assertFalse(gate.FOLD_TYPOGRAPHY)
        # curly apostrophe is NOT equivalent here: content distance > 0
        self.assertGreater(gate.content_edit_distance("JOHN'S", "JOHN\u2019S"), 0.0)


class EditDistanceTest(unittest.TestCase):
    def test_classic_vectors(self):
        self.assertAlmostEqual(gate.content_edit_distance("abc", "abd"), 1 / 3)
        self.assertEqual(gate.normalized_edit_distance("a b", "a   b"), 0.0)
        self.assertEqual(gate.normalized_edit_distance("", ""), 0.0)

    def test_cjk_vectors(self):
        self.assertEqual(gate.content_edit_distance("国资背景", "国资背景"), 0.0)
        self.assertAlmostEqual(gate.content_edit_distance("国资背景", "国资景背"), 0.5)


class PagespecTest(unittest.TestCase):
    def test_only_text_blocks_in_order(self):
        spec = {
            "blocks": [
                {"order": 3, "kind": "text", "text": "third"},
                {"order": 1, "kind": "title", "text": "first"},
                {"order": 2, "kind": "figure", "text": ""},
                {"order": 4, "kind": "table"},
            ]
        }
        self.assertEqual(gate.pagespec_text(spec), "first\nthird")

    def test_table_cells_from_html(self):
        spec = {
            "blocks": [
                {"order": 1, "kind": "text", "text": "intro"},
                {
                    "order": 2,
                    "kind": "table",
                    "html": '<table border="1"><tr><th>H1</th><th>H2</th></tr>'
                    "<tr><td>a &amp; b</td><td> c \n d </td></tr></table>",
                },
            ]
        }
        self.assertEqual(gate.pagespec_text(spec), "intro\nH1 H2 a & b c d")

    def test_block_text_prefers_text_field(self):
        block = {"kind": "table", "text": "caption-ish", "html": "<table><tr><td>x</td></tr></table>"}
        self.assertEqual(gate.block_text(block), "caption-ish")


class ControlsTest(unittest.TestCase):
    def test_live_pair_controls_positive(self):
        controls = gate.metric_sensitivity_controls("alpha beta gamma", "alpha beta gamma")
        self.assertEqual(controls["clean_content"], 0.0)
        self.assertGreater(controls["drop_token"], 0.0)
        self.assertGreater(controls["corrupt_char"], 0.0)
        self.assertGreater(controls["swap_stream"], 0.0)  # order-blind metric would be 0

    def test_dead_content_comparison_raises(self):
        original = gate.em.content_edit_distance
        gate.em.content_edit_distance = lambda a, b, fold=False: 0.0
        try:
            with self.assertRaises(ValueError):
                gate.metric_sensitivity_controls("alpha beta gamma", "alpha beta gamma")
        finally:
            gate.em.content_edit_distance = original

    def test_order_blind_stream_raises_on_perfect_match(self):
        original = gate.em.normalized_edit_distance
        gate.em.normalized_edit_distance = lambda a, b, fold=False: 0.0
        try:
            with self.assertRaises(ValueError):
                gate.metric_sensitivity_controls("alpha beta gamma", "alpha beta gamma")
        finally:
            gate.em.normalized_edit_distance = original

    def test_uniform_extraction_no_swappable_pair(self):
        controls = gate.metric_sensitivity_controls("a a a", "a a a")
        self.assertIsNone(controls["swap_stream"])
        self.assertGreater(controls["drop_token"], 0.0)

    def test_imperfect_pair_uses_canonical_control(self):
        # On a poor extraction, dropping a token can legitimately lower the
        # distance to ground truth; sensitivity must then be proved on the
        # canonical (expected, expected) pair, with the same record shape.
        controls = gate.metric_sensitivity_controls("alpha beta gamma", "delta epsilon")
        self.assertGreater(controls["clean_content"], 0.0)
        self.assertGreater(controls["drop_token"], 0.0)
        self.assertGreater(controls["corrupt_char"], 0.0)
        self.assertEqual(
            controls["drop_token"],
            gate.content_edit_distance("alpha beta gamma", "alpha beta"),
        )


class DiscoveryTest(unittest.TestCase):
    def _cell(self, root, artifact_bytes, pagespec_bytes, manifest):
        cell_dir = root / "p0" / "text-page"
        cell_dir.mkdir(parents=True)
        (root / "p0" / "pagespec.json").write_bytes(pagespec_bytes)
        (cell_dir / "document.pdf").write_bytes(artifact_bytes)
        (cell_dir / "manifest.json").write_text(json.dumps(manifest))
        return {
            "page": "p0",
            "cell": "text-page",
            "artifact": cell_dir / "document.pdf",
            "manifest": cell_dir / "manifest.json",
            "pagespec": root / "p0" / "pagespec.json",
        }

    def _manifest(self, artifact_sha, pagespec_sha):
        return {
            "schema": gate.MANIFEST_SCHEMA,
            "claim": "C1",
            "producer": {"tool": "oxidize-pdf", "version": "5.9.1"},
            "source": {"sha256": pagespec_sha},
            "outputs": [{"path": "document.pdf", "sha256": artifact_sha, "size": 10}],
        }

    def test_valid_seal_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            artifact = b"%PDF-1.4 artifact"
            pagespec = b'{"blocks": []}'
            manifest = self._manifest(gate.em.sha256_bytes(artifact), gate.em.sha256_bytes(pagespec))
            cell = self._cell(root, artifact, pagespec, manifest)
            gate.verify_seal(cell)
            self.assertEqual(cell["claim"], "C1")

    def test_tampered_artifact_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            pagespec = b'{"blocks": []}'
            manifest = self._manifest("0" * 64, gate.em.sha256_bytes(pagespec))
            cell = self._cell(root, b"anything", pagespec, manifest)
            with self.assertRaises(ValueError):
                gate.verify_seal(cell)

    def test_unknown_claim_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            artifact = b"x"
            pagespec = b"{}"
            manifest = self._manifest(gate.em.sha256_bytes(artifact), gate.em.sha256_bytes(pagespec))
            manifest["claim"] = "C9"
            cell = self._cell(root, artifact, pagespec, manifest)
            with self.assertRaises(ValueError):
                gate.verify_seal(cell)

    def test_missing_document_entry_is_structured(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest = self._manifest("0" * 64, "0" * 64)
            manifest["outputs"] = []
            cell = self._cell(root, b"x", b"{}", manifest)
            with self.assertRaises(ValueError):
                gate.verify_seal(cell)

    def test_discover_aborts_on_artifact_without_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            loose = root / "p0" / "ghost-cell"
            loose.mkdir(parents=True)
            (loose / "document.pdf").write_bytes(b"%PDF orphan")
            with self.assertRaises(ValueError):
                gate.discover_cells(root)

    def test_discover_aborts_on_manifest_without_artifact(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cell_dir = root / "p0" / "broken-cell"
            cell_dir.mkdir(parents=True)
            (cell_dir / "manifest.json").write_text("{}")
            with self.assertRaises(ValueError):
                gate.discover_cells(root)


class ScoreGuardsTest(unittest.TestCase):
    def _run_root(self, root, pagespec, export_pages):
        cell_dir = root / "p0" / "text-page"
        cell_dir.mkdir(parents=True)
        artifact = b"%PDF-1.4 x"
        pagespec_bytes = json.dumps(pagespec).encode()
        (root / "p0" / "pagespec.json").write_bytes(pagespec_bytes)
        (cell_dir / "document.pdf").write_bytes(artifact)
        (cell_dir / "manifest.json").write_text(
            json.dumps(
                {
                    "schema": gate.MANIFEST_SCHEMA,
                    "claim": "C1",
                    "producer": {"tool": "t", "version": "1"},
                    "source": {"sha256": gate.em.sha256_bytes(pagespec_bytes)},
                    "outputs": [
                        {"path": "document.pdf",
                         "sha256": gate.em.sha256_bytes(artifact),
                         "size": len(artifact)},
                    ],
                }
            )
        )
        return artifact, pagespec_bytes, export_pages

    def _score_with_export(self, pagespec, pages):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "run"
            repo = Path(tmp) / "repo"
            root.mkdir()
            repo.mkdir()
            self._run_root(root, pagespec, pages)
            original = gc.run_exporter
            gc.run_exporter = lambda repo_root, jobs, work, **kw: (
                {
                    "schema": gate.EXPORT_SCHEMA,
                    "results": [
                        [
                            "p0/text-page",
                            {
                                "strict": {"ok": True, "pages": pages, "error": None,
                                           "page_count": len(pages), "page_errors": []},
                                "recovery": {"ok": True, "pages": pages, "error": None,
                                             "page_count": len(pages), "page_errors": []},
                            },
                        ]
                    ],
                },
                "0" * 64,
            )
            try:
                report = gate.score(root, repo, repo / "_work")
            finally:
                gc.run_exporter = original
            return report["cells"][0]

    def test_cell_without_expected_text_is_unscored_not_zero(self):
        row = self._score_with_export(
            {"blocks": [{"order": 1, "kind": "figure", "text": ""}]}, ["anything here"]
        )
        self.assertEqual(row["gt_chars"], 0)
        profile = row["profiles"]["strict"]
        self.assertTrue(profile["ok"])
        self.assertIsNone(profile["content_edit_dist"])
        self.assertIsNone(profile["stream_edit_dist"])
        self.assertIsNone(profile["controls"])

    def test_scored_pair_carries_positive_controls(self):
        spec = {"blocks": [{"order": 1, "kind": "text", "text": "alpha beta gamma delta"}]}
        row = self._score_with_export(spec, ["alpha beta gamma delta"])
        profile = row["profiles"]["strict"]
        self.assertEqual(profile["content_edit_dist"], 0.0)
        self.assertEqual(profile["stream_edit_dist"], 0.0)
        self.assertGreater(profile["controls"]["drop_token"], 0.0)
        # clean stream == 0: any swap MUST move it (order-blind metric aborts)
        self.assertGreater(profile["controls"]["swap_stream"], 0.0)

    def test_legitimate_inversion_repair_by_swap_does_not_abort(self):
        # extraction is the gold with one adjacent inversion: the swap
        # control REPAIRS it (swap distance 0 < clean); that is legitimate
        # data, not a dead comparison, and must not raise
        spec = {"blocks": [{"order": 1, "kind": "text", "text": "alpha beta"}]}
        row = self._score_with_export(spec, ["beta alpha"])
        profile = row["profiles"]["strict"]
        self.assertEqual(profile["content_edit_dist"], 0.0)
        self.assertEqual(profile["controls"]["swap_stream"], 0.0)


class RecordTest(unittest.TestCase):
    def test_summary_counts_and_means(self):
        report = {
            "schema": gate.SCHEMA,
            "cells_total": 3,
            "fold_typography": False,
            "exporter_binary_sha256": "ab" * 32,
            "cells": [
                {"claim": "C1", "profiles": {"strict": {"content_edit_dist": 0.0, "stream_edit_dist": 0.0}, "recovery": {"content_edit_dist": 0.0, "stream_edit_dist": 0.0}}},
                {"claim": "C3", "profiles": {"strict": {"content_edit_dist": None, "stream_edit_dist": None}, "recovery": {"content_edit_dist": 0.5, "stream_edit_dist": 0.5}}},
                {"claim": "C3", "profiles": {"strict": {"content_edit_dist": 1.0, "stream_edit_dist": 1.0}, "recovery": {"content_edit_dist": 0.25, "stream_edit_dist": 0.25}}},
            ],
        }
        summary = gate.summarize(report)
        self.assertEqual(summary["cells_total"], 3)
        self.assertFalse(summary["fold_typography"])
        self.assertEqual(summary["exporter_binary_sha256"], "ab" * 32)
        self.assertEqual(summary["C3"]["profiles"]["strict"]["scored"], 1)
        self.assertEqual(summary["C3"]["profiles"]["strict"]["unscored"], 1)
        self.assertAlmostEqual(summary["C3"]["profiles"]["recovery"]["mean_content_edit_dist"], 0.375)

    def test_record_export_hides_page_text(self):
        export = {
            "schema": "x",
            "results": [["p/c", {"strict": {"ok": True, "pages": ["secret"], "error": None},
                                 "recovery": {"ok": True, "pages": ["secret"], "error": None}}]],
        }
        slim = gate.export_for_record(export)
        strict = slim["results"][0][1]["strict"]
        self.assertNotIn("pages", strict)
        self.assertEqual(strict["pages_digest"], gc.pages_digest(["secret"]))


if __name__ == "__main__":
    unittest.main()
