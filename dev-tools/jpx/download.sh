#!/usr/bin/env bash
# Materialize the JPX oracle data (dev-side verification only, #950 P1).
#
# Every file is pinned by SHA-256 in manifest.json; bytes are never committed.
# Sources:
#   - uclouvain/openjpeg-data at commit 39524bd3a601d90ed8e0177559400d23945f96a9
#     (mirror of the Rec. ITU-T T.803 (V3) | ISO/IEC 15444-4:2024 electronic
#     attachment, https://handle.itu.int/11.1002/2000/6179)
#   - the T.803 PDF itself from ITU (tolerance tables, Annex C)
#
# Usage: dev-tools/jpx/download.sh [dest-dir]   (default: dev-tools/jpx/data)
# Requirements: curl, jq, sha256sum, python3.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="${1:-$HERE/data}"
MANIFEST="$HERE/manifest.json"
T803_URL="https://www.itu.int/rec/dologin_pub.asp?lang=e&id=T-REC-T.803-202402-I!!PDF-E&type=items"

[[ -f "$MANIFEST" ]] || { echo "missing $MANIFEST" >&2; exit 1; }
mkdir -p "$DEST/input" "$DEST/baseline"

fail=0; ok=0
while IFS=$'\t' read -r path sha size url; do
  out="$DEST/$path"
  mkdir -p "$(dirname "$out")"
  if [[ -f "$out" && "$(sha256sum "$out" | cut -d' ' -f1)" == "$sha" ]]; then
    ok=$((ok+1)); continue
  fi
  echo "fetch $path"
  if ! curl -sfSL --retry 3 --retry-all-errors "$url" -o "$out"; then
    echo "FAIL download $path" >&2; fail=1; continue
  fi
  actual_size=$(wc -c < "$out")
  actual_sha=$(sha256sum "$out" | cut -d' ' -f1)
  if [[ "$actual_size" -ne "$size" || "$actual_sha" != "$sha" ]]; then
    echo "FAIL integrity $path (sha $actual_sha != $sha)" >&2
    rm -f "$out"; fail=1
  else
    ok=$((ok+1))
  fi
done < <(jq -r '.files[] | [.path, .sha256, .bytes, .url] | @tsv' "$MANIFEST")

# T.803 PDF (tolerance tables; not served with a committee-published sha, so
# the manifest pins its observed sha256 under tolerances.document_sha256).
t803="$DEST/T-REC-T.803-202402-I.pdf"
t803_sha=$(jq -r '.tolerances.document_sha256' "$MANIFEST")
if [[ -f "$t803" && "$(sha256sum "$t803" | cut -d' ' -f1)" == "$t803_sha" ]]; then
  ok=$((ok+1))
else
  echo "fetch T-REC-T.803-202402-I.pdf"
  if curl -sfSL --retry 3 --retry-all-errors "$T803_URL" -o "$t803" \
     && [[ "$(sha256sum "$t803" | cut -d' ' -f1)" == "$t803_sha" ]]; then
    ok=$((ok+1))
  else
    echo "FAIL integrity T.803 PDF" >&2; rm -f "$t803"; fail=1
  fi
fi

echo "jpx-oracle: $ok files verified, fail=$fail"
exit $fail
