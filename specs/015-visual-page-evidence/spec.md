# Release 9 visual page evidence

**Feature Branch**: `015-visual-page-evidence`

**Created**: 2026-12-16

## User Scenarios & Testing

### User Story 1 - Read evidence on a PDF page (P1)

A reader names a physical PDF page or a numbered figure, chart, or table in one selected paper. The notebook can answer a short visual question even when the source is drawn as vectors or assembled from multiple images. The citation opens the inspected original page image.

1. Given a paper with a vector figure, ask about a visible property on its page and open the citation.
2. Given a document with a unique numbered caption, ask about the object without specifying its page. The notebook locates the caption in that paper and inspects the corresponding page.
3. Given duplicate location matches, an invalid page, or conflicting readings, the visual path contributes no answer.

### User Story 2 - Keep existing capabilities available (P2)

The feature is available when local vision is configured. Existing PDF upload, reprocess, scoped text QA, structured arithmetic, and image-region citations remain supported. Existing sources acquire the page evidence when reprocessed.

## Requirements

- FR-001. Bind the inspected page to one ready PDF within the user's active source scope.
- FR-002. Resolve explicit physical page numbers and single numbered captions using indexed evidence.
- FR-003. Read short visible facts from the selected page through local vision. Require two agreeing readings and reject absent or malformed output.
- FR-004. Persist the page evidence as a citation and reopen the exact rendered page from that citation.
- FR-005. Bound work and preserve earlier release behavior. Keep deterministic URL and arithmetic paths available.

## Success Criteria

- Verify routing, selected source and page, abstention, renderer bounds, and citation persistence with offline fixtures.
- Check whole-PDF answers through the app and record a prospective paired MMLongBench-Doc pilot that includes figures, charts, and tables. Identify development cases and whether the pilot shows a gain.
- Pass the workspace quality gates and save a reproducible report.
