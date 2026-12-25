"""Unit tests for t7_gate.py (fixed vectors, no corpus required)."""

import json
import tempfile
import unittest
from pathlib import Path

import t7_gate as gate
import edit_metrics as em
import gate_common as gc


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

    def test_full_clause_credits_all_tokens(self):
        self.assertEqual(gate.clause_covered_tokens("beta gamma delta".split(), self.auto, self.intern), 3)

    def test_short_fragment_not_credited_for_long_clause(self):
        clause = "beta gamma epsilon zeta eta".split()
        self.assertEqual(gate.clause_covered_tokens(clause, self.auto, self.intern), 0)

    def test_two_token_clause_boundary(self):
        # run of 1 credits 0 (clause shorter than MIN but fragment too short)
        self.assertEqual(gate.clause_covered_tokens("beta epsilon".split(), self.auto, self.intern), 0)
        # a 2-token clause fully present credits 2
        self.assertEqual(gate.clause_covered_tokens("gamma delta".split(), self.auto, self.intern), 2)

    def test_short_clause_counts_fully_when_present(self):
        self.assertEqual(gate.clause_covered_tokens("delta".split(), self.auto, self.intern), 1)


class NearestRankTest(unittest.TestCase):
    def test_literals(self):
        values = [float(i) for i in range(10)]  # 0..9
        self.assertEqual(gate.nearest_rank(values, 0.10), 0.0)  # ceil(1)-1
        self.assertEqual(gate.nearest_rank(values, 0.50), 4.0)  # ceil(5)-1
        self.assertEqual(gate.nearest_rank(values, 0.90), 8.0)  # ceil(9)-1
        self.assertIsNone(gate.nearest_rank([], 0.5))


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
        self.assertFalse(metrics["controls"]["skipped"])
        self.assertIn("pages_digest", metrics)

    def test_typographic_folding_closes_quote_gap(self):
        metrics = gate.score_document(
            {"Cat": ["the Club's term here"]}, "the Club's term here", ["the Club’s term here"]
        )
        self.assertEqual(metrics["coverage"], 1.0)

    def test_case_is_not_folded(self):
        # zero credit -> control skipped (never a silent pass claiming fired)
        metrics = gate.score_document(
            {"Cat": ["the Club's term here"]}, "the club's term here", ["the club's term here"]
        )
        self.assertEqual(metrics["coverage"], 0.0)
        self.assertTrue(metrics["controls"]["skipped"])

    def test_zero_coverage_never_aborts(self):
        metrics = gate.score_document({"Cat": ["nothing matches here at all"]}, "x y", ["x y"])
        self.assertEqual(metrics["covered_tokens"], 0)
        self.assertTrue(metrics["controls"]["skipped"])

    def test_empty_extraction_unscored(self):
        metrics = gate.score_document(self.GOLD, self.MASTER, [])
        self.assertFalse(metrics["scoreable"])

    def test_shuffle_control_aborts_on_order_invariant_metric(self):
        # uniform stream: every permutation matches identically -> the gate
        # must refuse to publish contiguity it does not actually measure
        gold = {"Cat": ["a a a a"]}
        with self.assertRaises(ValueError):
            gate.score_document(gold, "a a a a", ["a a a a"])

    def test_per_category_token_recall(self):
        metrics = gate.score_document(self.GOLD, self.MASTER, ["the term shall be ten years"])
        cat = metrics["per_category"]["Term"]
        self.assertEqual(cat["fully_covered_clauses"], 1)
        self.assertEqual(cat["covered_tokens"], cat["gold_tokens"])
        law = metrics["per_category"]["Governing Law"]
        self.assertEqual(law["fully_covered_clauses"], 0)
        self.assertLess(law["covered_tokens"], law["gold_tokens"])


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

    def test_blob_entry_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = b"short txt"
            entries = self._write(root, "CUAD_v1/y.txt", data, "blob", em.git_blob_id(data))
            (root / "manifest.json").write_text(json.dumps(entries))
            self.assertEqual(
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"]), 1
            )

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
            (root / "CUAD_v1").mkdir()
            (root / "manifest.json").write_text(
                json.dumps({"CUAD_v1/gone.pdf": {"sha256": "0" * 64}})
            )
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])

    def test_unpinned_extra_file_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = b"%PDF pinned"
            entries = self._write(root, "CUAD_v1/x.pdf", data, "sha256", em.sha256_bytes(data))
            (root / "CUAD_v1/EVIL.pdf").write_bytes(b"%PDF attacker")
            (root / "manifest.json").write_text(json.dumps(entries))
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])

    def test_absolute_pin_path_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "manifest.json").write_text(
                json.dumps({"/etc/passwd": {"sha256": "0" * 64}})
            )
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["/"])

    def test_traversal_pin_path_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "manifest.json").write_text(
                json.dumps({"CUAD_v1/../../outside": {"sha256": "0" * 64}})
            )
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])

    def test_pin_without_known_key_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            entries = self._write(root, "CUAD_v1/z.pdf", b"d", "md5", "0" * 32)
            (root / "manifest.json").write_text(json.dumps(entries))
            with self.assertRaises(ValueError):
                gate.verify_manifest(root / "manifest.json", root, ["CUAD_v1/"])

    def test_empty_blob_constant(self):
        self.assertEqual(em.git_blob_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391")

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


class RecordTest(unittest.TestCase):
    def test_export_hides_page_text_keeps_lineage(self):
        export = {
            "schema": "x",
            "results": [
                [
                    "doc",
                    {
                        "strict": {"ok": True, "pages": ["secret"], "error": None,
                                   "page_count": 1, "page_errors": []},
                        "recovery": {"ok": True, "pages": ["secret"], "error": None,
                                     "page_count": 1, "page_errors": []},
                    },
                ]
            ],
        }
        slim = gate.export_for_record(export)
        strict = slim["results"][0][1]["strict"]
        self.assertNotIn("pages", strict)
        # literal pin through gate_common (independent of both modules)
        self.assertEqual(
            strict["pages_digest"],
            "3d91b58504a6cc3a159005ee7b16c7ae503ca6ac2a6a3c893837083c236b864a",
        )

    def test_digest_formula_owned_by_gate_common(self):
        self.assertEqual(gc.pages_digest(["secret"]), gate.gc.pages_digest(["secret"]))

    def test_summary_fields(self):
        metrics = {
            "scoreable": True,
            "gold_tokens": 10,
            "covered_tokens": 5,
            "extraction_tokens": 20,
            "reference_shared_tokens": 10,
            "coverage": 0.5,
            "per_category": {
                "A": {"clauses": 2, "fully_covered_clauses": 1, "gold_tokens": 10, "covered_tokens": 5}
            },
            "controls": {"shuffle_coverage": 2, "skipped": False},
        }
        row = {
            "doc": "d",
            "profiles": {
                "strict": {"ok": True, "error": None, "page_errors": [], "metrics": metrics},
                "recovery": {"ok": False, "error": "boom", "page_errors": [], "metrics": None},
            },
        }
        report = {
            "schema": gate.SCHEMA,
            "population": 1,
            "population_breakdown": {"gold_docs": 1, "pdf_docs": 1, "master_docs": 1, "scored": 1},
            "manifest_files_verified": 3,
            "exporter_binary_sha256": "ab" * 32,
            "docs": [row],
        }
        summary = gate.summarize(report)
        strict = summary["strict"]
        self.assertEqual(strict["docs_scored"], 1)
        self.assertEqual(strict["micro_coverage"], 0.5)
        self.assertEqual(strict["controls_skipped"], 0)
        self.assertEqual(strict["coverage_p50"], 0.5)
        self.assertEqual(strict["categories"]["A"]["fully_covered_clauses"], 1)
        self.assertEqual(strict["categories"]["A"]["recall"], 0.5)
        self.assertEqual(summary["recovery"]["docs_unscored"], 1)
        self.assertEqual(summary["exporter_binary_sha256"], "ab" * 32)
        self.assertEqual(summary["percentile_method"], "nearest-rank (ceil(q*n)-1)")


if __name__ == "__main__":
    unittest.main()
