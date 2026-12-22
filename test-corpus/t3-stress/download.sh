#!/usr/bin/env bash
# T3 — Stress Test Corpus Download (pinned)
#
# Aggregates PDFs from multiple parser test suites that contain
# edge cases, corrupted files, and unusual PDF features.
#
# Sources (pinned revisions, see manifest.json):
#   1. poppler test suite (freedesktop.org GitLab)
#   2. qpdf test suite (GitHub)
#   3. pdf-association/safedocs hand-crafted edge cases (GitHub)
#   4. openpreserve format-corpus / pdfCabinetOfHorrors (GitHub)
#   5. Apache PDFBox test files (GitHub)
#   6. Google PDFium regression tests (googlesource.com)
#
# Determinism contract: manifest.json (committed) pins every collected
# file by relative path and sha256, alongside the source revisions. The
# corpus gate cache key in corpus-tests.yml is derived from manifest.json,
# so a deliberate population change is just a new manifest commit.
#
# Usage:
#   bash download.sh                  # ensure: verify against the manifest,
#                                     # repopulating from the pinned sources
#                                     # if the tree does not match exactly
#   bash download.sh --verify         # verify only; nonzero on any mismatch
#   bash download.sh --generate-manifest
#                                     # rebuild manifest.json from the pinned
#                                     # sources (maintainer command; set
#                                     # T3_SRC_CACHE_DIR to reuse existing
#                                     # clones). Review the diff: every entry
#                                     # changes the corpus gate population.
#
# Requirements: git, python3, shasum or sha256sum.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MANIFEST="${SCRIPT_DIR}/manifest.json"

SOURCE_NAMES=(poppler qpdf safedocs format-corpus pdfbox-testfiles pdfium_tests)
SOURCE_URLS=(
    "https://gitlab.freedesktop.org/poppler/test.git"
    "https://github.com/qpdf/qpdf.git"
    "https://github.com/pdf-association/safedocs.git"
    "https://github.com/openpreserve/format-corpus.git"
    "https://github.com/apache/pdfbox-testfiles.git"
    "https://pdfium.googlesource.com/pdfium_tests"
)
SOURCE_REVS=(
    fd13d2afe11c99cbdc2a87577538446160cdaa07
    007cd91a12f33407b403da68f8610afaf9eefca5
    68f730ab8c39204844112c499c5707b79878533b
    be8d9e968cf857859ef2da032baaaa37252bd977
    0361b5caec12043afd31c1eeaddf3b9aff1387a4
    0c0508abcde2b9a24e6272e80ff87859a4de68ed
)
# Collected destination dir and file-name prefix per source (prefix keeps
# cross-source basenames distinct, as the historical layout does).
SOURCE_DESTS=(poppler qpdf safedocs format-corpus pdfbox pdfium)
SOURCE_PREFIXES=(poppler qpdf safedocs preserve pdfbox pdfium)

TEMP_DIR=""
cleanup() { [[ -n "$TEMP_DIR" ]] && rm -rf "$TEMP_DIR" || true; }
trap cleanup EXIT

sha256_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

# Clone one source at its pinned revision into $1.
clone_pinned() {
    local dest=$2 idx=$3
    local url="${SOURCE_URLS[$idx]}" rev="${SOURCE_REVS[$idx]}"
    git clone --quiet "$url" "$dest"
    git -C "$dest" checkout --quiet "$rev" 2>/dev/null || {
        # --quiet checkout can miss the object on shallow clones of a
        # non-head revision; fetch it explicitly.
        git -C "$dest" fetch --quiet origin "$rev"
        git -C "$dest" checkout --quiet FETCH_HEAD
    }
    [[ "$(git -C "$dest" rev-parse HEAD)" == "$rev" ]] || {
        echo "ERROR: ${SOURCE_NAMES[$idx]} is not at pinned revision $rev" >&2
        return 1
    }
}

# Copy every *.pdf of a cloned source into $2 as ${prefix}_${basename}.
# Sources contain duplicate basenames in different subdirectories; the
# historical last-writer-wins made the population order-dependent. A
# collision is therefore resolved deterministically by folding the source
# subpath into the name; a second collision even with the path is fatal.
collect_pdfs() {
    local source_dir=$1 target_dir=$2 prefix=$3
    mkdir -p "$target_dir"
    local count=0
    while IFS= read -r -d '' pdf; do
        local basename target rel
        basename=$(basename "$pdf")
        target="${target_dir}/${prefix}_${basename}"
        if [[ -e "$target" ]]; then
            rel="${pdf#"$source_dir"/}"
            rel="${rel%/*}"
            rel="${rel//\//_}"
            target="${target_dir}/${prefix}_${rel}_${basename}"
            if [[ -e "$target" ]]; then
                echo "ERROR: unresolvable collision for ${prefix}_${basename} in ${source_dir}" >&2
                return 1
            fi
        fi
        cp "$pdf" "$target"
        count=$((count + 1))
    done < <(find "$source_dir" -name '*.pdf' -print0 | sort -z)
    echo "    Collected ${count} PDFs from ${prefix}"
}

# Verify the corpus tree against manifest.json. Exit status is the answer;
# differences are printed with their kind.
verify_manifest() {
    [[ -s "$MANIFEST" ]] || { echo "ERROR: no manifest.json at $MANIFEST" >&2; return 1; }
    python3 - "$SCRIPT_DIR" "$MANIFEST" <<'PY'
import hashlib, json, os, sys

root, manifest_path = sys.argv[1], sys.argv[2]
manifest = json.load(open(manifest_path))["files"]

def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

actual, bad = {}, []
for dirpath, _dirnames, filenames in os.walk(root):
    for name in filenames:
        if name.lower().endswith(".pdf"):
            rel = os.path.relpath(os.path.join(dirpath, name), root)
            actual[rel] = digest(os.path.join(dirpath, name))

missing = sorted(set(manifest) - set(actual))
extra = sorted(set(actual) - set(manifest))
mismatch = sorted(r for r in set(manifest) & set(actual) if manifest[r] != actual[r])
for r in missing:   print(f"  MISSING {r}")
for r in extra:     print(f"  EXTRA   {r}")
for r in mismatch:  print(f"  SHA     {r}")
print(f"manifest: {len(manifest)} files | tree: {len(actual)} files | "
      f"missing: {len(missing)} extra: {len(extra)} sha-mismatch: {len(mismatch)}")
sys.exit(1 if (missing or extra or mismatch) else 0)
PY
}

# Populate every source directory from the pinned revisions.
populate_all() {
    local work base=$1
    local i
    for i in "${!SOURCE_NAMES[@]}"; do
        local name="${SOURCE_NAMES[$i]}"
        echo "  [source ${i}] ${name} @ ${SOURCE_REVS[$i]}"
        work="${base}/${name}"
        if [[ -d "${T3_SRC_CACHE_DIR:-}/$name/.git" ]]; then
            echo "    reusing ${T3_SRC_CACHE_DIR}/$name"
            (cd "${T3_SRC_CACHE_DIR}/$name" && git checkout --quiet "${SOURCE_REVS[$i]}" 2>/dev/null \
                || { git fetch --quiet origin "${SOURCE_REVS[$i]}" && git checkout --quiet FETCH_HEAD; })
            [[ "$(git -C "${T3_SRC_CACHE_DIR}/$name" rev-parse HEAD)" == "${SOURCE_REVS[$i]}" ]] \
                || { echo "ERROR: cached ${name} not at pinned revision" >&2; return 1; }
            work="${T3_SRC_CACHE_DIR}/$name"
        else
            clone_pinned "$name" "$work" "$i"
        fi
        SOURCE_WORK[$i]="$work"
    done
}

MODE=${1:-ensure}

case "$MODE" in
    --verify)
        echo "=== T3 verify against manifest ==="
        verify_manifest
        echo "T3 corpus matches manifest"
        ;;
    --generate-manifest)
        echo "=== T3 manifest generation (pinned revisions) ==="
        base=$(mktemp -d); TEMP_DIR="$base"
        declare -a SOURCE_WORK=()
        populate_all "$base" "${!SOURCE_NAMES[@]}"
        stage="${base}/staging"
        for i in "${!SOURCE_NAMES[@]}"; do
            collect_pdfs "${SOURCE_WORK[$i]}" "${stage}/${SOURCE_DESTS[$i]}" "${SOURCE_PREFIXES[$i]}"
        done
        python3 - "$stage" "$MANIFEST" "${SOURCE_NAMES[*]}" "${SOURCE_URLS[*]}" "${SOURCE_REVS[*]}" <<'PY'
import hashlib, json, os, sys

stage, out = sys.argv[1], sys.argv[2]
names = sys.argv[3].split()
urls = sys.argv[4].split()
revs = sys.argv[5].split()

def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

files = {}
for dirpath, _dirnames, filenames in os.walk(stage):
    for name in filenames:
        if name.lower().endswith(".pdf"):
            rel = os.path.relpath(os.path.join(dirpath, name), stage)
            files[rel] = digest(os.path.join(dirpath, name))

manifest = {
    "sources": {n: {"url": u, "rev": r} for n, u, r in zip(names, urls, revs)},
    "files": dict(sorted(files.items())),
}
with open(out, "w") as f:
    json.dump(manifest, f, indent=1)
    f.write("\n")
print(f"  {len(files)} PDFs -> {out}")
PY
        echo "manifest regenerated; review the diff before committing"
        ;;
    ensure|"")
        echo "=== T3 Stress Corpus Download (pinned) ==="
        if verify_manifest >/dev/null 2>&1; then
            echo "T3 corpus already matches manifest.json"
            exit 0
        fi
        echo "T3 corpus does not match manifest.json; repopulating from pinned sources"
        base=$(mktemp -d); TEMP_DIR="$base"
        declare -a SOURCE_WORK=()
        populate_all "$base" "${!SOURCE_NAMES[@]}"
        for i in "${!SOURCE_NAMES[@]}"; do
            rm -rf "${SCRIPT_DIR:?}/${SOURCE_DESTS[$i]}"
            collect_pdfs "${SOURCE_WORK[$i]}" "${SCRIPT_DIR}/${SOURCE_DESTS[$i]}" "${SOURCE_PREFIXES[$i]}"
        done
        verify_manifest
        echo "T3 corpus repopulated and verified against manifest.json"
        ;;
    *)
        echo "usage: $0 [--verify|--generate-manifest]" >&2
        exit 2
        ;;
esac
