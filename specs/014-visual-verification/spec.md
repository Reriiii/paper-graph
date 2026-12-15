# Release 8 visual source verification and numeric reasoning

## User stories

- Ask an explicit page-directed counting question about a photograph or image in a PDF. The app checks the original embedded image with an optional localhost vision model and cites the inspected region. Ambiguous sources, ambiguous images, invalid results, and conflicting observations produce an abstention.
- Ask for the percentage-point difference between two named countries in one recovered chart series. The app shows both values, computes the result in Rust, and cites the original page.
- Open the image shown to the vision model from the citation reader. Existing citations still open normally.

## Acceptance

- Verify a correct, region-linked count on an original MMLongBench-Doc PDF through ordinary upload and chat. Establish a text-only comparison and test at least one refusal path.
- Verify chart arithmetic and citation on a real benchmark PDF. Keep existing quality on the pinned 11-question control.
- Keep vision optional and local. Decline when the question lacks an unambiguous source, page, or usable region. Run offline fixtures and workspace quality gates.

Direct visual embedding retrieval and unrestricted chart and vector-figure interpretation are research scope. This release compares targeted original-image retrieval with the existing text path and keeps structured chart interpretation where document extraction already recovers reliable values.
