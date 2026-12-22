Follow-up link to #677 (recovery of tagged split without /StructParents, related to #621).

The reconstruction of tagged structure, parent mappings, references and atomic publication belongs to #677. The intersection with #666 is a shared regression: verifying that splitting the PDF preserves the extracted text and ActualText when present, with per-page results and a verifiable order.

Once the #677 fixture/correction is available, reuse it from the #666 contracts for that conservation. This does not widen #666 into the whole structural repair, nor does it make #677 a blocker for closing it, unless a failure appears in the extraction contracts. Keep both issues linked when implementing that test.
