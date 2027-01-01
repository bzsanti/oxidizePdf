# oxidize-pdf Benchmarks

Honest, reproducible benchmarks for oxidize-pdf.

## 📊 Real Metrics (August 2025)

### Parser Performance
- **Corpus**: 759 real PDFs (1.1GB total)  
- **Success Rate**: 98.8% (750/759)
- **Speed**: 42.6 PDFs/second average
- **Breakdown by size**:
  - Small files (<100KB): 80.6 PDFs/sec
  - Medium files (100KB-1MB): 72.7 PDFs/sec  
  - Large files (>1MB): 12.2 PDFs/sec

### Writer Performance 

#### Simple document (2 lines of text/page)
- 100 pages: 4,851 pages/sec
- 500 pages: 12,647 pages/sec
- 1,000 pages: 19,895 pages/sec

*Note: These numbers are for minimal content (2 lines of text per page). 
Performance will be significantly lower with real content.*

## 🚀 Running the Benchmarks

### Parser (PDF reading)
```bash
python3 tools/benchmarks/benchmark_parser.py
```

### Writer (PDF generation)
```bash
python3 tools/benchmarks/benchmark_writer.py
```

## 📋 Results

The benchmarks generate JSON files with detailed results:
- `parser_results.json` - Parser results
- `writer_results.json` - Writer results

## 🎯 Honest Claims vs Previous Ones

| Metric | Previous Claim | Actual Measurement | Status |
|---------|----------------|---------------|---------|
| Parser success rate | 97.2% | 98.8% | ✅ Improved |
| Parser speed | 215 PDFs/sec | 42.6 PDFs/sec | ❌ 5x slower |
| Writer speed | 21,379 pages/sec | ~12,000 pages/sec | ❌ 2x slower |

## ⚠️ Current Limitations

1. **Writer benchmarks** only measure very simple content
2. **Complex PDFs** (with tables, graphics, images) will have lower performance  
3. **Comparisons** with other libraries not yet implemented
4. **Real use cases** require additional benchmarks

## 🔧 Methodology

### Measurement
1. **Multiple iterations**: 3 runs per test
2. **Release builds**: Optimized compilation
3. **Real I/O**: Includes writing to disk
4. **Wall-clock time**: External measurement of the process

### Metrics
- **Runtime**: Total process time
- **Throughput**: PDFs/second or pages/second  
- **Success rate**: Percentage of successes
- **I/O Breakdown**: Generation time vs write time

### Environment
- **OS**: macOS (Darwin 24.6.0)
- **Rust**: 1.85+ optimized
- **Hardware**: Standard development machine

## ✅ What oxidize-pdf does well

- **Reliability**: 98.8% success rate with real PDFs
- **Quality**: Valid PDFs that render correctly
- **Features**: Complete feature set
- **Zero deps**: No external dependencies

## 📈 Performance Reality

- **42.6 PDFs/sec** for parsing is competitive
- **12K pages/sec** for simple generation is respectable
- Real performance likely **comparable** to other Rust libraries
- "Extreme performance" claims were **exaggerated**

## 🧪 Extraction quality gates (#947)

- `corpusgen_gate.py` (`corpusgen_gate_test.py`) scores sealed
  `oxidize-pdf-corpusgen` runs for the enterprise-corpus claim (#948 AC3/AC4),
  sharing `edit_metrics.py`/`gate_common.py`; sealed outputs live in
  `docs/benchmarks/corpusgen-<run>/`.
- `omnidocbench_gate.py` exports/evaluates/summarizes the pinned OmniDocBench v1.0
  extraction run; sealed outputs live in `docs/benchmarks/extraction-<version>/`.
- `non_regression_gate.py` (`non_regression_gate_test.py`) checks a full run against
  `docs/benchmarks/extraction-non-regression.json` — the release baseline of #947 AC4
  (gated: text global/EN/ZH and reading order; fail at +0.01 above baseline, warn at
  +0.003). It is run locally before a release (no CI tag-push benchmark workflow).
- `corpusgen_compare.py` (`corpusgen_compare_test.py`) diffs two corpusgen gate
  records over the same sealed population, verifying
  `(page, cell, artifact_sha256)` identity and `fold_typography` before reporting
  aggregate and per-cell improvements/regressions. It detects changes; release
  floors are still checked by `floors_gate.py`.
- `floors_gate.py` (`floors_gate_test.py`) compares locally produced T7/CUAD and
  corpusgen run summaries against the sealed quality floors in
  `docs/benchmarks/floors-non-regression.json` (#948 release wiring; decision
  2026-12-30: local pre-release validation, no GitHub Actions corpus downloads or
  re-scoring): T7 micro metrics fail below 0.99 (warn within 0.005), corpusgen
  claims fail above their sealed distance/recovery limits. Corpusgen inputs are
  local sealed runs from `oxidize-pdf-corpusgen`; the 10,791-cell gt-expansion
  run (4.7 GB of PDFs) is not published as a GitHub release asset (2 GiB cap).
- `t7_gate.py` (`t7_gate_test.py`) grades the T7 enterprise CUAD native-PDF
  clause-coverage baseline (#948 AC3/AC4), sharing pure metrics through
  `edit_metrics.py` and the exporter handshake through `gate_common.py`
  (`edit_metrics_test.py`, `gate_common_test.py`); sealed outputs live in
  `docs/benchmarks/t7-enterprise-2026-12/`.

## 🎖️ Philosophy

**Honesty over hype. Data over claims. Reliability over marketing.**

These benchmarks replace marketing claims with real, reproducible data developers can trust.
