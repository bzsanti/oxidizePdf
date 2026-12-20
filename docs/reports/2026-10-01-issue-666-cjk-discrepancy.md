# #666 — classification of the CJK disagreements with MuPDF

The 31 disagreements of the eighth increment are explained through the official
MuPDF 1.26.10 resources, keeping the pinned Adobe oracle:

- 21 results match their historical CID → Unicode table exactly.
  They include omission of variant selectors, compatibility characters and
  old sequences such as `0.` versus U+1F100.
- Eight cases use absent resources: four of 90pv-RKSJ-V and four of
  UniAKR-UTF16-H. The reader notices identify the missing name.
- Two UniJIS-UTF16-H/V cases use D82CDD32 (U+1B132). It does not appear in the
  historical horizontal map nor in its parent UniJIS-X; MuPDF returns empty text.
  Current Adobe assigns CIDs 12269/12270, whose Unicode interpretation also
  changed relative to the historical tables consulted.

Per-case evidence, URL and SHA-256 of five official sources:
`2026-10-01-issue-666-cjk-discrepancy-evidence/classification.json`.
The full MuPDF files are not redistributed. This classification is not
attributed source by source to Poppler; its output remains recorded.

The test requires the declared Adobe revision, not a version-independent
truth. These differences alone do not invalidate the old tables as an
implementation of an earlier revision. Corrective work must distinguish
coverage updates from decoding failures; not change expectations
to match the reader nor present its results as exact equivalents.
No automatic exceptions are added to the readers gate in this investigation.
