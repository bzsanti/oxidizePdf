#!/usr/bin/env bash
# Fetch the pinned OmniDocBench corpora for extraction baselines (#947).
#
# Downloads are integrity-pinned to git revisions, never to "latest":
#   v1.0 dataset    f5f559bddf50e36f7f9899d842d0006f13ce8afc  (matches the
#                   published 5.7.0 record, docs/benchmarks/extraction-5.7.0/)
#   v1.0 evaluator  337cc26965893db3ef53ddc119a6d6bb5bde096f  (v1_0 branch,
#                   upstream-official revision of the 5.7.0 record)
#   v1.6 dataset    aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec  (main branch;
#                   the 1,651-page v1.6 population; v1.7 changed evaluation
#                   tooling only, the leaderboard table remains v1.6_full)
#   v1.6 evaluator  66489b1cba746369d3312e8238248143e086d130  (main branch;
#                   there is no upstream v1_6 branch)
#
# The repository never stores corpus bytes (same policy as upstream and the
# 5.7.0 record): run this script to materialize a local, hash-verified
# population, then point the exporters at it.
#
# Usage:
#   tools/benchmarks/fetch_omnidocbench.sh --dataset v1.0 --dest ~/datasets/omnidocbench-v1.0-f5f559b
#   tools/benchmarks/fetch_omnidocbench.sh --dataset v1.6 --dest ~/datasets/omnidocbench-v1.6-aa1ee96
#   tools/benchmarks/fetch_omnidocbench.sh --evaluator v1.0 --dest ~/datasets/OmniDocBench-v1.0-eval
#   tools/benchmarks/fetch_omnidocbench.sh --evaluator v1.6 --dest ~/datasets/OmniDocBench-v1.6-eval
#   tools/benchmarks/fetch_omnidocbench.sh --docker-eval
#
# Requirements: curl, jq, git, python3, sha256sum. No git-lfs needed: the
# Hub resolve endpoint serves materialized content and the API publishes
# the expected sha256 (lfs.oid) per file, which this script verifies.

set -euo pipefail

DATASET_REPO="opendatalab/OmniDocBench"
EVAL_REPO="opendatalab/OmniDocBench"

DATASET_REV_V10="f5f559bddf50e36f7f9899d842d0006f13ce8afc"
DATASET_REV_V16="aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec"
EVAL_REV_V10="337cc26965893db3ef53ddc119a6d6bb5bde096f"
EVAL_REV_V16="66489b1cba746369d3312e8238248143e086d130"
DOCKER_IMAGE="ghcr.io/zeng-weijun/omnidocbench-eval:repro-ubuntu2204"

MODE=""
DEST=""
VERSION=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dataset) MODE="dataset"; VERSION="$2"; shift 2 ;;
    --evaluator) MODE="evaluator"; VERSION="$2"; shift 2 ;;
    --docker-eval) MODE="docker"; shift ;;
    --dest) DEST="$2"; shift 2 ;;
    -h|--help) sed -n '2,25p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

[[ -n "$MODE" ]] || { echo "usage: $0 --dataset|--evaluator|--docker-eval ..." >&2; exit 2; }

case "$MODE" in
  dataset)
    case "$VERSION" in
      v1.0) REV="$DATASET_REV_V10" ;;
      v1.6) REV="$DATASET_REV_V16" ;;
      *) echo "--dataset must be v1.0 or v1.6" >&2; exit 2 ;;
    esac
    [[ -n "$DEST" ]] || { echo "--dest is required" >&2; exit 2; }
    DEST=$(eval echo "$DEST")
    # The extraction gate proves dataset provenance with `git rev-parse HEAD`
    # and a clean worktree over materialized LFS pointers. Materializing the
    # Hub tree without git leaves --dataset-root unusable for the gate.
    if [[ ! -d "$DEST/.git" ]]; then
      if [[ -e "$DEST" ]] && [[ -n "$(ls -A "$DEST")" ]]; then
        echo "refusing to add git provenance to non-empty $DEST without .git" >&2
        exit 1
      fi
      case "$VERSION" in
        v1.0) BRANCH="v1_0" ;;
        v1.6) BRANCH="main" ;;
      esac
      git clone --quiet --no-checkout --depth 1 --single-branch --branch "$BRANCH" \
        "https://huggingface.co/datasets/$DATASET_REPO" "$DEST"
      head=$(git -C "$DEST" rev-parse HEAD)
      if [[ "$head" != "$REV" ]]; then
        echo "dataset branch $BRANCH is $head, expected $REV" >&2
        exit 1
      fi
      git -C "$DEST" checkout --quiet --detach "$REV"
      # Helper metadata written by this tool must not dirty the pinned worktree.
      printf '%s\n' SHA256SUMS dataset-tree.json .filelist .failed \
        >> "$DEST/.git/info/exclude"
    fi
    head=$(git -C "$DEST" rev-parse HEAD)
    if [[ "$head" != "$REV" ]]; then
      echo "dataset checkout $DEST is $head, expected $REV" >&2
      exit 1
    fi
    mkdir -p "$DEST"
    TREE="$DEST/dataset-tree.json"
    if [[ ! -s "$TREE" ]]; then
      echo "[1/3] listing pinned tree $REV (paginated)"
      python3 - "$DATASET_REPO" "$REV" "$TREE" <<'PY'
import json, sys, urllib.request
repo, rev, out = sys.argv[1], sys.argv[2], sys.argv[3]
files, url = [], ("https://huggingface.co/api/datasets/%s/tree/%s"
                  "?recursive=true&limit=1000" % (repo, rev))
while url:
    with urllib.request.urlopen(url) as r:
        files.extend(json.load(r))
        link = r.headers.get("Link", "")
    url = None
    for part in link.split(","):
        if 'rel="next"' in part:
            url = part.split("<")[1].split(">")[0]
with open(out, "w") as f:
    json.dump(files, f)
print("  %d entries" % len(files))
PY
    fi
    rm -f "$DEST/.failed"
    echo "[2/3] downloading and verifying files"
    python3 - "$TREE" > "$DEST/.filelist" <<'PY'
import json, sys, urllib.parse
for e in json.load(open(sys.argv[1])):
    if e.get("type") == "file":
        lfs = e.get("lfs") or {}
        print("\t".join([e["path"], str(e.get("size", 0)),
                         lfs.get("oid") or "-", urllib.parse.quote(e["path"])]))
PY
    TOTAL=$(wc -l < "$DEST/.filelist")
    i=0
    while IFS=$'\t' read -r path size oid enc; do
      # "-" placeholder: bash read collapses consecutive tabs (IFS whitespace),
      # so an empty oid field would shift enc into oid and blank the URL.
      [[ "$oid" == "-" ]] && oid=""
      i=$((i+1))
      out="$DEST/$path"
      mkdir -p "$(dirname "$out")"
      if [[ -f "$out" && "$(wc -c < "$out")" -eq "$size" ]]; then
        # Size alone does not prove integrity: re-verify the LFS sha256
        # before trusting an existing file, so a truncated-then-complete
        # leftover cannot pass as downloaded.
        if [[ -z "$oid" ]] || [[ "$(sha256sum "$out" | cut -d' ' -f1)" == "$oid" ]]; then
          continue
        fi
      fi
      echo "  [$i/$TOTAL] $path"
      # HTTP/1.1: ghcr/CDN edge resets HTTP/2 streams (CANCEL err 8) on long
      # transfers; --retry-all-errors covers transient 404/5xx races on the
      # resolve endpoint. Permanent failures land in .failed, never abort.
      if ! curl -sS -L --http1.1 --retry 5 --retry-all-errors --retry-delay 3 \
          --fail "https://huggingface.co/datasets/$DATASET_REPO/resolve/$REV/$enc" -o "$out"; then
        echo "  FAILED: $path" >&2
        printf '%s\n' "$path" >> "$DEST/.failed"
        continue
      fi
      if [[ -n "$oid" ]]; then
        got=$(sha256sum "$out" | cut -d' ' -f1)
        [[ "$got" == "$oid" ]] || { echo "  SHA256 MISMATCH: $path (got $got want $oid)" >&2; printf '%s\n' "$path" >> "$DEST/.failed"; continue; }
      fi
    done < "$DEST/.filelist"
    if [[ -s "$DEST/.failed" ]]; then
      echo "incomplete: $(wc -l < "$DEST/.failed") file(s) failed, listed in $DEST/.failed" >&2
      echo "re-run the same command to retry only the missing files" >&2
      exit 1
    fi
    echo "[3/3] writing SHA256SUMS"
    (cd "$DEST" && find . -type f ! -name SHA256SUMS ! -name .filelist \
        ! -name dataset-tree.json -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
    echo "dataset $VERSION pinned at $REV materialized under $DEST"
    ;;
  evaluator)
    case "$VERSION" in
      v1.0) REV="$EVAL_REV_V10" ;;
      v1.6) REV="$EVAL_REV_V16" ;;
      *) echo "--evaluator must be v1.0 or v1.6" >&2; exit 2 ;;
    esac
    [[ -n "$DEST" ]] || { echo "--dest is required" >&2; exit 2; }
    DEST=$(eval echo "$DEST")
    if [[ -d "$DEST/.git" ]]; then
      git -C "$DEST" fetch --quiet origin
    else
      git clone --quiet "https://github.com/$EVAL_REPO.git" "$DEST"
    fi
    git -C "$DEST" checkout --quiet --detach "$REV"
    git -C "$DEST" diff --quiet HEAD
    echo "evaluator $VERSION at $(git -C "$DEST" rev-parse HEAD)"
    ;;
  docker)
    docker pull "$DOCKER_IMAGE"
    ;;
esac
