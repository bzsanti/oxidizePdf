#!/usr/bin/env bash
# Shared machinery for the T7 enterprise corpora (issue #948).
#
# Contract (mirrors T3):
#   * manifest.json is committed and authoritative: repo, pinned revision and
#     per-file integrity. Hugging Face LFS files pin sha256 (lfs.oid); plain
#     git blobs pin the 40-hex blob id (verified with git hash-object).
#   * The repository never stores corpus bytes. Data lands in <dataset>/files/
#     (gitignored) under the resolve endpoint of the pinned revision.
#   * No credentials: every pinned dataset is ungated (see
#     docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md).
#
# Modes provided by t7_download_main:
#   (no args)   ensure: verify the tree, fetching only missing or mismatched files
#   --verify    verify only; nonzero exit on any mismatch
#   --list      print manifest file paths, relative to files/
#   --force     re-download every file even when it verifies
set -euo pipefail

t7_die() { echo "t7: $*" >&2; exit 1; }

t7_read_manifest() {
  local manifest="$1" action="$2"
  python3 - "$manifest" "$action" <<'PY'
import json, sys
manifest, action = sys.argv[1], sys.argv[2]
doc = json.load(open(manifest))
assert doc.get("schema") == "oxidize-pdf-t7-manifest/v1", f"unknown schema in {manifest}"
if action == "base":
    print(doc["download_base"])
elif action == "count":
    print(doc["file_count"])
elif action == "rows":
    for path, meta in doc["files"].items():
        kind = "sha256" if "sha256" in meta else "blob"
        digest = meta.get(kind)
        assert digest and len(digest) in (40, 64), f"bad digest for {path}"
        print(f"{digest}\t{meta['size']}\t{path}")
else:
    raise SystemExit(f"unknown action {action}")
PY
}

t7_verify_file() {
  # $1 = expected digest (64-hex sha256 or 40-hex blob id), $2 = file
  local want="$1" file="$2" got
  if [[ ! -f "$file" ]]; then return 1; fi
  if [[ ${#want} -eq 64 ]]; then
    got="$(sha256sum "$file" | cut -d' ' -f1)"
  else
    got="$(git hash-object "$file")"
  fi
  [[ "$got" == "$want" ]]
}

t7_url_encode() {
  # Paths of these corpora contain spaces, parentheses and non-ASCII bytes
  # (CUAD contract names); the resolve endpoint needs a percent-encoded path.
  python3 -c 'import sys,urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$1"
}

t7_download_one() {
  # args: "<base_url>\t<digest>\t<size>\t<path>" ; downloads into $T7_FILES
  local base="$1" digest="$2" path="$3" dest="$T7_FILES/$path"
  mkdir -p "$(dirname "$dest")"
  local tmp="${dest}.part.$$"
  curl -fsSL --retry 3 --retry-delay 2 --max-time "${T7_CURL_TIMEOUT:-600}" \
    -o "$tmp" "${base}/$(t7_url_encode "$path")" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$dest"
}

t7_download_job() {
  local base="$1" digest="$2" size="$3" path="$4"
  local dest="$T7_FILES/$path"
  if t7_verify_file "$digest" "$dest"; then
    return 0
  fi
  echo "fetch ${path}"
  t7_download_one "$base" "$digest" "$path" || t7_die "download failed: $path"
  t7_verify_file "$digest" "$dest" || t7_die "post-download integrity mismatch: $path"
}

t7_download_main() {
  # $1 = dataset directory (the script's own dir), $2 = mode argument
  local dataset_dir="$1" manifest base rows mode="ensure"
  manifest="$dataset_dir/manifest.json"
  [[ -f "$manifest" ]] || t7_die "missing $manifest"
  T7_FILES="$dataset_dir/files"
  base="$(t7_read_manifest "$manifest" base)"

  case "${2:-}" in
    --verify) mode="verify" ;;
    --list) t7_read_manifest "$manifest" rows | cut -f3; return 0 ;;
    --force) mode="force" ;;
    "") ;;
    *) t7_die "unknown argument: $1" ;;
  esac

  rows="$(t7_read_manifest "$manifest" rows)"
  local ok=0 bad=0
  while IFS=$'\t' read -r digest size path; do
    if [[ "$mode" == "verify" ]]; then
      if t7_verify_file "$digest" "$T7_FILES/$path"; then ok=$((ok + 1));
      else echo "MISSING or CORRUPT: $path" >&2; bad=$((bad + 1)); fi
    else
      t7_download_job "$base" "$digest" "$size" "$path"
      ok=$((ok + 1))
    fi
  done <<<"$rows"

  if [[ "$mode" == "verify" ]]; then
    echo "t7 verify: $ok file(s) match, $bad mismatch"
    [[ "$bad" -eq 0 ]] || exit 1
  fi
}
