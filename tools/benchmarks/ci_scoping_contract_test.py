"""Static contract for the CI paid-runner scoping.

Asserts the PR-time reductions introduced with the paid-runner slimming
(docs/reports/2026-12-28-ci-slimming-proposal.md) cannot silently drift:
gate cell lists, branch short-circuit order, self-coverage of path filters,
and the invariant per-OS Test matrix. Standard library only, no network,
no cargo. Run: python3 -m unittest tools/benchmarks/ci_scoping_contract_test.py
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github" / "workflows"

REDUCED_CELLS = [
    {"os": "ubuntu-latest", "rust": "stable", "profile": "default"},
    {"os": "ubuntu-latest", "rust": "stable", "profile": "minimal"},
    {"os": "ubuntu-latest", "rust": "stable", "profile": "spi"},
    {"os": "macos-latest", "rust": "stable", "profile": "default"},
]
FULL_EXTRA_CELLS = [
    {"os": "ubuntu-latest", "rust": "1.88", "profile": "default"},
    {"os": "ubuntu-latest", "rust": "1.88", "profile": "minimal"},
    {"os": "ubuntu-latest", "rust": "1.88", "profile": "spi"},
    {"os": "macos-latest", "rust": "stable", "profile": "minimal"},
    {"os": "macos-latest", "rust": "stable", "profile": "spi"},
    {"os": "windows-latest", "rust": "stable", "profile": "default"},
    {"os": "windows-latest", "rust": "stable", "profile": "minimal"},
    {"os": "windows-latest", "rust": "stable", "profile": "spi"},
]

# Every PR-scoped workflow must re-run when CI policy itself changes.
PR_SCOPED_WORKFLOWS = (
    "text-contracts.yml",
    "corpus-tests.yml",
    "omnidocbench-contract.yml",
    "benchmark-gates.yml",
    "interoperability.yml",
    "security-audit.yml",
)


def pull_request_paths(name: str) -> list[str]:
    """Entries of the `paths:` list under the `pull_request:` trigger."""
    lines = (WORKFLOWS / name).read_text(encoding="utf-8").splitlines()
    paths: list[str] = []
    in_pr = False
    in_paths = False
    for line in lines:
        stripped = line.strip()
        if stripped == "pull_request:":
            in_pr = True
            continue
        if in_pr:
            if stripped == "paths:":
                in_paths = True
                continue
            if in_paths and stripped.startswith("- "):
                paths.append(stripped[2:].strip().strip('"'))
                continue
            if in_paths and not stripped.startswith("- "):
                break
            if not in_paths and stripped and not line.startswith("    "):
                break
    return paths


def gate_script() -> str:
    """The run body of the Platform gate's decide step."""
    text = (WORKFLOWS / "text-contracts.yml").read_text(encoding="utf-8")
    start = text.index("id: decide")
    body = text[text.index("run: |", start) + len("run: |") :]
    end = body.index("\n  contracts:")
    return body[:end]


def shell_variable(script: str, name: str) -> str:
    match = re.search(rf"^[ \t]*{name}='(.*?)'[ \t]*$", script, re.MULTILINE)
    assert match, f"{name} literal not found in gate script"
    return match.group(1)


class CiScopingContract(unittest.TestCase):
    def test_reduced_cells_match_the_proposal(self) -> None:
        import json

        self.assertEqual(json.loads(shell_variable(gate_script(), "reduced")), REDUCED_CELLS)

    def test_full_cells_are_reduced_plus_extras(self) -> None:
        import json

        extra = shell_variable(gate_script(), "extra")
        # Concatenation model: full = reduced-without-] + extra
        reduced = shell_variable(gate_script(), "reduced")
        full_json = reduced[:-1] + extra
        self.assertEqual(json.loads(full_json), REDUCED_CELLS + FULL_EXTRA_CELLS)
        self.assertNotIn('$reduced[', gate_script(), "full must not double-open a JSON array")

    def test_branch_order_push_label_paths(self) -> None:
        script = gate_script()
        push = script.index('if [ "$EVENT" != "pull_request" ]')
        label = script.index("'platform:full'")
        files = script.index("pulls/$PR/files")
        self.assertLess(push, label, "protected branches must not depend on labels")
        self.assertLess(label, files, "the opt-in label must win over path classification")
        text = (WORKFLOWS / "text-contracts.yml").read_text(encoding="utf-8")
        self.assertIn(
            "LABELS: ${{ toJSON(github.event.pull_request.labels) }}", text,
            "label read must use the event payload, not a scoped API call",
        )

    def test_contracts_matrix_consumes_the_gate_output(self) -> None:
        text = (WORKFLOWS / "text-contracts.yml").read_text(encoding="utf-8")
        self.assertIn(
            "include: ${{ fromJSON(needs.platform-gate.outputs.cells) }}", text
        )

    def test_full_matrix_is_only_activated_narrowly(self) -> None:
        """Paid cells must require push, the opt-in label, or platform-sensitive
        paths: nothing may widen the full matrix back to every PR."""
        script = gate_script()
        self.assertEqual(
            script.count('echo "cells=$full"'), 3,
            "exactly push / label / sensitive-path branches may request the full matrix",
        )
        self.assertIn('echo "cells=$reduced" >> "$GITHUB_OUTPUT"', script)

    def test_gate_emits_valid_json_for_both_paths(self) -> None:
        """fromJSON() fails the whole matrix build, so both paths must emit
        arrays of exactly the documented length. The workflow's own script is
        executed with the full/reduced echo lines captured, not a re-assembly."""
        text = (WORKFLOWS / "text-contracts.yml").read_text(encoding="utf-8")
        run_body = text[text.index("run: |", text.index("id: decide")):]
        run_body = run_body[: run_body.index("\n  contracts:")]
        lines = [l[10:] for l in run_body.splitlines()[1:]]
        script = "\n".join(lines).replace('>> "$GITHUB_OUTPUT"', ">> $TEST_OUT")
        with tempfile.NamedTemporaryFile("w+") as fh:
            env = {**os.environ, "EVENT": "workflow_dispatch", "TEST_OUT": fh.name}
            subprocess.run(["bash", "-ec", script], env=env, check=True)
            full = fh.read().splitlines()[-1].removeprefix("cells=")
            self.assertEqual(len(json.loads(full)), 12)
        with tempfile.NamedTemporaryFile("w+") as fh:
            env = {
                **os.environ, "EVENT": "pull_request", "TEST_OUT": fh.name,
                "LABELS": "[]", "REPO": "bzsanti/oxidizePdf", "PR": "0",
                "GH_TOKEN": "",  # no network: the files lookup must fail closed
            }
            # Unauthenticated gh fails the files lookup, exercising the reduced path.
            subprocess.run(["bash", "-ec", script], env=env, check=True,
                           stderr=subprocess.DEVNULL)
            reduced = fh.read().splitlines()[-1].removeprefix("cells=")
            self.assertEqual(len(json.loads(reduced)), 4)

    def test_pr_path_filters_cover_ci_policy_changes(self) -> None:
        for name in PR_SCOPED_WORKFLOWS:
            with self.subTest(workflow=name):
                paths = pull_request_paths(name)
                self.assertTrue(paths, f"{name}: missing pull_request paths filter")
                self.assertTrue(
                    any(p in (".github/workflows/**", f".github/workflows/{name}") for p in paths),
                    f"{name}: editing CI policy must re-run CI policy ({paths})",
                )

    def test_performance_generation_pr_scope_is_free_runner_only(self) -> None:
        text = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        self.assertIn(
            "github.event_name == 'pull_request' && fromJSON('[\"ubuntu-latest\"]')", text
        )

    def test_test_matrix_stays_unchanged_per_platform(self) -> None:
        text = (WORKFLOWS / "ci.yml").read_text(encoding="utf-8")
        block = text[text.index("  test:\n") : text.index("    steps:\n")]
        self.assertIn("os: [ubuntu-latest, windows-latest, macos-latest]", block)
        self.assertNotIn("if:", block, "the per-OS Test job must not become conditional")


if __name__ == "__main__":
    unittest.main()
