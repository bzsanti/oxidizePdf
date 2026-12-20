#!/usr/bin/env python3
"""Contract tests for check_docs_hygiene.py.

A prose rule that nothing enforces is the reason the client inventory sat in a public
repository for 17 months. These tests exist so the enforcement cannot rot silently: they
prove the checker reports each violation and stays quiet on clean content.
"""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

MODULE = Path(__file__).with_name("check_docs_hygiene.py")
SPEC = importlib.util.spec_from_file_location("check_docs_hygiene", MODULE)
checker = importlib.util.module_from_spec(SPEC)
assert SPEC and SPEC.loader
sys.modules[SPEC.name] = checker
SPEC.loader.exec_module(checker)


class FindingsTest(unittest.TestCase):
    def check(self, name: str, content: bytes, scope: str = "content", base=None) -> list[str]:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / name
            path.write_bytes(content)
            return checker.findings(path, scope=scope, base_files=base)

    def spanish(self, name: str, content: bytes) -> list[str]:
        return self.check(name, content, scope="language")

    def test_clean_document_passes(self):
        text = b"# Bounded decoding\n\nAdds CCITT Group 4 support (#882).\n"
        self.assertEqual(self.check("note.md", text), [])

    def test_client_identifier_is_reported(self):
        problems = self.check("report.md", b"Analyzed 240043_Quintas Energy.pdf (113578 bytes)\n")
        self.assertEqual(len(problems), 1)
        self.assertIn("client or person identifier", problems[0])

    def test_personal_document_name_is_reported(self):
        self.assertTrue(self.check("report.md", b"### 50. DNI RHM.pdf\n"))

    def test_local_machine_path_is_reported(self):
        problems = self.check("evidence.txt", b"cargo audit ran in /home/example/user/repo\n")
        self.assertEqual(len(problems), 1)
        self.assertIn("local machine path", problems[0])

    def test_token_shaped_value_is_reported(self):
        self.assertTrue(self.check("notes.md", b"auth: ghp_" + b"A" * 36 + b"\n"))

    def test_oversized_tracked_blob_is_reported(self):
        content = b"x" * (checker.MAX_BYTES + 1)
        problems = self.check("pages.jsonl", content)
        self.assertTrue(any("exceeds the" in problem for problem in problems))

    def test_binary_file_is_not_scanned_for_text(self):
        # A large binary under test is a packaging question, not a prose leak.
        self.assertEqual(self.check("input.pdf", b"%PDF-1.7\n" + b"\x00" * 100), [])

    def test_underscore_prefixed_identifier_is_still_caught(self):
        # The leaked inventory used exactly this shape: a numeric prefix joined by an
        # underscore, which defeats a \b guard.
        problems = self.check("report.md", b"### 13. 240043_Quintas Energy.pdf\n")
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("client or person identifier", problems[0])

    def test_missing_file_is_reported_not_skipped(self):
        problems = checker.findings(Path("docs/reports/file-that-was-never-added.md"))
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("does not exist", problems[0])

    def test_rule_documents_are_exempt_and_others_are_not(self):
        self.assertIn(Path("docs/reports/README.md"), checker.EXEMPT)
        self.assertIn(Path("scripts/check_docs_hygiene.py"), checker.EXEMPT)
        self.assertNotIn(Path("docs/reports/2026-01-01-other/README.md"), checker.EXEMPT)


    def test_new_run_drop_is_refused(self):
        # The objection is to the directory, not to the file type: a .json, .log or .md
        # inside a new evidence drop is equally regenerable.
        problems = checker.findings(Path("docs/reports/2026-12-17-issue-999-evidence/run.json"))
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("run output does not go in docs/reports", problems[0])
        # Binary and text drops are both refused before any suffix filter applies.
        self.assertTrue(checker.findings(Path("docs/reports/x-session-close-evidence/a.bin")))

    def test_existing_paths_are_not_retroactively_blocked(self):
        # The rule is prospective: tracked history was explicitly left alone.
        self.assertFalse(
            checker.RUN_DROP.match("docs/reports/2026-10-26-issue-822-evidence/summary.json")
            is None
        )
        self.assertFalse(checker.RUN_DROP.match("docs/reports/2026-12-16-issue-642-security-review.md"))

    def test_spanish_prose_in_markdown_is_reported(self):
        problems = self.spanish("plan.md", "# Plan TDD — decodificación completa\n".encode())
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("Spanish prose", problems[0])

    def test_english_prose_passes(self):
        text = b"## Findings\n\nThe band join widens a one-sided overlap test.\n"
        self.assertEqual(self.spanish("review.md", text), [])

    def test_spanish_comment_in_rust_is_reported(self):
        text = "/// Ensambla una página con un Form XObject.\n".encode()
        problems = self.spanish("widget.rs", text)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("Spanish prose", problems[0])

    def test_spanish_string_literal_in_rust_is_data_not_violation(self):
        # Invoice-detection keywords and Latin-1 tables are product data: they stay.
        text = (
            'let needles = ["número", "total"]; // invoice keywords\n'
            'let latin1 = "¡¢£¤¥¦§¨©ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅ";\n'
        ).encode()
        self.assertEqual(self.spanish("patterns.rs", text), [])

    def test_single_cited_token_is_not_spanish_prose(self):
        # A Unicode/encoding library cites accented strings as examples; one token,
        # no second signal, must never fire the precision rule.
        self.assertEqual(self.spanish("note.md", "handles café and 世界 and é ñ ü ç\n".encode()), [])

    def test_technical_spanish_below_density_fires_on_accent_plus_function(self):
        # Real Spanish whose code-token clutter keeps function-word density under 5:
        # the accented word plus two function words must still be enough (2026-12-20
        # audit found ~200 such lines slipping past the original rule).
        self.assertTrue(self.spanish("audit.md", "JPX y la semántica DCT no pertenecen a #882\n".encode()))

    def test_english_line_with_two_function_collisions_stays_clean(self):
        # English prose never pairs an accented lowercase word with Spanish function
        # words; "de Plan" style proper nouns alone (density 1) must not fire.
        self.assertEqual(self.spanish("note.md", "see the de Plan reference in van Dijk 2020\n".encode()), [])

    def test_author_name_in_toml_is_exempt(self):
        # .toml is configuration (surnames, keys): not a language target.
        self.assertEqual(self.spanish("Cargo.toml", 'authors = ["Santiago Fernández Muñoz"]\n'.encode()), [])

    def test_spanish_in_python_and_shell_comments_and_strings_is_reported(self):
        # Dev-tool scripts speak to their maintainer: prose lives there, no data excuse.
        self.assertTrue(self.spanish("tool.py", 'print("Estado: pendiente")\n'.encode()))
        self.assertTrue(self.spanish("run.sh", "# actualizar la versión\n".encode()))

    def test_json_and_yaml_are_data_formats_exempt_from_language_scan(self):
        text = '{"contract": "Acentos y mezcla de scripts"}\n'.encode()
        self.assertEqual(self.spanish("coverage.json", text), [])

    def test_check_tool_is_exempt_because_it_carries_the_fixtures(self):
        self.assertIn(Path("scripts/check_docs_hygiene.py"), checker.EXEMPT)
        self.assertIn(Path("scripts/test_docs_hygiene.py"), checker.EXEMPT)

    def test_run_drop_is_flagged_when_new(self):
        # A drop that does not exist at the base ref is a NEW drop: prospective rule fires.
        path = Path("docs/reports/2026-12-20-issue-999-evidence/run.jsonl")
        problems = checker.findings(path, base_files=frozenset())
        self.assertTrue(any("run output does not go" in p for p in problems), problems)

    def test_editing_a_legacy_run_drop_is_allowed(self):
        # The English-only conversion edits files inside pre-gate evidence directories;
        # the drop rule forbids NEW drops, not touch-ups of grandfathered ones.
        path = Path("docs/reports/2026-10-26-issue-822-evidence/unicode/validate_unicode.py")
        if not path.exists():
            self.skipTest("historical evidence directory absent")
        problems = checker.findings(path, base_files=frozenset({str(path)}))
        self.assertEqual([p for p in problems if "run output" in p], [])


if __name__ == "__main__":
    unittest.main()
