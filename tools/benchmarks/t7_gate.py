#!/usr/bin/env python3
"""T7 enterprise gate: CUAD native-PDF clause coverage (issue #948, AC3).

Protocol (contract source of truth:
docs/benchmarks/t7-enterprise-design-2026-12-25.md; this docstring is a
summary, the design doc wins on any drift):

  1. verifies the committed manifest (test-corpus/t7-enterprise/cuad/
     manifest.json) against the bytes on disk BEFORE scoring, in both
     directions: every pinned file under the scored prefixes must match
     (SHA-256 primary, git blob id fallback) AND every file on disk under
     those prefixes must be pinned; paths must be relative, traversal-free
     and contained in files/; any mismatch aborts the gate;
  2. runs the product's committed exporter (examples/t7_export.rs) via the
     shared gate_common handshake (schema assertion, binary SHA-256
     provenance, full-text work files deleted before scoring);
  3. scores each contract:
     - clause coverage (primary): for every gold answer snippet of every
       category, the longest contiguous token run also present in the
       extraction, divided by snippet tokens (runs shorter than 3 tokens
       of a longer snippet credit 0). Both sides are NFC, whitespace- and
       typography-folded (fold_typography=True contract; case NOT folded).
     - precision proxy (anti-hallucination): share of extracted tokens
       also occurring in the CUAD master text (token multiset). A
       reference-set check, NOT a full-text gold claim (#948 prohibits
       Edit_dist on CUAD).
     - F1: harmonic mean of the micro-averaged coverage and proxy.
  4. control (per document): shuffling the extraction token stream must
     STRICTLY reduce credited coverage, else the gate aborts. A document
     with zero credited coverage cannot exercise the control; it is then
     recorded with controls.skipped=true and counted in the summary, never
     silently passed;
  5. writes export-raw / per-doc / summary JSONs. No corpus-derived text is
     stored: page lineage is one pages_digest per document/profile
     (formula pinned in gate_common.pages_digest).

Population = gold ∩ PDF ∩ TXT masters; the exclusion counts are published
in the summary (population_breakdown), not only in prose.

Percentiles in the record use the nearest-rank method: p(q) is the value
at index ceil(q*n)-1 of the ascending-sorted list (0 when n == 0).

Usage:
  python3 tools/benchmarks/t7_gate.py --out docs/benchmarks/t7-enterprise-2026-12
  python3 -m unittest discover -s tools/benchmarks -p 't7_gate_test.py'
"""

from __future__ import annotations

import argparse
import collections
import importlib.util
import json
import random
import sys
from pathlib import Path
from typing import Optional


def _load_sibling(name: str):
    """Repository convention (omnidocbench_gate_test): load same-directory
    modules by explicit path, no sys.path mutation. Registering in
    sys.modules first lets loaded siblings import each other by name."""
    path = Path(__file__).resolve().with_name(f"{name}.py")
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)  # type: ignore[arg-type]
    sys.modules.setdefault(name, module)
    spec.loader.exec_module(module)  # type: ignore[union-attr]
    return module


em = _load_sibling("edit_metrics")
gc = _load_sibling("gate_common")

SCHEMA = "oxidize-pdf-t7-gate/v1"
EXPORT_SCHEMA = "oxidize-pdf-t7-export/v1"
MIN_COUNTED_RUN = 3  # a run shorter than this does not credit a longer clause
FOLD_TYPOGRAPHY = True  # the t7 contract (see design doc, rev 2026-12-25)

CUAD_DIR = Path("test-corpus/t7-enterprise/cuad")
SCORED_PREFIXES = [
    "CUAD_v1/CUAD_v1.json",
    "CUAD_v1/full_contract_pdf/",
    "CUAD_v1/full_contract_txt/",
]
PROFILE_KEYS = gc.PROFILE_KEYS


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
    """Token ids for an automaton query; unseen tokens map to a sentinel id
    strictly above every inserted id, so they can never match."""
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
    """Credited token count for one clause: its longest contiguous run in
    the extraction. A run shorter than MIN_COUNTED_RUN credits 0, except
    when the clause itself is that short: a clause of <= MIN_COUNTED_RUN
    tokens must be fully present to credit its length."""
    run = longest_clause_run(clause_tokens, automaton, interning)
    if run < min(MIN_COUNTED_RUN, len(clause_tokens)):
        return 0
    return run


def nearest_rank(values: list[float], quantile: float) -> Optional[float]:
    """Nearest-rank percentile (documented method; see module docstring)."""
    if not values:
        return None
    ordered = sorted(values)
    rank = max(1, min(len(ordered), int(-(-quantile * len(ordered) // 1))))
    return ordered[rank - 1]


# --------------------------------------------------------------------------
# manifest verification (both directions)
# --------------------------------------------------------------------------
def _safe_rel(rel: str) -> bool:
    return not rel.startswith("/") and "\\" not in rel and ".." not in Path(rel).parts


def verify_manifest(manifest_path: Path, files_root: Path, prefixes: list[str]) -> int:
    """Bidirectional verification: every pinned file under `prefixes` must
    match its bytes (sha256 preferred, blob fallback), and every file on
    disk under `prefixes` must be pinned. Paths are validated relative and
    contained. Raises on any violation."""
    entries = json.loads(manifest_path.read_text())
    if not isinstance(entries, dict):
        raise ValueError(f"unexpected manifest layout in {manifest_path}")
    entries = entries.get("files", entries)
    checked = 0
    pinned: set[str] = set()
    for rel, pin in sorted(entries.items()):
        if not any(rel.startswith(prefix) for prefix in prefixes):
            continue
        if not _safe_rel(rel):
            raise ValueError(f"manifest path {rel!r} is not relative/traversal-free")
        path = (files_root / rel).resolve()
        if not path.is_relative_to(files_root.resolve()):
            raise ValueError(f"manifest path {rel!r} escapes {files_root}")
        if not path.is_file():
            raise ValueError(f"manifest pins {rel} but the file is absent")
        data = path.read_bytes()
        if "sha256" in pin:
            expected = pin["sha256"]
            if len(expected) != 64:
                raise ValueError(f"manifest sha256 pin for {rel} is malformed")
            actual = em.sha256_bytes(data)
        elif "blob" in pin:
            expected = pin["blob"]
            if len(expected) != 40:
                raise ValueError(f"manifest blob pin for {rel} is malformed")
            actual = em.git_blob_id(data)
        else:
            raise ValueError(f"manifest pin for {rel} has neither sha256 nor blob")
        if actual != expected:
            raise ValueError(f"integrity mismatch for {rel}: {actual} != {expected}")
        pinned.add(rel)
        checked += 1
    if checked == 0:
        raise ValueError(f"no manifest entries matched {prefixes} in {manifest_path}")
    for prefix in prefixes:
        if not prefix.endswith("/"):
            continue  # exact-file prefixes are covered by the pin loop
        directory = files_root / prefix.rstrip("/")
        if not directory.is_dir():
            continue
        for path in directory.rglob("*"):
            if not path.is_file():
                continue
            rel = path.relative_to(files_root).as_posix()
            if rel not in pinned:
                raise ValueError(f"file {rel} is not pinned in {manifest_path}")
    return checked


# --------------------------------------------------------------------------
# corpus discovery and gold loading
# --------------------------------------------------------------------------
def load_gold(files_root: Path) -> dict:
    """doc -> {category -> [snippet, ...]} from CUAD_v1.json.

    Layout (verified against the downloaded pin): {version, data: [...]};
    each contract carries paragraphs as a LIST of objects, each with qas[]
    whose id is "{docid}__{category}"; answers[] carry snippet text."""
    data = json.loads((files_root / "CUAD_v1/CUAD_v1.json").read_text())
    gold: dict = collections.defaultdict(lambda: collections.defaultdict(list))
    for contract in data["data"]:
        for paragraph in contract.get("paragraphs", []):
            for qa in paragraph.get("qas", []):
                doc, _, category = qa["id"].partition("__")
                for answer in qa.get("answers", []):
                    text = answer.get("text", "")
                    if em.fold_text(text, FOLD_TYPOGRAPHY):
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
# scoring
# --------------------------------------------------------------------------
def score_document(gold: dict, master: str, pages: list[str]) -> dict:
    """Per-contract metrics under the t7 contract (fold_typography=True).
    gold: {category: [snippet, ...]}; master: CUAD .txt full text."""
    extracted = em.fold_text("\n".join(pages), FOLD_TYPOGRAPHY)
    extraction_tokens = extracted.split()
    if not extraction_tokens:
        return {"scoreable": False, "reason": "empty extraction"}
    automaton, interning = build_automaton(extraction_tokens)

    per_category = {}
    gold_tokens = 0
    covered_tokens = 0
    for category, clauses in gold.items():
        fully_covered = 0
        category_gold = 0
        category_covered = 0
        for clause in clauses:
            tokens = em.fold_text(clause, FOLD_TYPOGRAPHY).split()
            credited = clause_covered_tokens(tokens, automaton, interning)
            category_gold += len(tokens)
            category_covered += credited
            if credited == len(tokens):
                fully_covered += 1
        gold_tokens += category_gold
        covered_tokens += category_covered
        per_category[category] = {
            "clauses": len(clauses),
            "fully_covered_clauses": fully_covered,
            "gold_tokens": category_gold,
            "covered_tokens": category_covered,
        }

    reference = collections.Counter(em.fold_text(master, FOLD_TYPOGRAPHY).split())
    shared = sum((collections.Counter(extraction_tokens) & reference).values())
    precision = shared / len(extraction_tokens)
    recall = covered_tokens / gold_tokens if gold_tokens else 0.0
    f1 = (2 * precision * recall / (precision + recall)) if (precision + recall) else 0.0

    # mutation control: shuffling the extraction must STRICTLY reduce
    # credited coverage (contiguity is genuinely being measured). A zero
    # baseline cannot exercise it; record the skip instead of pretending.
    shuffled = list(extraction_tokens)
    random.Random(948).shuffle(shuffled)
    shuffle_auto, shuffle_intern = build_automaton(shuffled)
    shuffle_covered = sum(
        clause_covered_tokens(
            em.fold_text(clause, FOLD_TYPOGRAPHY).split(), shuffle_auto, shuffle_intern
        )
        for clauses in gold.values()
        for clause in clauses
    )
    control_skipped = covered_tokens == 0
    if not control_skipped and shuffle_covered >= covered_tokens:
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
            "skipped": control_skipped,
        },
        "pages_digest": gc.pages_digest(pages),
    }


def run_gate(repo_root: Path, work_dir: Path) -> dict:
    """Full pipeline: verify -> export -> score. Returns the report (see
    main() for record shapes). Distinct name from corpusgen's score(): same
    verb, different contract, per QR finding."""
    files_root = repo_root / CUAD_DIR / "files"
    checked = verify_manifest(
        repo_root / CUAD_DIR / "manifest.json", files_root, SCORED_PREFIXES
    )
    gold = load_gold(files_root)
    pdfs = discover_pdfs(files_root)
    masters = master_texts(files_root)
    population = sorted(set(gold) & set(pdfs) & set(masters))
    if not population:
        raise ValueError("no CUAD document has gold, a PDF and a TXT master")
    jobs = [{"name": doc, "path": str(pdfs[doc])} for doc in population]
    export, binary_sha256 = gc.run_exporter(
        repo_root, jobs, work_dir,
        binary_name="t7_export", env_var="T7_EXPORT_BIN",
        expected_schema=EXPORT_SCHEMA,
    )
    results = dict(export["results"])
    rows = []
    for doc in population:
        result = results[doc]
        row = {"doc": doc, "profiles": {}}
        for profile in PROFILE_KEYS:
            data = result.get(profile, {})
            entry = {
                "ok": bool(data.get("ok", False)),
                "error": data.get("error"),
                "page_errors": data.get("page_errors", []),
                "metrics": None,
            }
            if entry["ok"]:
                entry["metrics"] = score_document(gold[doc], masters[doc], data.get("pages") or [])
            row["profiles"][profile] = entry
        rows.append(row)
    return {
        "schema": SCHEMA,
        "population": len(population),
        "population_breakdown": {
            "gold_docs": len(gold),
            "pdf_docs": len(pdfs),
            "master_docs": len(masters),
            "scored": len(population),
        },
        "manifest_files_verified": checked,
        "exporter_binary_sha256": binary_sha256,
        "docs": rows,
        "export": export,
    }


def summarize(report: dict) -> dict:
    summary = {
        "schema": SCHEMA,
        "population": report["population"],
        "population_breakdown": report["population_breakdown"],
        "manifest_files_verified": report["manifest_files_verified"],
        "exporter_binary_sha256": report["exporter_binary_sha256"],
        "percentile_method": "nearest-rank (ceil(q*n)-1)",
    }
    for profile in PROFILE_KEYS:
        scored = [
            r for r in report["docs"]
            if r["profiles"][profile]["ok"] and r["profiles"][profile]["metrics"]["scoreable"]
        ]
        metrics = [r["profiles"][profile]["metrics"] for r in scored]
        gold_tokens = sum(m["gold_tokens"] for m in metrics)
        covered = sum(m["covered_tokens"] for m in metrics)
        extracted = sum(m["extraction_tokens"] for m in metrics)
        shared = sum(m["reference_shared_tokens"] for m in metrics)
        recall = covered / gold_tokens if gold_tokens else None
        precision = shared / extracted if extracted else None
        if recall is None or precision is None or (precision + recall) == 0:
            f1 = 0.0
        else:
            f1 = 2 * precision * recall / (precision + recall)
        categories: dict = collections.defaultdict(
            lambda: {"fully_covered_clauses": 0, "clauses": 0, "docs": 0,
                    "covered_tokens": 0, "gold_tokens": 0}
        )
        for m in metrics:
            for cat, values in m["per_category"].items():
                acc = categories[cat]
                acc["fully_covered_clauses"] += values["fully_covered_clauses"]
                acc["clauses"] += values["clauses"]
                acc["covered_tokens"] += values["covered_tokens"]
                acc["gold_tokens"] += values["gold_tokens"]
                acc["docs"] += 1
        for cat in categories:
            gt = categories[cat]["gold_tokens"]
            categories[cat]["recall"] = (
                categories[cat]["covered_tokens"] / gt if gt else None
            )
        summary[profile] = {
            "docs_scored": len(scored),
            "docs_unscored": report["population"] - len(scored),
            "controls_skipped": sum(1 for m in metrics if m["controls"]["skipped"]),
            "micro_coverage": recall,
            "micro_precision_proxy": precision,
            "micro_f1": f1,
            "coverage_p10": nearest_rank([m["coverage"] for m in metrics], 0.10),
            "coverage_p50": nearest_rank([m["coverage"] for m in metrics], 0.50),
            "coverage_p90": nearest_rank([m["coverage"] for m in metrics], 0.90),
            "categories": {cat: categories[cat] for cat in sorted(categories)},
        }
    return summary


def export_for_record(export: dict) -> dict:
    """Rule 1: page texts leave the record; only their pages_digest stays."""
    slim = {k: v for k, v in export.items() if k != "results"}
    results = []
    for name, result in export["results"]:
        entry = {}
        for profile in PROFILE_KEYS:
            data = dict(result[profile])
            pages = data.pop("pages", [])
            data["pages_digest"] = gc.pages_digest(pages)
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
    report = run_gate(args.repo_root, work)  # gate_common owns _work cleanup
    summary = summarize(report)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "export-raw.json").write_text(
        json.dumps(export_for_record(report["export"]), separators=(",", ":"), ensure_ascii=False) + "\n"
    )
    per_doc = {k: v for k, v in report.items() if k != "export"}
    for row in per_doc["docs"]:
        # per-category detail lives in summary.json only (500 KB cap policy:
        # docs/reports/README.md); per-doc keeps headline metrics.
        for profile in PROFILE_KEYS:
            metrics = row["profiles"][profile].get("metrics")
            if metrics:
                metrics.pop("per_category", None)
    (args.out / "per-doc.json").write_text(json.dumps(per_doc, separators=(",", ":")) + "\n")
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    slim_summary = {k: v for k, v in summary.items() if k not in PROFILE_KEYS}
    for profile in PROFILE_KEYS:
        entry = {k: v for k, v in summary[profile].items() if k != "categories"}
        slim_summary[f"{profile}_headline"] = entry
    print(json.dumps(slim_summary, indent=2))
    print(f"wrote record JSONs under {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
