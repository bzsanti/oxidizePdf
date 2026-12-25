#!/usr/bin/env python3
"""Unit tests for corpusgen_gate.py (fixed vectors, no corpus required)."""

import json
import tempfile
import unittest
from pathlib import Path

import corpusgen_gate as gate


class NormalizeTest(unittest.TestCase):
    def test_collapses_all_whitespace(self):
        self.assertEqual(gate.normalize("  a\t b \n c  "), "a b c")

    def test_nfc_composes(self):
        # U+0065 U+0301 composes to U+00E9; NFC first means equal strings.
        self.assertEqual(gate.normalize("e\u0301"), gate.normalize("\u00e9"))

    def test_cjk_untouched(self):
        self.assertEqual(gate.normalize("国资 背景"), "国资 背景")


class EditDistanceTest(unittest.TestCase):
    def test_classic_vectors(self):
        self.assertEqual(gate.edit_distance("kitten", "sitting"), 3)
        self.assertEqual(gate.edit_distance("", "abc"), 3)
        self.assertEqual(gate.edit_distance("abc", "abc"), 0)

    def test_cjk_vectors(self):
        self.assertEqual(gate.edit_distance("国资背景", "国资背景"), 0)
        self.assertEqual(gate.edit_distance("国资背景", "国资景背"), 2)

    def test_normalized_ratio(self):
        self.assertEqual(gate.normalized_edit_distance("a b", "a   b"), 0.0)
        self.assertEqual(gate.normalized_edit_distance("", ""), 0.0)
        self.assertAlmostEqual(gate.normalized_edit_distance("abc", "abd"), 1 / 3)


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


class SealTest(unittest.TestCase):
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
            manifest = self._manifest(gate.sha256_bytes(artifact), gate.sha256_bytes(pagespec))
            cell = self._cell(root, artifact, pagespec, manifest)
            gate.verify_seal(cell)
            self.assertEqual(cell["claim"], "C1")

    def test_tampered_artifact_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            pagespec = b'{"blocks": []}'
            manifest = self._manifest("0" * 64, gate.sha256_bytes(pagespec))
            cell = self._cell(root, b"anything", pagespec, manifest)
            with self.assertRaises(ValueError):
                gate.verify_seal(cell)

    def test_unknown_claim_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            artifact = b"x"
            pagespec = b"{}"
            manifest = self._manifest(gate.sha256_bytes(artifact), gate.sha256_bytes(pagespec))
            manifest["claim"] = "C9"
            cell = self._cell(root, artifact, pagespec, manifest)
            with self.assertRaises(ValueError):
                gate.verify_seal(cell)


class SummaryTest(unittest.TestCase):
    def test_summary_counts_and_means(self):
        report = {
            "cells": [
                {"claim": "C1", "profiles": {"strict": {"content_edit_dist": 0.0, "stream_edit_dist": 0.0}, "recovery": {"content_edit_dist": 0.0, "stream_edit_dist": 0.0}}},
                {"claim": "C3", "profiles": {"strict": {"content_edit_dist": None, "stream_edit_dist": None}, "recovery": {"content_edit_dist": 0.5, "stream_edit_dist": 0.5}}},
                {"claim": "C3", "profiles": {"strict": {"content_edit_dist": 1.0, "stream_edit_dist": 1.0}, "recovery": {"content_edit_dist": 0.25, "stream_edit_dist": 0.25}}},
            ]
        }
        summary = gate.summarize(report)
        self.assertEqual(summary["C1"]["cells"], 1)
        self.assertEqual(summary["C3"]["cells"], 2)
        self.assertEqual(summary["C3"]["profiles"]["strict"]["scored"], 1)
        self.assertEqual(summary["C3"]["profiles"]["strict"]["unscored"], 1)
        self.assertAlmostEqual(summary["C3"]["profiles"]["recovery"]["mean_content_edit_dist"], 0.375)

    def test_content_metric_is_order_and_segmentation_invariant(self):
        self.assertEqual(gate.content_edit_distance("a b\nc", "c b a"), 0.0)
        self.assertAlmostEqual(
            gate.content_edit_distance("a b", "a c"),
            gate.edit_distance("a\nb", "a\nc") / 3,
        )

    def test_canonical_multiset_keeps_duplicates(self):
        self.assertNotEqual(gate.canonical_multiset("a a b"), gate.canonical_multiset("a b b"))

    def test_record_export_hides_page_text(self):
        export = {
            "schema": "x",
            "results": [["p/c", {"strict": {"ok": True, "pages": ["secret"], "error": None}}]],
        }
        slim = gate.export_for_record(export)
        strict = slim["results"][0][1]["strict"]
        self.assertNotIn("pages", strict)
        self.assertEqual(strict["pages_sha256"], [gate.sha256_bytes(b"secret")])


if __name__ == "__main__":
    unittest.main()
