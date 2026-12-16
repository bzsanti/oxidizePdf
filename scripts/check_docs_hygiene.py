#!/usr/bin/env python3
"""Content boundaries for a public repository: docs/reports/README.md.

Checks only files added or modified in the incoming changes, because the tree
already carries historical violations (85 files with local machine paths). That
keeps the gate useful today instead of permanently red, and it still blocks the
next occurrence.

Usage: check_docs_hygiene.py <base-ref> [<path> ...]

With explicit paths it checks those, which is what the unit tests use.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

MAX_BYTES = 500_000
# Documented categories that must never appear in versioned content. No leading word
# boundary: the leaked inventory wrote identifiers as `240043_Quintas Energy.pdf`, where the
# underscore is a word character, and a `\b` guard let that through.
FORBIDDEN = (
    (
        "client or person identifier",
        re.compile(
            r"(?:quintas energy|componentes y sistemas de control|dni rhm)",
            re.IGNORECASE,
        ),
    ),
    ("local machine path", re.compile(r"/home/[a-z0-9._-]+/")),
    ("credential-shaped value", re.compile(r"(?:ghp|github_pat)_[A-Za-z0-9]{20,}")),
)
# Run-output drops: measured on develop, 221 of 293 entries under docs/reports have no
# reference anywhere outside the directory, while the ones that are load-bearing (oracle
# corpora for tools/text_contracts) belong next to the code that reads them.
RUN_DROP = re.compile(r"^docs/reports/[^/]*(?:evidence|session-close|handoff)[^/]*/")

TEXT_SUFFIXES = {".md", ".txt", ".json", ".jsonl", ".py", ".rs", ".toml", ".yml", ".yaml", ".log"}
# Files that legitimately record the rule and its examples.
# Exact paths only, each justified: the rule document quotes the forbidden shapes, and the
# checker and its contract tests carry them as detection fixtures.
EXEMPT = {
    Path("docs/reports/README.md"),
    Path("scripts/check_docs_hygiene.py"),
    Path("scripts/test_docs_hygiene.py"),
}


def changed_files(base_ref: str) -> list[Path]:
    added = subprocess.run(
        ["git", "diff", "--name-only", "--diff-filter=AM", f"{base_ref}...HEAD"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return [Path(line) for line in added.splitlines() if line.strip()]


def findings(path: Path) -> list[str]:
    if path in EXEMPT:
        return []
    if RUN_DROP.match(str(path)):
        # Applies to every file type: the objection is to the drop itself.
        return [
            f"{path}: run output does not go in docs/reports; publish it on the PR or issue "
            "with the command and sha256, or place oracle data next to its consumer "
            "(tools/, oxidize-pdf-core/tests/fixtures/)"
        ]
    if path.suffix not in TEXT_SUFFIXES:
        return []
    if not path.exists():
        # A mistyped or already-deleted path must not read as a pass.
        return [f"{path}: requested file does not exist"]
    data = path.read_bytes()
    problems: list[str] = []
    if len(data) > MAX_BYTES:
        problems.append(
            f"{path}: {len(data):,} bytes exceeds the {MAX_BYTES:,} byte limit for tracked "
            "artifacts; reference it by command + sha256 instead (docs/reports/README.md)"
        )
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        return problems
    for label, pattern in FORBIDDEN:
        match = pattern.search(text)
        if match:
            line = text[: match.start()].count("\n") + 1
            problems.append(f"{path}:{line}: {label} ({match.group(0)!r})")
    return problems


def main() -> int:
    if len(sys.argv) > 2 and sys.argv[2] != "--":
        targets = [Path(argument) for argument in sys.argv[2:]]
    else:
        targets = changed_files(sys.argv[1])
    problems: list[str] = []
    for path in targets:
        problems.extend(findings(path))
    if problems:
        print("docs hygiene violations:")
        for problem in problems:
            print(f"  {problem}")
        return 1
    print(f"docs hygiene: {len(targets)} changed file(s) checked, no violations")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
