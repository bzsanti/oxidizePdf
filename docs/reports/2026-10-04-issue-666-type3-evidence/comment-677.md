Follow-up link to #666 (font interpretation, Unicode, text and spacing batteries).

When implementing the #677 recovery, keep a reusable synthetic fixture that lets #666 verify that the split preserves the extracted text and ActualText when present, per page and in the requested order. Include ActualText explicitly in the shared fixture if the current minimal case does not contain it.

#677 remains responsible for safe structural reconstruction, parent mappings, references, ambiguity rejection and absence of partial outputs. #666 covers the observable conservation of text/ActualText; it does not absorb the structural repair nor is it blocked by #677 unless an extraction failure is detected. Main relation of this defect: #621.
