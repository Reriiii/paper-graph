# Offline CLI

Run `benchmark_prepare MODE INPUT.jsonl NEW_OUTPUT.jsonl [MANIFEST.json]`. UTF-8 files may start with a BOM. Version `paper-graph-eval-v1` is written to each row. Inputs are immutable. Validation or write errors return a nonzero exit. A manifest is required for mmlong. QASPER and Scholar-CS without a manifest retain the legacy interface and are marked cohort_checked=false. Use a manifest for every comparison.

| Mode | Inputs | Behavior |
|---|---|---|
| qasper | Application question_id, predicted_answer and predicted_evidence, or provider id and answer. Manifest contains papers with qas. | Score full application field or first direct provider line. Remove source markers, normalize hyphens, explicit abstentions and leading punctuated yes/no. Preserve evidence and raw text. Reject incomplete provider responses, duplicate IDs and manifest mismatches. |
| scholar | Application raw_answer, citations, case_id, question and outcome, or archived system, case_id and input containing output, docs and ctxs. Manifest lists case_id. | Validate each system separately. Deduplicate repeated named markers with identical documents. Reject conflicting or unknown names, mismatched context arrays and unresolved numeric references. Discard stale grades. |
| scholar-audit | Same as scholar | Allow unresolved numeric references for inspection. Record byte offsets into normalized UTF-8 output and explicit source indices per sentence. Split on newlines or terminal punctuation followed by whitespace. Abbreviations can split incorrectly. No citation inheritance. |
| mmlong | Zero-based index, outcome and answer for answered rows. Manifest is the original samples array. | Reject duplicate and foreign indices. Preserve failure details, add absent rows and separate explicit abstentions. Compare the cleaned first line to the reference literally as a diagnostic only. Do not interpret source text as executable instructions. |

The native runner also writes failure_stage for failed scope lookup, document preparation or question processing. Its report counts answered plus abstained as predictions, with failed and missing tracked separately.
