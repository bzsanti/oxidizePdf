"""Unit tests for edit_metrics.py (literal vectors; no corpus required)."""

import random
import unittest

from edit_metrics import (
    canonical_multiset,
    content_edit_distance,
    edit_distance,
    fold_text,
    git_blob_id,
    normalize,
    normalize_typographic,
    normalized_edit_distance,
    sha1_bytes,
    sha256_bytes,
)


class NormalizeTest(unittest.TestCase):
    def test_whitespace_and_nfc(self):
        self.assertEqual(normalize("  a\t b \n c  "), "a b c")
        self.assertEqual(normalize("e\u0301"), "\u00e9")

    def test_normalize_typographic_literals(self):
        self.assertEqual(normalize_typographic("JOHN\u2019S"), "JOHN'S")
        self.assertEqual(normalize_typographic("AZUL\u2013ATR \u201cx\u201d"), 'AZUL-ATR "x"')
        # case is NOT folded
        self.assertEqual(normalize_typographic("a\u2019A"), "a'A")

    def test_fold_text_default_is_plain_normalize(self):
        self.assertEqual(fold_text("JOHN\u2019S"), normalize("JOHN\u2019S"))
        self.assertEqual(fold_text("JOHN\u2019S", True), "JOHN'S")

    def test_cjk_untouched(self):
        self.assertEqual(normalize("\u56fd\u8d44 \u80cc\u666f"), "\u56fd\u8d44 \u80cc\u666f")


class EditDistanceTest(unittest.TestCase):
    def test_classic_vectors(self):
        self.assertEqual(edit_distance("kitten", "sitting"), 3)
        self.assertEqual(edit_distance("", "abc"), 3)
        self.assertEqual(edit_distance("abc", "abc"), 0)

    def test_normalized_ratio(self):
        self.assertEqual(normalized_edit_distance("a b", "a   b"), 0.0)
        self.assertEqual(normalized_edit_distance("", ""), 0.0)
        self.assertAlmostEqual(normalized_edit_distance("abc", "abd"), 1 / 3)

    def test_bit_parallel_matches_reference_dp(self):
        def reference_dp(a, b):
            previous = list(range(len(b) + 1))
            for i, ca in enumerate(a, 1):
                current = [i]
                for j, cb in enumerate(b, 1):
                    current.append(
                        min(previous[j] + 1, current[j - 1] + 1, previous[j - 1] + (ca != cb))
                    )
                previous = current
            return previous[-1]

        rng = random.Random(42)
        alphabet = "abcde \u00e9\u56fd"
        pairs = [("", ""), ("", "abc"), ("abc", ""), ("kitten", "sitting")]
        for _ in range(120):
            pairs.append(
                (
                    "".join(rng.choice(alphabet) for _ in range(rng.randint(0, 40))),
                    "".join(rng.choice(alphabet) for _ in range(rng.randint(0, 40))),
                )
            )
        for a, b in pairs:
            self.assertEqual(edit_distance(a, b), reference_dp(a, b))


class MultisetTest(unittest.TestCase):
    def test_canonical_multiset_literal(self):
        self.assertEqual(canonical_multiset("beta alpha"), "alpha\nbeta")
        self.assertEqual(canonical_multiset("a a b"), canonical_multiset("b a a"))
        self.assertNotEqual(canonical_multiset("a a b"), canonical_multiset("a b b"))

    def test_content_distance_literal(self):
        # "a b" -> "a c": one token differs, span "a\nc" has 3 chars
        self.assertAlmostEqual(content_edit_distance("a b", "a c"), 1 / 3)

    def test_fold_typography_flag_changes_equivalence(self):
        self.assertGreater(content_edit_distance("JOHN'S", "JOHN\u2019S"), 0.0)
        self.assertEqual(content_edit_distance("JOHN'S", "JOHN\u2019S", True), 0.0)


class HashTest(unittest.TestCase):
    def test_sha256_literals(self):
        self.assertEqual(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        )
        self.assertEqual(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )

    def test_git_blob_literals(self):
        self.assertEqual(git_blob_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391")
        self.assertEqual(sha1_bytes(b"blob 0\0"), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391")


if __name__ == "__main__":
    unittest.main()
