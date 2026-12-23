#!/usr/bin/env bash
# T7 enterprise corpus — pubtables-1m (issue #948, AC2).
# Determinism contract: manifest.json (committed) pins the Hugging Face repo,
# the revision and one integrity value per file (sha256 for LFS objects, blob
# id for plain git blobs, both verified by t7-lib.sh). Corpus bytes are never
# committed; tests skip gracefully while files/ is absent.
# License and redistribution terms: docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md
#   (attribution obligations apply to published benchmark artifacts).
#
# Usage:
#   bash download.sh            # ensure: verify tree, fetch missing/mismatched
#   bash download.sh --verify   # verify only; nonzero on any mismatch
#   bash download.sh --list     # print manifest-relative file paths
#   bash download.sh --force    # re-download everything
set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/t7-lib.sh"
t7_download_main "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)" "${1:-}"
