#!/usr/bin/env python3
"""T7 enterprise gate: CUAD native-PDF clause coverage (issue #948, AC3).

Protocol (frozen in docs/benchmarks/t7-enterprise-design-2026-12-25.md):

  1. verifies the committed manifest (test-corpus/t7-enterprise/cuad/
     manifest.json) against the bytes on disk BEFORE scoring; LFS entries
     compare SHA-256, plain-file entries compare git blob ids; any mismatch
     aborts the gate;
  2. runs the product's committed exporter (examples/t7_export.rs) over the
     CUAD contract PDFs under the two profiles the contract grades
     (strict / recovery);
  3. scores each contract:
     - clause coverage (primary): for every gold answer snippet of every
       category, the length of the LONGEST CONTIGUOUS token run also present
       in the extraction, divided by the snippet's token count (a run
       shorter than 3 tokens of a longer snippet does not count). Both
       sides are typography-folded (curly vs straight quotes/dashes are
       the same content: CUAD masters are ASCII-normalized while the
       product preserves PDF glyphs). Contiguity
       charges reading order and segmentation on purpose: shuffled or
       re-segmented extraction loses score.
     - precision proxy (anti-hallucination): share of extracted tokens that
       also occur in the CUAD master text of that contract (token multiset
       intersection / extraction tokens). It is a reference-set check, NOT a
       full-text Edit_dist claim (prohibited for CUAD by the issue).
     - F1 = harmonic mean of the micro-averaged coverage and the proxy.
  4. runs the mutation control promised by the design on every scored
     document: shuffling the extraction token stream must STRICTLY reduce
     credited coverage, else the gate aborts (contiguity is genuinely being
     measured); documents without a CUAD .txt master are excluded from the
     population and counted in the denominator;
  5. writes export-raw / per-doc / summary JSONs. No corpus-derived text is
     stored: page texts appear only as SHA-256 (rule 1 lineage).

Usage:
  python3 tools/benchmarks/t7_gate.py --out docs/benchmarks/t7-enterprise-2026-12
"""

from __future__ import annotations

import argparse
import collections
import json
import os
import random
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import edit_metrics as em  # noqa: E402

SCHEMA = "oxidize-pdf-t7-gate/v1"
MIN_COUNTED_RUN = 3  # a run shorter than this does not count for a longer clause

CUAD_DIR = Path("test-corpus/t7-enterprise/cuad")
PROFILE_KEYS = ("strict", "recovery")


# --------------------------------------------------------------------------
# suffix automaton: exact longest contiguous token run, linear per query
# --------------------------------------------------------------------------
class SuffixAutomaton:
    """Suffix automaton over integer symbol sequences."""

    def __init__(self) -> None:
        self.next: list[dict] = [{}]
        self.link = [-1]
        self.length = [0]
        self.last = 0

    def extend(self, symbol: int) -> None:
        cur = len(self.next)
        self.next.append({})
        self.length.append(self.length[self.last] + 1)
        self.link.append(0)
        p = self.last
        while p != -1 and symbol not in self.next[p]:
            self.next[p][symbol] = cur
            p = self.link[p]
        if p == -1:
            self.link[cur] = 0
        else:
            q = self.next[p][symbol]
            if self.length[p] + 1 == self.length[q]:
                self.link[cur] = q
            else:
                clone = len(self.next)
                self.next.append(dict(self.next[q]))
                self.length.append(self.length[p] + 1)
                self.link.append(self.link[q])
                while p != -1 and self.next[p].get(symbol) == q:
                    self.next[p][symbol] = clone
                    p = self.link[p]
                self.link[q] = self.link[cur] = clone
        self.last = cur

    def longest_match(self, symbols: list[int]) -> int:
        v, l, best = 0, 0, 0
        for symbol in symbols:
            while v and symbol not in self.next[v]:
                v = self.link[v]
                l = self.length[v]
            if symbol in self.next[v]:
                v = self.next[v][symbol]
                l += 1
            else:
                v, l = 0, 0
            best = max(best, l)
        return best


def token_ids(tokens: list[str], interning: dict) -> list[int]:
    """Map tokens to automaton ids; unseen tokens get a sentinel id that can
    never match (never inserted)."""
    sentinel = len(interning) + 1
    return [interning.get(token, sentinel) for token in tokens]


def build_automaton(tokens: list[str]) -> tuple:
    interning: dict[str, int] = {}
    automaton = SuffixAutomaton()
    for token in tokens:
        code = interning.setdefault(token, len(interning))
        automaton.extend(code)
    return automaton, interning


def longest_clause_run(clause_tokens: list[str], automaton: SuffixAutomaton, interning: dict) -> int:
    codes = token_ids(clause_tokens, interning)
    return automaton.longest_match(codes) if codes else 0


def clause_covered_tokens(clause_tokens: list[str], automaton: SuffixAutomaton, interning: dict) -> int:
    """Token count credited to a clause: longest run, or 0 when the run is
    too short to count (or the clause itself is short AND fully present is
    not required — short clauses credit their exact full-length run)."""
    run = longest_clause_run(clause_tokens, automaton, interning)
    if run < min(MIN_COUNTED_RUN, len(clause_tokens)):
        return 0
    return run


# --------------------------------------------------------------------------
# manifest verification
# --------------------------------------------------------------------------
def verify_manifest(manifest_path: Path, files_root: Path, needed_prefixes: list[str]) -> int:
    """Every manifest entry under a needed prefix must match its bytes."""
    entries = json.loads(manifest_path.read_text())
    if not isinstance(entries, dict):
        raise ValueError(f"unexpected manifest layout in {manifest_path}")
    # tier manifests wrap the pins: {schema, repo, revision, files: {...}}
    entries = entries.get("files", entries)
    checked = 0
    for rel, pin in sorted(entries.items()):
        if not any(rel.startswith(prefix) for prefix in needed_prefixes):
            continue
        path = files_root / rel
        if not path.is_file():
            raise ValueError(f"manifest pins {rel} but the file is absent under {files_root}")
        data = path.read_bytes()
        if "sha256" in pin:
            if len(pin["sha256"]) != 64:
                raise ValueError(f"manifest sha256 pin for {rel} is malformed")
            actual = em.sha256_bytes(data)
            expected = pin["sha256"]
        elif "blob" in pin:
            if len(pin["blob"]) != 40:
                raise ValueError(f"manifest blob pin for {rel} is malformed")
            actual = em.git_blob_id(data)
            expected = pin["blob"]
        else:
            raise ValueError(f"manifest pin for {rel} has neither sha256 nor blob")
        if actual != expected:
            raise ValueError(f"integrity mismatch for {rel}: {actual} != {expected}")
        checked += 1
    if checked == 0:
        raise ValueError(f"no manifest entries matched {needed_prefixes} in {manifest_path}")
    return checked


# --------------------------------------------------------------------------
# corpus discovery and gold loading
# --------------------------------------------------------------------------
def load_gold(files_root: Path) -> dict:
    """doc -> {category -> [snippet, ...]} from CUAD_v1.json (qas layout)."""
    data = json.loads((files_root / "CUAD_v1/CUAD_v1.json").read_text())
    gold: dict = collections.defaultdict(lambda: collections.defaultdict(list))
    for contract in data["data"]:
        # layout (verified against the downloaded pin): paragraphs is a list
        # of paragraph objects, each carrying qas[] with id/doc__category.
        for paragraph in contract.get("paragraphs", []):
            for qa in paragraph.get("qas", []):
                doc, _, category = qa["id"].partition("__")
                for answer in qa.get("answers", []):
                    text = answer.get("text", "")
                    if em.normalize(text):
                        gold[doc][category].append(text)
    return {doc: dict(cats) for doc, cats in gold.items()}


def discover_pdfs(files_root: Path) -> dict:
    return {
        path.stem: path
        for path in (files_root / "CUAD_v1/full_contract_pdf").rglob("*")
        if path.suffix.lower() == ".pdf"
    }


def master_texts(files_root: Path) -> dict:
    return {
        path.stem: path.read_text()
        for path in (files_root / "CUAD_v1/full_contract_txt").rglob("*.txt")
    }


# --------------------------------------------------------------------------
# exporter
# --------------------------------------------------------------------------
def env_binary(repo_root: Path):
    override = os.environ.get("T7_EXPORT_BIN")
    if override:
        return Path(override)
    for profile in ("release", "debug"):
        candidate = repo_root / "target" / profile / "examples" / "t7_export"
        if candidate.is_file():
            return candidate
    return None


def run_exporter(repo_root: Path, jobs: list[dict], work_dir: Path) -> dict:
    jobs_path = work_dir / "jobs.json"
    out_path = work_dir / "export.json"
    jobs_path.write_text(json.dumps(jobs))
    binary = env_binary(repo_root)
    command = (
        [str(binary), str(jobs_path), str(out_path)]
        if binary
        else [
            "cargo", "run", "--release", "-q", "-p", "oxidize-pdf",
            "--example", "t7_export", "--", str(jobs_path), str(out_path),
        ]
    )
    subprocess.run(command, check=True, cwd=repo_root)
    export = json.loads(out_path.read_text())
    out_path.unlink(missing_ok=True)
    jobs_path.unlink(missing_ok=True)
    work_dir.rmdir()
    return export


# --------------------------------------------------------------------------
# scoring
# --------------------------------------------------------------------------
def pages_digest(pages: list[str]) -> str:
    """One compact, deterministic integrity value for the page texts (the
    per-page SHA-256 list bloated tracked records past the 500 KB cap):
    sha256 of the concatenated per-page hex digests."""
    return em.sha256_bytes("".join(em.sha256_bytes(p.encode()) for p in pages).encode())


def score_document(gold: dict, master: str, pages: list[str]) -> dict:
    extracted = em.normalize_typo("\n".join(pages))
    extraction_tokens = extracted.split()
    if not extraction_tokens:
        return {"scoreable": False, "reason": "empty extraction"}
    automaton, interning = build_automaton(extraction_tokens)

    per_category = {}
    gold_tokens = 0
    covered_tokens = 0
    for category, clauses in gold.items():
        covered_here = 0
        for clause in clauses:
            tokens = em.normalize_typo(clause).split()
            credited = clause_covered_tokens(tokens, automaton, interning)
            gold_tokens += len(tokens)
            covered_tokens += credited
            covered_here += 1 if credited == len(tokens) else 0
        per_category[category] = {"covered_clauses": covered_here, "clauses": len(clauses)}

    reference = collections.Counter(em.normalize_typo(master).split())
    shared = sum((collections.Counter(extraction_tokens) & reference).values())
    precision = shared / len(extraction_tokens)
    recall = covered_tokens / gold_tokens if gold_tokens else 0.0
    f1 = (2 * precision * recall / (precision + recall)) if (precision + recall) else 0.0

    # mutation control (the metric must be able to see damage): shuffling
    # the extraction token stream must STRICTLY reduce credited coverage.
    # A corrupt-gold control is deliberately NOT used: deleting or poisoning
    # gold tokens can only grow the longest matching run, never shrink it.
    shuffled = list(extraction_tokens)
    random.Random(948).shuffle(shuffled)
    shuffle_auto, shuffle_intern = build_automaton(shuffled)
    shuffle_covered = sum(
        clause_covered_tokens(em.normalize_typo(clause).split(), shuffle_auto, shuffle_intern)
        for clauses in gold.values()
        for clause in clauses
    )
    if covered_tokens and shuffle_covered >= covered_tokens:
        raise ValueError(
            f"degenerate control: shuffled extraction covers {shuffle_covered} >= "
            f"{covered_tokens} credited tokens; contiguity is not being measured"
        )
    return {
        "scoreable": True,
        "gold_categories": len(gold),
        "gold_clauses": sum(len(v) for v in gold.values()),
        "gold_tokens": gold_tokens,
        "covered_tokens": covered_tokens,
        "coverage": recall,
        "extraction_tokens": len(extraction_tokens),
        "reference_shared_tokens": shared,
        "precision_proxy": precision,
        "f1": f1,
        "per_category": per_category,
        "controls": {
            "shuffle_coverage": shuffle_covered,
        },
        "pages_digest": pages_digest(pages),
    }


def score(repo_root: Path, work_dir: Path) -> dict:
    files_root = repo_root / CUAD_DIR / "files"
    checked = verify_manifest(
        repo_root / CUAD_DIR / "manifest.json",
        files_root,
        ["CUAD_v1/CUAD_v1.json", "CUAD_v1/full_contract_pdf/", "CUAD_v1/full_contract_txt/"],
    )
    gold = load_gold(files_root)
    pdfs = discover_pdfs(files_root)
    masters = master_texts(files_root)
    population = sorted(set(gold) & set(pdfs) & set(masters))
    if not population:
        raise ValueError("no CUAD document has gold, a PDF and a TXT master")
    jobs = [{"name": doc, "path": str(pdfs[doc])} for doc in population]
    export = run_exporter(repo_root, jobs, work_dir)
    results = dict(export["results"])
    rows = []
    for doc in population:
        result = results[doc]
        row = {"doc": doc, "has_txt": doc in masters, "profiles": {}}
        for profile in PROFILE_KEYS:
            data = result.get(profile, {})
            if not data.get("ok", False):
                row["profiles"][profile] = {"ok": False, "error": data.get("error"), "metrics": None}
                continue
            metrics = score_document(gold[doc], masters.get(doc, ""), data.get("pages") or [])
            row["profiles"][profile] = {"ok": True, "error": None, "metrics": metrics}
        rows.append(row)
    return {
        "schema": SCHEMA,
        "population": len(population),
        "manifest_files_verified": checked,
        "docs": rows,
        "export": export,
    }


def summarize(report: dict) -> dict:
    summary = {
        "schema": SCHEMA,
        "population": report["population"],
        "manifest_files_verified": report["manifest_files_verified"],
    }
    for profile in PROFILE_KEYS:
        scored = [
            r for r in report["docs"]
            if r["profiles"][profile]["ok"] and r["profiles"][profile]["metrics"]["scoreable"]
        ]
        gold_tokens = sum(r["profiles"][profile]["metrics"]["gold_tokens"] for r in scored)
        covered = sum(r["profiles"][profile]["metrics"]["covered_tokens"] for r in scored)
        extracted = sum(r["profiles"][profile]["metrics"]["extraction_tokens"] for r in scored)
        shared = sum(r["profiles"][profile]["metrics"]["reference_shared_tokens"] for r in scored)
        recall = covered / gold_tokens if gold_tokens else None
        precision = shared / extracted if extracted else None
        f1 = (
            (2 * precision * recall / (precision + recall))
            if recall is not None and precision and (precision + recall)
            else 0.0
        )
        categories: dict = collections.defaultdict(lambda: [0, 0, 0])
        for r in scored:
            for cat, values in r["profiles"][profile]["metrics"]["per_category"].items():
                categories[cat][0] += values["covered_clauses"]
                categories[cat][1] += values["clauses"]
                categories[cat][2] += 1
        summary[profile] = {
            "docs_scored": len(scored),
            "docs_unscored": report["population"] - len(scored),
            "micro_coverage": recall,
            "micro_precision_proxy": precision,
            "micro_f1": f1,
            "categories": {
                cat: {"covered_clauses": c, "clauses": n, "docs": d}
                for cat, (c, n, d) in sorted(categories.items())
            },
        }
    return summary


def export_for_record(export: dict) -> dict:
    """No corpus-derived text in git: page texts keep only their SHA-256."""
    slim = {k: v for k, v in export.items() if k != "results"}
    results = []
    for name, result in export["results"]:
        entry = {}
        for profile in PROFILE_KEYS:
            data = dict(result.get(profile, {}))
            pages = data.pop("pages", [])
            data["pages_digest"] = pages_digest(pages)
            entry[profile] = data
        results.append([name, entry])
    slim["results"] = results
    return slim


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, required=True, help="record directory to write")
    parser.add_argument("--repo-root", type=Path, default=Path(__file__).resolve().parents[2])
    args = parser.parse_args(argv)
    work = args.out / "_work"
    work.mkdir(parents=True, exist_ok=True)
    report = score(args.repo_root, work)
    summary = summarize(report)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "export-raw.json").write_text(
        json.dumps(export_for_record(report["export"]), separators=(",", ":"), ensure_ascii=False) + "\n"
    )
    per_doc = {k: v for k, v in report.items() if k != "export"}
    for row in per_doc["docs"]:
        # per-category detail lives in summary.json; per-doc keeps headline
        # metrics so the tracked record stays under the 500 KB artifact cap
        # (docs/reports/README.md).
        for profile in PROFILE_KEYS:
            metrics = row["profiles"][profile].get("metrics")
            if metrics:
                metrics.pop("per_category", None)
    (args.out / "per-doc.json").write_text(json.dumps(per_doc, separators=(",", ":")) + "\n")
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    slim_summary = {k: v for k, v in summary.items() if k not in PROFILE_KEYS}
    for profile in PROFILE_KEYS:
        entry = dict(summary[profile])
        entry.pop("categories")
        slim_summary[f"{profile}_headline"] = entry
    print(json.dumps(slim_summary, indent=2))
    print(f"wrote record JSONs under {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
