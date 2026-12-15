# Release 6 structured evidence retrieval

## User stories

- Ask a numeric comparison and receive the relevant rows with their original column headings, table caption, and page citation.
- Inspect difficult visual evidence with its labels and values in context.

## Requirements

Keep the existing keyword and vector retrieval. Preserve page-local table context. Never assign values to columns when the layout is ambiguous. Benchmark the original SnapNTell table and survey chart separately.

## Success criteria

The original SnapNTell question returns 71,980 with evidence from original PDF page 5. The survey question returns Oman with the correct source association. Keep automated regressions offline.
