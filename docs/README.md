# Documentation

The project overview is in the [root README](../README.md). This directory
contains guides, plans, and recorded validation.

| Directory | Contents |
| --- | --- |
| [architecture](architecture/) | Architecture and dependency decisions. |
| [benchmarks](benchmarks/) | Benchmark protocols and results, including [5.7.0 text extraction evidence](benchmarks/extraction-5.7.0/README.md). |
| [migration](migration/) | Migration guides. |
| [plans](plans/) | TDD plans and historical implementation traces. |
| [releases](releases/) | Release notes. |
| [reports](reports/) | Reviews, investigations, and validation summaries. |
| [site](site/) | Documentation site content. |

The [issue #882 decoding plan](plans/2026-11-19-issue-882-jbig2-ccitt-complete-decoding-tdd.md)
records the implementation now merged into `develop`, including its validation
evidence and remaining codec limitations. Older plans record their original
work; their opening status notes indicate when an implementation was
subsequently merged or when external validation remains pending.

Historical reports and manifests may name captured `.log` files. These logs
were removed from the current tree on 2026-11-21. The manifests describe the
files present at the time of each report; use `git show <commit>:<path>` to
inspect an old capture from a commit that contains it.
