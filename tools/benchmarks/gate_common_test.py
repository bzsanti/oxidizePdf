"""Unit tests for gate_common.py (literal vectors + fake-binary probes)."""

import json
import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path

from gate_common import PROFILE_KEYS, env_binary, pages_digest, run_exporter


class ProfileKeysTest(unittest.TestCase):
    def test_profile_order(self):
        self.assertEqual(PROFILE_KEYS, ("strict", "recovery"))


class PagesDigestTest(unittest.TestCase):
    def test_literal_pin(self):
        self.assertEqual(
            pages_digest(["secret"]),
            "3d91b58504a6cc3a159005ee7b16c7ae503ca6ac2a6a3c893837083c236b864a",
        )

    def test_order_sensitive(self):
        self.assertNotEqual(pages_digest(["a", "b"]), pages_digest(["b", "a"]))


class EnvBinaryTest(unittest.TestCase):
    def test_no_override_and_no_build_returns_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            old = os.environ.get("FAKE_EXPORT_BIN")
            os.environ.pop("FAKE_EXPORT_BIN", None)
            try:
                self.assertIsNone(env_binary(Path(tmp), "nope", "FAKE_EXPORT_BIN"))
            finally:
                if old is not None:
                    os.environ["FAKE_EXPORT_BIN"] = old

    def test_override_must_exist(self):
        old = os.environ.get("FAKE_EXPORT_BIN")
        os.environ["FAKE_EXPORT_BIN"] = "/nonexistent/path/too"
        try:
            with self.assertRaises(ValueError):
                env_binary(Path("/nonexistent"), "too", "FAKE_EXPORT_BIN")
        finally:
            if old is None:
                os.environ.pop("FAKE_EXPORT_BIN", None)
            else:
                os.environ["FAKE_EXPORT_BIN"] = old


FAKE_EXPORTER = """#!/usr/bin/env python3
import json, sys
jobs_path, out_path = sys.argv[1], sys.argv[2]
jobs = json.load(open(jobs_path))
export = {{"schema": {schema!r}, "results": [[j["name"], {{"strict": {{"ok": True, "error": None, "page_count": 1, "page_errors": [], "pages": ["hello"]}}, "recovery": {{"ok": True, "error": None, "page_count": 1, "page_errors": [], "pages": ["hello"]}}}}] for j in jobs]}}
open(out_path, "w").write(json.dumps(export))
"""


class RunExporterTest(unittest.TestCase):
    def _fake_binary(self, root: Path, schema: str) -> Path:
        path = root / "fake_export"
        path.write_text(FAKE_EXPORTER.format(schema=schema))
        path.chmod(path.stat().st_mode | stat.S_IEXEC)
        return path

    def test_happy_path_cleans_work_dir(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = self._fake_binary(root, "test-export/v1")
            work = root / "out/_work"
            env = {"FAKE_EXPORT_BIN": str(binary)}
            old = {k: os.environ.get(k) for k in env}
            os.environ.update(env)
            try:
                export, digest = run_exporter(
                    root,
                    [{"name": "a", "path": "irrelevant"}],
                    work,
                    binary_name="fake_export",
                    env_var="FAKE_EXPORT_BIN",
                    expected_schema="test-export/v1",
                )
            finally:
                for k, v in old.items():
                    os.environ.pop(k, None) if v is None else os.environ.update({k: v})
            self.assertEqual(export["schema"], "test-export/v1")
            self.assertEqual(len(digest), 64)
            self.assertFalse(work.exists())  # rmtree happened even on success

    def test_schema_mismatch_aborts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = self._fake_binary(root, "other/v9")
            env = {"FAKE_EXPORT_BIN": str(binary)}
            old = os.environ.get("FAKE_EXPORT_BIN")
            os.environ["FAKE_EXPORT_BIN"] = str(binary)
            try:
                with self.assertRaises(ValueError):
                    run_exporter(
                        root, [{"name": "a", "path": "x"}], root / "w",
                        binary_name="fake_export", env_var="FAKE_EXPORT_BIN",
                        expected_schema="test-export/v1",
                    )
            finally:
                os.environ.pop("FAKE_EXPORT_BIN", None) if old is None else os.environ.update({"FAKE_EXPORT_BIN": old})
            self.assertFalse((root / "w").exists())  # cleanup on abort too


if __name__ == "__main__":
    unittest.main()
