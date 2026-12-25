"""Unit tests for t7_gate.py (fixed vectors, no corpus required)."""

import json
import tempfile
import unittest
from pathlib import Path

import t7_gate as gate
import edit_metrics as em


class SuffixAutomatonTest(unittest.TestCase):
    def _build(self, tokens):
        return gate.build_automaton(tokens)

    def test_exact_and_partial_matches(self):
        auto, intern = self._build("the quick brown fox jumps".split())
        self.assertEqual(gate.longest_clause_run("brown fox jumps".split(), auto, intern), 3)
        self.assertEqual(gate.longest_clause_run("quick brown".split(), auto, intern), 2)
        self.assertEqual(gate.longest_clause_run("cat dog".split(), auto, intern), 0)

    def test_unseen_tokens_never_match(self):
        auto, intern = self._build(["a", "b", "c"])
        self.assertEqual(gate.longest_clause_run(["x", "y"], auto, intern), 0)
        self.assertEqual(gate.longest_clause_run(["a", "z", "b"], auto, intern), 1)

    def test_repetitions(self):
        auto, intern = self._build(["a", "b", "a", "b", "a"])
        self.assertEqual(gate.longest_clause_run(["b", "a", "b", "a"], auto, intern), 4)


class ClauseCoverageTest(unittest.TestCase):
    def setUp(self):
        self.auto, self.intern = gate.build_automaton("alpha beta gamma delta".split())

    def test_typographic_folding_closes_quote_gap(self):
        # gold (ASCII) vs extraction (PDF curly glyph) must score full coverage
        metrics = gate.score_document(
            {"Cat": ["the Club's term here"]}, "the Club's term here", ["the Club’s term here"]
        )
        self.assertEqual(metrics["coverage"], 1.0)

    def test_case_is_not_folded(self):
        metrics = gate.score_document(
            {"Cat": ["the Club's term here"]}, "the club's term here", ["the club's term here"]
        )
        self.assertEqual(metrics["coverage"], 0.0)

    def test_full_clause_credits_all_tokens(self):
        self.assertEqual(gate.clause_covered_tokens("beta gamma delta".split(), self.auto, self.intern), 3)

    def test_short_fragment_not_credited_for_long_clause(self):
        # clause of 5 tokens with only 2 consecutive present -> no credit
        clause = "beta gamma epsilon zeta eta".split()
        self.assertEqual(gate.clause_covered_tokens(clause, self.auto, self.intern), 0)

    def test_short_clause_counts_fully_when_present(self):
        self.assertEqual(gate.clause_covered_tokens("delta".split(), self.auto, self.intern), 1)


class ScoreDocumentTest(unittest.TestCase):
    GOLD = {
        "Governing Law": ["this agreement is governed by the laws of Illinois"],
        "Term": ["the term shall be ten years"],
    }
    MASTER = "some intro text " + " ".join(
        c for clauses in GOLD.values() for c in clauses
    ) + " and more text"

    def test_perfect_extraction_scores_full_coverage(self):
        pages = [
            "some intro text",
            "this agreement is governed by the laws of Illinois",
            "the term shall be ten years and more text",
        ]
        metrics = gate.score_document(self.GOLD, self.MASTER, pages)
        self.assertTrue(metrics["scoreable"])
        self.assertEqual(metrics["coverage"], 1.0)
        self.assertGreater(metrics["precision_proxy"], 0.9)
        self.assertGreater(metrics["f1"], 0.95)
        self.assertIn("shuffle_coverage", metrics["controls"])

    def test_missing_clause_reduces_coverage(self):
        pages = ["this agreement is governed by the laws of Illinois"]
        metrics = gate.score_document(self.GOLD, self.MASTER, pages)
        self.assertLess(metrics["coverage"], 1.0)
        self.assertGreater(metrics["coverage"], 0.4)  # the other clause fully covered

    def test_empty_extraction_unscored(self):
        metrics = gate.score_document(self.GOLD, self.MASTER, [])
        self.assertFalse(metrics["scoreable"])

    def test_shuffle_control_aborts_on_order_invariant_metric(self):
        # uniform token stream: any permutation matches everything -> control
        # must abort because contiguity is not being measured
        gold = {"Cat": ["a a a a"]}
        with self.assertRaises(ValueError):
            gate.score_document(gold, "a a a a", ["a a a a"])


class ManifestTest(unittest.TestCase):
    def _write(self, root, rel, data, digest_key, digest):
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return {rel: {digest_key: digest}}

    def test_sha256_entry_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = b"%PDF contract"
            entries = self._write(root, "CUAD_v1/x.pdf", data, "sha256", em.sha256_bytes(data))
            (root / "manifest.json").write_text(json.dumps(entries))
            self.assertEqual(
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"]), 1
            )

    def test_blob_key_entry_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = b"short txt"
            entries = self._write(root, "CUAD_v1/y.txt", data, "blob", em.git_blob_id(data))
            (root / "manifest.json").write_text(json.dumps(entries))
            self.assertEqual(
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"]), 1
            )

    def test_pin_without_known_key_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            entries = self._write(root, "CUAD_v1/z.pdf", b"d", "md5", "0" * 32)
            (root / "manifest.json").write_text(json.dumps(entries))
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])

    def test_load_gold_paragraphs_list_layout(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            payload = {
                "version": "test",
                "data": [
                    {
                        "paragraphs": [
                            {
                                "qas": [
                                    {
                                        "id": "DOCX_1__Governing Law",
                                        "answers": [{"text": "laws of Illinois", "answer_start": 5}],
                                    },
                                    {"id": "DOCX_1__Term", "answers": []},
                                ]
                            }
                        ]
                    }
                ],
            }
            (root / "CUAD_v1").mkdir()
            (root / "CUAD_v1/CUAD_v1.json").write_text(json.dumps(payload))
            gold = gate.load_gold(root)
            self.assertEqual(gold, {"DOCX_1": {"Governing Law": ["laws of Illinois"]}})

    def test_wrapped_manifest_files_key(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = b"%PDF contract"
            entries = self._write(root, "CUAD_v1/x.pdf", data, "sha256", em.sha256_bytes(data))
            (root / "manifest.json").write_text(
                json.dumps({"schema": "x", "repo": "r", "files": entries})
            )
            self.assertEqual(
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"]), 1
            )

    def test_empty_blob_constant(self):
        self.assertEqual(em.git_blob_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391")

    def test_tamper_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            entries = self._write(root, "CUAD_v1/x.pdf", b"other", "sha256", em.sha256_bytes(b"typed"))
            (root / "manifest.json").write_text(json.dumps(entries))
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])

    def test_missing_file_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "manifest.json").write_text(
                json.dumps({"CUAD_v1/gone.pdf": {"sha256": "0" * 64}})
            )
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])


class RecordTest(unittest.TestCase):
    def test_export_hides_page_text(self):
        export = {
            "schema": "x",
            "results": [["doc", {"strict": {"ok": True, "pages": ["secret"], "error": None}}]],
        }
        slim = gate.export_for_record(export)
        strict = slim["results"][0][1]["strict"]
        self.assertNotIn("pages", strict)
        self.assertEqual(strict["pages_digest"], gate.pages_digest(["secret"]))

    def test_summary_micros(self):
        row = {
            "doc": "d",
            "has_txt": True,
            "profiles": {
                "strict": {
                    "ok": True,
                    "error": None,
                    "metrics": {
                        "scoreable": True,
                        "gold_tokens": 10,
                        "covered_tokens": 5,
                        "extraction_tokens": 20,
                        "reference_shared_tokens": 10,
                        "per_category": {"A": {"covered_clauses": 1, "clauses": 2}},
                    },
                },
                "recovery": {"ok": False, "error": "boom", "metrics": None},
            },
        }
        report = {"schema": gate.SCHEMA, "population": 1, "manifest_files_verified": 3, "docs": [row]}
        summary = gate.summarize(report)
        strict = summary["strict"]
        self.assertEqual(strict["docs_scored"], 1)
        self.assertEqual(strict["micro_coverage"], 0.5)
        self.assertEqual(strict["micro_precision_proxy"], 0.5)
        self.assertEqual(strict["categories"]["A"]["covered_clauses"], 1)
        self.assertEqual(summary["recovery"]["docs_scored"], 0)
        self.assertEqual(summary["recovery"]["docs_unscored"], 1)


if __name__ == "__main__":
    unittest.main()
