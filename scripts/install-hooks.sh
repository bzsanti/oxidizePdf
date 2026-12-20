#!/usr/bin/env bash
#
# Install Git hooks for oxidizePdf. Run this once after cloning.
#
# Hooks live in the tracked .githooks/ directory; activation is one git config line,
# so hook updates land through normal code review instead of rotting per-clone.
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

cd "$REPO_ROOT"

if [ ! -d .githooks ]; then
    echo "❌ Error: .githooks/ not found (run from inside the oxidize-pdf repository)"
    exit 1
fi

chmod +x .githooks/*
git config core.hooksPath .githooks
echo "✅ Git hooks activated: core.hooksPath = .githooks"

if [ -f .git/hooks/pre-commit ] && [ -x .git/hooks/pre-commit ]; then
    echo "⚠️  A personal pre-commit hook exists in .git/hooks; it is inactive while"
    echo "   core.hooksPath points at .githooks. Copy it to .githooks/ to keep it."
fi

echo ""
echo "📋 .githooks/pre-push will check, in well under a minute and without CI minutes:"
echo "   1. Checker contract tests (scripts/test_docs_hygiene.py)"
echo "   2. English-only prose across the whole tree"
echo "   3. Content boundaries (client data, machine paths, secrets, bulk blobs,"
echo "      run-output drops) on files changed against origin/develop"
echo ""
echo "💡 To bypass temporarily: git push --no-verify"
echo "💡 To disable: git config --unset core.hooksPath"
echo ""
echo "🎉 Setup complete! Happy coding!"
