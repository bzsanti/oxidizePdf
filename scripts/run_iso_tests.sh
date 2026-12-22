#!/bin/bash
# Full ISO test execution script
# Runs all ISO verification tests and generates reports

set -e

echo "🚀 Starting full ISO test run"
echo "=============================================="

# Change to the project directory
cd "$(dirname "$0")/.."

echo "📍 Working directory: $(pwd)"

# Run ISO verification tests
echo ""
echo "🧪 Running ISO verification tests..."
cargo test --test iso_document_catalog_tests -- --nocapture

# Check updated statistics
echo ""
echo "📊 Updated compliance statistics:"
python3 scripts/update_verification_status.py --stats

# Generate the compliance report
echo ""
echo "📝 Generating compliance report..."
python3 scripts/generate_compliance_report.py --format both --output reports/

# Show a few updated requirements
echo ""
echo "🔍 Status of key requirements:"
echo "Requirement 7.687 (Catalog Type):"
python3 scripts/update_verification_status.py --show 7.687

echo ""
echo "✅ Full ISO test run finished"
echo "📂 Reports generated in: reports/"
echo "🎯 Check the statistics above to see the progress"
