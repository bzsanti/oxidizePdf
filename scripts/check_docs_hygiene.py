#!/usr/bin/env python3
"""Content boundaries for a public repository: docs/reports/README.md.

Checks only files added or modified in the incoming changes, because the tree
already carries historical violations (85 files with local machine paths). That
keeps the gate useful today instead of permanently red, and it still blocks the
next occurrence. The English-only prose rule is deliberately NOT part of the CI
call: it is retroactive and cheap, so the local pre-push hook (.githooks, mode
--english) enforces it before anything reaches GitHub Actions; CI never spends
minutes on text that should never have been pushed.

Usage: check_docs_hygiene.py <base-ref> [--all | --english] [<path> ...]

With explicit paths it checks those, which is what the unit tests use.
--english scans every tracked file for Spanish prose only (hook mode).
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

TEXT_SUFFIXES = {".md", ".txt", ".json", ".jsonl", ".py", ".rs", ".sh", ".toml", ".yml", ".yaml", ".log"}

# English-only policy (2026-12-20): the repository is public and its prose is English.
# A PDF/Unicode library legitimately CITES accented characters and non-Latin scripts as
# encoding examples ("café", "é ñ ü ç", "世界") and stores a maintainer's surname, so a
# bare "any accented character" rule is useless here. Precision rule instead: a line is
# Spanish only on lexical evidence — two distinct Spanish dictionary words, or one Spanish
# word plus an accented lowercase word, or five-or-more Spanish function words. A single
# cited token never triggers it, so product data and author names stay untouched.
ES_STRONG = re.compile(
    r"(?i)\b(está|están|estaba|será|también|tampoco|número|página|páginas|código|códigos|"
    r"versión|versiones|sección|secciones|español|española|línea|líneas|auditoría|cobertura|"
    r"diseño|objetivo|prueba|pruebas|hallazgo|hallazgos|pendiente|pendientes|validación|"
    r"verificación|fichero|ficheros|documento|documentos|resultado|resultados|después|"
    r"además|entonces|porque|mucho|mucha|poco|poca|siempre|nunca|ahora|sistema|completa|"
    r"completo|parcial|dependiendo|permite|utilizan|utiliza|primero|primera|segundo|"
    r"segunda|siguiente|estado|cada|ningún|ninguna|algunos|algunas|manera|forma de)\b"
)
ES_ACCESSIONED = re.compile(r"\b[a-z]*[áéíóúñ][a-z]*\b")
ES_FUNCTION = re.compile(
    r"(?i)\b(el|la|los|las|un|una|unos|unas|de|del|que|con|para|por|se|no|es|son|"
    r"su|sus|y|si|como|cuando|tiene|más|pero|mismo|misma|esta|este|estos|estas)\b"
)
# .rs is scanned only on comment lines: its string literals are product data
# (invoice-detection keywords, Latin-1 sequences, contract identifiers) that stay in their
# source language on purpose. .toml is configuration (author names, keys), not prose, so it
# is exempt. JSON/YAML are data formats and exempt from the language check.
COMMENT_PREFIXES = {".rs": ("//", "/*", "*")}
SPANISH_EXEMPT_SUFFIXES = {".toml", ".json", ".jsonl", ".yml", ".yaml"}
SPANISH_SCAN_SUFFIXES = {".md", ".txt", ".log", ".py", ".sh", ".rs"}


def spanish_prose_lines(path: Path, text: str) -> list[int]:
    """1-based line numbers whose prose is Spanish (empty means English-only)."""
    if path.suffix in SPANISH_EXEMPT_SUFFIXES or path.suffix not in SPANISH_SCAN_SUFFIXES:
        return []
    prefixes = COMMENT_PREFIXES.get(path.suffix)
    hits: list[int] = []
    for number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if prefixes is not None and not stripped.startswith(prefixes):
            continue  # .rs code/data line: Spanish strings are product behavior
        strong = {m.group(0).lower() for m in ES_STRONG.finditer(line)}
        accented = {m.group(0) for m in ES_ACCESSIONED.finditer(line)}
        density = len(ES_FUNCTION.findall(line))
        if (
            len(strong) >= 2
            or (strong and accented)
            or (accented and density >= 2)  # technical Spanish dilutes density below 5
            or (strong and density >= 3)
            or density >= 5
        ):
            hits.append(number)
    return hits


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


def tracked_at(ref: str) -> set[str]:
    result = subprocess.run(
        ["git", "ls-tree", "-r", "--name-only", ref], capture_output=True, text=True
    )
    return set(result.stdout.split()) if result.returncode == 0 else set()


def findings(path: Path, *, scope: str = "content", base_files: set[str] | None = None) -> list[str]:
    """scope="content": changed-file boundary checks (client data, paths, blobs,
    drops, size) — prospective, run in CI. scope="language": full-tree English-only
    prose check — retroactive, run by the local pre-push hook. Keeping them separate
    means the historical debt (950+ pre-gate evidence drops, 14 old machine paths)
    never blocks a push over rules that were deliberately forward-only.

    base_files (content scope): paths present in the comparison ref. A RUN_DROP-shaped
    path that already exists there is a legacy drop being EDITED, not a new drop being
    added — the rule forbids new drops, so legacy edits stay allowed (the English-only
    conversion has to edit such files, among others).
    """
    if scope == "language":
        if path in EXEMPT or not path.exists():
            return []
        try:
            text = path.read_text()
        except (UnicodeDecodeError, OSError):
            return []
        spanish = spanish_prose_lines(path, text)
        if not spanish:
            return []
        shown = ", ".join(str(n) for n in spanish[:5])
        more = f" and {len(spanish) - 5} more" if len(spanish) > 5 else ""
        return [
            f"{path}: {len(spanish)} Spanish prose line(s) ({shown}{more}); this public "
            "repository is English-only (.rs string literals are exempt as product data)"
        ]
    if path in EXEMPT:
        return []
    if RUN_DROP.match(str(path)) and (base_files is None or str(path) not in base_files):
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


def tracked_files() -> list[Path]:
    listed = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return [Path(line) for line in listed.splitlines() if line.strip()]


def main() -> int:
    arguments = sys.argv[1:]
    modes = [a for a in ("--all", "--english") if a in arguments]
    arguments = [a for a in arguments if a not in ("--all", "--english")]
    problems: list[str] = []
    if "--english" in modes:
        # Local pre-push gate: full-tree English-only prose check only, so historical
        # content-boundary debt does not block an unrelated push.
        targets = tracked_files()
        for path in targets:
            problems.extend(findings(path, scope="language"))
        if problems:
            print("English-only violations:")
            for problem in problems:
                print(f"  {problem}")
            return 1
        print(f"english check: {len(targets)} tracked file(s), no Spanish prose")
        return 0
    if len(arguments) > 1 and arguments[1] != "--":
        targets = [Path(a) for a in arguments[1:]]
    elif "--all" in modes:
        targets = tracked_files()
    elif arguments:
        targets = changed_files(arguments[0])
    else:
        print("usage: check_docs_hygiene.py <base-ref> [--all|--english] [path ...]", file=sys.stderr)
        return 2
    base_files = tracked_at(arguments[0]) if arguments else set()
    for path in targets:
        problems.extend(findings(path, base_files=base_files or None))
    if problems:
        print("docs hygiene violations:")
        for problem in problems:
            print(f"  {problem}")
        return 1
    print(f"docs hygiene: {len(targets)} file(s) checked, no violations")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
