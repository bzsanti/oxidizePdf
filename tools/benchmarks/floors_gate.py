"""Release floors gate: compare sealed benchmark records against floors.

Standard library only, no network, no corpus bytes (mirrors
non_regression_gate.py). Inputs are the summary.json files produced by the
gate runs at release time; the floors file (docs/benchmarks/
floors-non-regression.json) carries the thresholds, the policy and the
provenance of every sealed baseline.

Exit codes: 0 pass (warnings allowed), 1 a floor was crossed (release
blocked), 2 structural error (schema mismatch, missing summary, missing
metric). Structural errors abort loudly: they mean the measurement is not
the one this floor was sealed for.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

PASS, WARN, FAIL = "pass", "warn", "fail"


def load_json(path: Path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def _verdict(name: str, value, floor, mode: str, warn_band) -> dict:
    status = PASS
    if mode == "min":
        failed = value < floor
        warned = (not failed) and warn_band is not None and value < floor + warn_band
    elif mode == "max":
        failed = value > floor
        warned = (not failed) and warn_band is not None and value > floor - warn_band
    else:
        raise ValueError(f"unknown mode {mode!r} for {name}")
    if failed:
        status = FAIL
    elif warned:
        status = WARN
    return {"check": name, "measured": value, "limit": floor, "mode": mode, "status": status}


def check_t7(record: dict, floors: dict) -> list[dict]:
    if record.get("schema") != floors["schema_id"]:
        raise ValueError(f"t7 summary schema {record.get('schema')!r} != sealed {floors['schema_id']!r}")
    pop = floors["population"]
    results = []
    for profile in floors["profiles"]:
        if profile not in record:
            raise ValueError(f"t7 summary lacks profile {profile!r}")
        block = record[profile]
        scored = block.get("docs_scored")
        unscored = block.get("docs_unscored")
        if scored is None or unscored is None:
            raise ValueError(f"t7 profile {profile!r} lacks docs_scored/docs_unscored")
        results.append(_verdict(f"t7.{profile}.docs_scored", scored, pop["scored_min"], "min", None))
        results.append(_verdict(f"t7.{profile}.docs_unscored", unscored, pop["unscored_max"], "max", None))
        for metric, rule in floors["metric_floors"].items():
            if metric not in block:
                raise ValueError(f"t7 profile {profile!r} lacks metric {metric!r}")
            results.append(
                _verdict(
                    f"t7.{profile}.{metric}",
                    block[metric],
                    rule["floor"],
                    rule["mode"],
                    rule.get("warn_band"),
                )
            )
    return results


def check_corpusgen(record: dict, floors: dict) -> list[dict]:
    if record.get("schema") != floors["schema_id"]:
        raise ValueError(
            f"corpusgen summary schema {record.get('schema')!r} != sealed {floors['schema_id']!r}"
        )
    if record.get("fold_typography") != floors["fold_typography"]:
        raise ValueError(
            f"corpusgen fold_typography {record.get('fold_typography')!r} != sealed contract "
            f"{floors['fold_typography']!r}"
        )
    results = []
    for check in floors["checks"]:
        claim, profile, metric = check["claim"], check["profile"], check["metric"]
        try:
            value = record[claim]["profiles"][profile][metric]
        except KeyError as exc:  # missing metric means the record is not comparable
            raise ValueError(f"corpusgen record lacks {claim}.{profile}.{metric}") from exc
        results.append(
            _verdict(
                f"corpusgen.{claim}.{profile}.{metric}",
                value,
                check["threshold"],
                check["mode"],
                check.get("warn_band"),
            )
        )
    return results


HANDLERS = {
    "oxidize-pdf-t7-gate/v1": check_t7,
    "oxidize-pdf-corpusgen-gate/v1": check_corpusgen,
}


def run(floors_path: Path, summaries: dict[str, Path]) -> tuple[list[dict], str]:
    floors = load_json(floors_path)["records"]
    missing = set(floors) - set(summaries)
    if missing:
        raise ValueError(f"missing summaries for sealed records: {sorted(missing)}")
    results: list[dict] = []
    for name, summary_path in summaries.items():
        if name not in floors:
            raise ValueError(f"summary {name!r} has no sealed floors section")
        rule = floors[name]
        handler = HANDLERS.get(rule["schema_id"])
        if handler is None:
            raise ValueError(f"no handler for schema {rule['schema_id']!r}")
        results.extend(handler(load_json(summary_path), rule))
    if any(r["status"] == FAIL for r in results):
        overall = "FAIL"
    elif any(r["status"] == WARN for r in results):
        overall = "WARN"
    else:
        overall = "PASS"
    return results, overall


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    check = sub.add_parser("check", help="check release summaries against sealed floors")
    check.add_argument("--floors", required=True, type=Path)
    check.add_argument("--summary", action="append", required=True, metavar="NAME=PATH")
    check.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)

    summaries = {}
    for pair in args.summary:
        if "=" not in pair:
            print(f"error: --summary expects NAME=PATH, got {pair!r}", file=sys.stderr)
            return 2
        name, path = pair.split("=", 1)
        summaries[name] = Path(path)

    try:
        results, overall = run(args.floors, summaries)
    except (ValueError, KeyError, FileNotFoundError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps({"overall": overall, "results": results}, indent=2) + "\n", encoding="utf-8"
    )
    for r in results:
        print(f"{r['status'].upper():4}  {r['check']} = {r['measured']} (limit {r['mode']} {r['limit']})")
    print(f"FLOORS OVERALL: {overall}")
    return 1 if overall == "FAIL" else 0


if __name__ == "__main__":
    raise SystemExit(main())
