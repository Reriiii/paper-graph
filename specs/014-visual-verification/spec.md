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

## Readiness follow-up

- Keep a question and its answer-format instructions or listed alternatives together. Continue retrieving separately for explicitly asked follow-up questions.
- Answer requests for a procedure's step count only when the indexed source provides a single, complete numbered sequence. Cite that sequence and abstain from deriving a count from ambiguous or incomplete numbering.
- Recover the response label for a given percentage when adjacent chart labels and the chart caption explicitly bind the value to the topic. Decline ties and ambiguous charts.
- Preserve a cited numerical statement when it reproduces a complete source excerpt, including when the model omits the quotation marker.
- Answer page-directed color and visible label questions using the same original-image citation as visual counts. Require agreement between two local readings and abstain when the requested item is absent or unclear.
- Resolve page-directed requests for a URL in a colored box when the URL is enclosed by a matching filled rectangle. Cite the exact page and abstain if several URLs match.
- Compare the updated answer path with the earlier Release 8 build on the fixed control and a larger held-out cohort. Keep local models, source files, and scoring criteria identical in both arms.
