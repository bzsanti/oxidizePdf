"""Shared plumbing for the benchmark gates (#947/#948 lineage).

One responsibility each: binary discovery, the exporter subprocess handshake
(schema assertion + provenance), the page-lineage digest, and the profile
names graded by every gate. Corpus-specific policy (metrics, seals, record
shapes) belongs to the individual gates, not here.

Standard library only.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path

from edit_metrics import sha256_bytes, sha256_file

# The two ParseOptions profiles every benchmark gate grades (issue #948).
PROFILE_KEYS = ("strict", "recovery")

# Single build-preference order for every gate: a release build grades the
# same product state regardless of which gate runs (QR finding: the two
# gates once probed target/ in opposite orders).
PROFILE_ORDER = ("release", "debug")


def env_binary(repo_root: Path, binary_name: str, env_var: str):
    """Locate the exporter binary: explicit override (must exist), then
    PROFILE_ORDER, then None to trigger the cargo fallback."""
    override = os.environ.get(env_var)
    if override:
        path = Path(override)
        if not path.is_file():
            raise ValueError(f"{env_var} points at {path}, which is not a file")
        return path
    for profile in PROFILE_ORDER:
        candidate = repo_root / "target" / profile / "examples" / binary_name
        if candidate.is_file():
            return candidate
    return None


def pages_digest(pages: list[str]) -> str:
    """Compact integrity value for a document's page texts (rule 1: records
    never store corpus text). Formula, in order:
    sha256_hex = SHA256(page_utf8) per page, joined WITHOUT separators, then
    SHA256 over that ASCII hex string's UTF-8 bytes.
    Pin: pages_digest(["secret"]) ==
         3d91b58504a6cc3a159005ee7b16c7ae503ca6ac2a6a3c893837083c236b864a
    """
    return sha256_bytes("".join(sha256_bytes(p.encode()) for p in pages).encode())


def run_exporter(
    repo_root: Path,
    jobs: list[dict],
    work_dir: Path,
    *,
    binary_name: str,
    env_var: str,
    expected_schema: str,
) -> tuple:
    """Run the committed exporter example over `jobs` and return
    (export, binary_sha256). The full-text export.json (with page texts) is
    deleted before returning, so a later abort cannot leak it into the
    record directory. The schema envelope is asserted: a stale or foreign
    binary is refused instead of silently consumed.

    binary_sha256 is the provenance value of the exact executable used
    (None only when the binary cannot be located after cargo build)."""
    work_dir.mkdir(parents=True, exist_ok=True)
    jobs_path = work_dir / "jobs.json"
    out_path = work_dir / "export.json"
    jobs_path.write_text(json.dumps(jobs))
    binary = env_binary(repo_root, binary_name, env_var)
    try:
        command = (
            [str(binary), str(jobs_path), str(out_path)]
            if binary
            else [
                "cargo", "run", "--release", "-q", "-p", "oxidize-pdf",
                "--example", binary_name, "--", str(jobs_path), str(out_path),
            ]
        )
        subprocess.run(command, check=True, cwd=repo_root)
        export = json.loads(out_path.read_text())
        if export.get("schema") != expected_schema:
            raise ValueError(
                f"exporter schema mismatch: got {export.get('schema')!r}, "
                f"expected {expected_schema!r} (stale binary?)"
            )
        used = binary
        if used is None:
            for profile in PROFILE_ORDER:
                candidate = repo_root / "target" / profile / "examples" / binary_name
                if candidate.is_file():
                    used = candidate
                    break
        digest = sha256_file(used) if used is not None else None
        return export, digest
    finally:
        out_path.unlink(missing_ok=True)
        jobs_path.unlink(missing_ok=True)
        shutil.rmtree(work_dir, ignore_errors=True)
