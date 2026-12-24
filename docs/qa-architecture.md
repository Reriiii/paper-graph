# Decision 001 · Grounded answers in Paper Graph

**Status** Partially implemented in [Paper Graph v0.5.0](paper-graph-core.svg).
The interactive flow below records what ships. The later design and evaluation
criteria also cover work that remains experimental.
See the [paired study](../specs/021-verified-evidence/architecture-review.md)
for the decision evidence and ceilings on reusing saved answers.

The [interactive QA proposal in Vietnamese](qa-pipeline.vi.md) applies this
decision to v0.3.0 traces and proposes controlled latency and quality checks.
See [039 measurements](../specs/039-unify-chat-evidence/results.vi.md) and
[040 results](../specs/040-route-chat-evidence/results.vi.md) for the implemented subset and remaining gaps.
The [table and figure investigation](qa-tables-figures.vi.md) traces two AirQA
failures back to PDF layout and compares the original chart with its source data.
The [041 regression report](../specs/041-recover-pdf-evidence/results.vi.md)
describes how chat uses positioned table cells and calibrated vector series before
calling a visual reader. Existing PDFs need reprocessing to gain those passages.

## Interactive chat in v0.5.0

The [system diagram](paper-graph-core.svg) connects the PDF worker, storage
and chat. The [025–029 experiments](../specs/029-evidence-diagnostics/results.md)
use a separate evaluation policy. Their extra review loops run only when an
experiment requests them.

```mermaid
flowchart TD
    S[PDF worker] --> T[Text, OCR, rows, chart series and numbered equations]
    T --> U[Replace passages and retain identical same-paper named vectors]
    U --> C
    A[Question and selected sources] --> B[Start timer and check scope, budget and source version]
    B --> C[Check local evidence including comparisons and exact captions]
    C -->|Verified document result or refusal| Z[Recheck sources and save]
    C -->|Targeted image with verifier enabled| V[Require two matching observations]
    V -->|Verified| Z
    C -->|Needs retrieval| E[Resolve Auto choices and check index]
    E -->|Standard chat| D[Standard retrieval and validation]
    D --> Z
    E -->|Ready index| F[FTS5 and cosine via reciprocal rank fusion]
    E -->|No ready index| W[Keyword fallback]
    F -->|Ordinary multi-paper| M[Protect strong semantic matches]
    F -->|Other scopes| G[Single paper, graph or comparison policy]
    M --> X[Optional rerank and semantic blend]
    G --> Y[Optional rerank]
    W --> Y
    X --> D2[Select passages and preserve row groups]
    Y --> D2
    D2 --> R{One direct fact in a complete paper?}
    R -->|Yes| H[Focused reader up to 12 excerpts]
    R -->|No| K[Full reader up to 32 excerpts]
    H --> P{Reader result}
    K --> P
    P -->|Abstain| Z
    P -->|Open or grep on first read| I[Search authorized snapshot for new evidence]
    I -->|Found| K
    I -->|Missing| N[Withhold answer]
    P -->|Claim| Q[Check reader IDs and calculation]
    Q -->|Complete proof fits| J[Review claim with cited peers and linked evidence]
    Q -->|Incompatible rows or proof over ten excerpts| N
    J -->|First review requests a literal| I
    J -->|One correction available| K
    J -->|Approved| Z
    J -->|Rejected without recovery| N
    N --> Z
```

The diagram describes ordinary chat. Graph pairs use their own preflight.
Search can show keyword results while vector indexing is pending. A stalled
automatic NVIDIA indexing batch pauses background retries. Users can retry
index preparation explicitly. Chat Auto uses an index only when it covers
the selected papers. With `bge_cohere = true`, Auto prefers BGE-M3 and
Cohere. In that configuration, Cohere may receive scoped passages even
on keyword fallback. See [routing and costs](configuration.md#retrieval-in-chat).

In ordinary multi-paper retrieval, the two search lists contain up to
50 candidates each. With reranking enabled, up to 24 candidates are scored.
Strong vector matches can keep slots before that cutoff and re-enter the
final order alongside reranked passages. The first result stays first.
The graph and detailed comparison paths retain their own ordering.
When several papers compete for the first prompt, the reader can keep
the first three prose passages and share the remaining space among later
passages. Grouped rows stay intact. A clipped passage can shift toward
matching terms without changing excerpt identifiers.

The [36-paper evaluation](../specs/048-adaptive-retrieval/results.vi.md)
found a matching paragraph in 84 of 103 top-ten lists. Only 79 first
prompts retained one. Keeping Cohere's order on the same candidate pool
also reached 79 prompts, with more complete coverage in that sample.

Local comparisons require a complete paper and can abstain. A numbered equation
can bring adjacent text from its page. The interactive reader and reviewer share
at most one recovery. New single-paper turns can reuse one positive review for
60 seconds if the entire request, schema and source revision still match. The
server retains that packet in memory until replacement, lazy expiry or shutdown.
It still validates citations and checks the source snapshot before saving.

The optional image verifier prefers loopback. In NVIDIA mode, configuring
`KAGGLE_VISION_URL`, `KAGGLE_VISION_MODEL` and `KAGGLE_INFERENCE_KEY`
permits sending an image or page and the question to that HTTPS endpoint.
With neither verifier configured, NVIDIA Super can inspect images only when
the server explicitly enables `PAPER_GRAPH_NVIDIA_VISION=1`. See
[model configuration](configuration.md) and [042 measurements](../specs/042-intelligent-document-rag/results.vi.md).

For supported teacher and student questions, the local resolver checks the named
table, explicit role statements and each comparable column. A tie or conflicting
winner blocks a local answer. For generated comparisons, the server first checks
reader IDs against its visible excerpts. It then includes compatible peer rows,
or nearby printed evidence for a referenced table, before review and saving.
Adjacent excerpts can restore the beginning of a split quoted list. Unstructured
numbers still require review. See the [043 regression report](../specs/043-verify-table-comparisons/results.vi.md).

Labelled table rows stay together across prompt trimming and citation validation.
Figure and chart captions identify text only. Every generated claim requires
review. Explicit agent evaluations keep their separate policy.

The [NVIDIA model allocation proposal](nvidia-qa-design.md) applies these
boundaries to the current agent, with experiments for recovery and review.

## Comparing selected papers in 044

Ask “Which method in Table 2 has the highest accuracy?” to rank a named
column in one paper. Use the printed column label, including units. For
“In each paper, which panel in Figure 3 has the lowest mean?” select exactly
two papers. Each ranking uses its own complete indexed body. Results are
reported separately with links to the winning and competing rows or panels.
The comparison does not establish that the papers used the same test protocol.

The local table path checks consistent headers and percent notation. The
chart path checks distinct panel names, one legend, equal point counts and
the expected panel count. Missing peers, ties, inconsistent units or a proof
larger than ten excerpts block publication. These checks cannot detect every
row omitted by PDF extraction.

In interactive NVIDIA review, each cited table is looked up within its paper.
Explicit requests covering both papers require support from both. The reviewer
receives the original claim and its peer evidence with source-specific markers.
For a one-excerpt yes/no answer it also sees the adjacent excerpts in that
passage. For a ranking over unstructured numbers it sees contiguous numeric
fragments in the same passage. The saved citations match this expanded set.
These checks cannot reconstruct missing column labels or a separate caption.
See the [044 evaluation protocol](../specs/044-answer-reliability/evaluation.md).

## Decision

Keep a modular Rust application and one request coordinator. Each question part
declares what would support an answer. The coordinator collects a bounded set of
sources, readers propose facts, and a verifier checks them before publication.
Run calculations in Rust. Preserve the existing prose capability for explanations.
A new provider, reranker or layout reader must fit these interfaces.

A question can request both an exact result and an explanation. Process each
part against the same authorized document scope and turn budget. A broad topic
or an open-ended prompt cannot authorize an unverified numerical conclusion.

```mermaid
flowchart TD
    Q[Question and source selection] --> A[AskService owns scope and budget]
    A --> N[Requirements for each part]
    N --> S[Scoped retrieval or bounded section scan]
    S --> B[Group evidence and assign stable source markers]
    B --> R[Read text, table cells or original regions]
    R --> V{Check evidence and coverage}
    V -->|Complete operands| E[Execute a typed operation in Rust]
    V -->|Supported prose| C[Claims with source references]
    E --> C
    V -->|Recoverable gap, one retry left| S
    V -->|Insufficient or conflicting| G[Keep supported parts and record gaps]
    G --> P[Revalidate current sources in transaction]
    C --> P
    P --> O[Render checked content and citations]
```

## Stable boundaries

The following names describe internal responsibilities. They introduce no new
public API, database migration or service in this decision.

| Owner | Takes → returns | Invariant |
|---|---|---|
| [AskService](../crates/notebook/src/ask.rs) | Question, scope, prior turn → requirements and budget | Owns retries, deadline, privacy, and cancellation for the entire turn. Never widen a user's selection. |
| [Extract](../crates/extract/src/pdf.rs), [ingest](../crates/ingest/src/chunk.rs), store | Source → current passages and available structural metadata | Preserve canonical text, physical page and original location. Record missing structure as unknown. |
| [Search](../crates/search/src/hybrid.rs) | Authorized scope and retrieval request → candidates and coverage | Enforce ready source and topic filters first. Scores rank candidates and do not prove facts. |
| [Notebook](../crates/notebook/src/prompt.rs) | Candidates → immutable evidence batch | Admit required headers and values together. Prompt, preview and validation share one marker map. |
| Readers behind [existing model traits](../crates/llm/src/traits.rs) | Batch and requirements → proposed evidence selections | Untrusted output may select supplied IDs and exact spans. It cannot choose a new scope, issue SQL or run tools. |
| Notebook verification | Selections and evidence → supported claims or typed gaps | Re-read values, verify constraints, compute with checked operators and carry provenance into every result. |
| [Conversation store](../crates/store/src/conversations.rs) | Checked claims and snapshots → persisted turn | Revalidate scope and current sources in one transaction before emitting answer text. |

### Minimum internal records

- **Requirement** holds the question span, answer kind, operation, ordered roles,
  population, period, units, comparison direction and coverage requirement. Keep
  the original wording. Parse simple forms locally. A model may propose a typed
  interpretation when needed, subject to validation and the same call budget.
  Do not require a separate model planner for every turn.
- **Evidence reference** carries the current paper and passage IDs, extraction
  revision or content identity, physical page range, exact span in canonical text
  or region in its declared coordinate system. Printed labels are separate.
  OCR boxes inside an embedded image require its image identity and transform
  before they can be interpreted as page coordinates.
- **Candidate fact** links a value to witnesses for the entity, relation, unit,
  scale, period and qualifying headers. Interpret multiple values in one sentence
  as separate bindings. Store the literal and the normalized value together.
  Distinguish printed text, OCR, visual interpretation and derived values.
- **Checked result** contains supported parts, citations for all inputs, the
  operation when applicable and any unresolved constraints. Generate the UI
  explanation and short benchmark answer from this same result. Avoid parsing
  an answer back out of the rendered explanation.

### Three proof requirements in the same turn

| Question | Sufficient support | What blocks a complete answer |
|---|---|---|
| Lookup or calculation | Matching subject and qualifiers for every ordered operand, supported by the same relevant header or explicit compatible relations | Conflicting witnesses, missing units, mismatched periods, ambiguous column, unsupported operator |
| Count, exhaustive list, maximum, absence | A closed scope such as a complete table or named section with both boundaries, continuous rows and a decision for each record | Top-k hits alone, missing pages, ambiguous identities, unseen rows or truncated evidence |
| Explanation or synthesis | Each material assertion linked to relevant passages, with uncertainty and disagreement visible. Compare papers only on compatible data, split, method, metric and units | A citation ID alone cannot establish entailment. Missing support on one side blocks a comparative conclusion |

For exhaustive operations, a printed total with the exact requested scope may
directly answer a lookup. Otherwise scan the eligible bounded section outside
the model window. Track all records and deduplicate overlap by position before
resolving identities. If evidence for the full set cannot be checked and cited
within current limits, return supported examples explicitly marked incomplete
or abstain. Never report the count of retrieved passages as the total.

## How a turn behaves

1. Reuse FTS5 and vector retrieval. Rank passages and pages, then expand relevant
   records with nearby labels, captions and headers. Confirm structural continuity
   before joining. A physical neighbor is a candidate, not a join key.
2. Reuse native PDF content first. For sparse or image-dependent evidence, use
   configured OCR, captions and region or page inspection under limits. On a PDF
   with no searchable text, surface the unavailable reading capability when
   required. No implicit cloud fallback. Index visual embeddings only after
   a matched comparison justifies their cost.
3. Bound candidates, extracted bytes, tokens, image pixels, inference calls,
   time and paid usage. Preserve the current ten-source and 192 KiB prompt caps.
   Also reserve space for instructions, history and output against the provider's
   token window. Byte limits alone cannot guarantee an 8,192-token context fits.
4. Prefer verified local operations when all inputs are available. Otherwise use
   one constrained reading call where supported. Validate schema and semantics
   independently. A provider without structured output may return literal
   evidence spans for the same checks. Treat source text as data.
5. On a missing label, operand or malformed binding, permit one recovery attempt
   shared across all parts. Seek genuinely new evidence or a narrower supported
   selection. Pin previously accepted markers. Stop on ambiguous scope,
   exhausted budget, unresolved conflict or a repeated failure. Never retry
   a failed calculation by asking for an unrestricted prose answer.
6. Distinguish unavailable extraction, missing evidence, unsupported operation,
   invalid binding, conflict, abstention and operational error internally.
   Keep private drafts out of chat and logs. A revoked source invalidates
   the dependent claim. The existing [store check](../crates/store/src/passages.rs)
   verifies live text and page membership. For visual claims require the current
   original region and revision as well. A text placeholder cannot verify a pixel.

## Research and alternatives

| Evidence | Design consequence | Limit of the evidence |
|---|---|---|
| [TAT-QA](https://aclanthology.org/2021.acl-long.254/) combines text spans and selected table cells with symbolic operations. [FinQA](https://aclanthology.org/2021.emnlp-main.300/) provides annotated numerical programs. | Start with typed operands and a small, auditable operator set. | Financial tasks do not establish open-ended scientific QA quality. |
| [AGGBench](https://arxiv.org/abs/2602.01355) studies aggregation that requires complete collection. | Define a coverage check before counts and exhaustive lists. | A bounded local scan can still fail on incomplete OCR. |
| [ViDoRe v3](https://arxiv.org/abs/2601.08620) studies localization and visual retrieval. [MMDocRAG](https://arxiv.org/abs/2505.16470) reports that adding images can hurt some open models. | Preserve original regions and measure visual retrieval separately from reading. | No blanket assumption that a small local reader improves with more images. |
| [MAGE-RAG, Table V](https://arxiv.org/pdf/2606.15906) reports competitive results from neighbor expansion. [An Empirical Study of VLM Pipelines](https://arxiv.org/pdf/2609.29933) finds that agent gains depend on the reader and benchmark. | Start with bounded expansion and one recovery. Compare against a stronger reranker before adding a dynamic agent. | These are preprint results with different readers. The local graph currently describes papers and cannot substitute for layout structure. |
| [QASPER](https://aclanthology.org/2021.naacl-main.365/) links research questions to supporting evidence. [ALCE](https://aclanthology.org/2023.emnlp-main.398/) evaluates answer and citation quality separately. | Keep cited prose and evaluate claim support and completeness separately from numerical accuracy. | Exact span matching does not prove a paraphrase. Human support audits remain necessary. |
| [SLM-MUX](https://proceedings.iclr.cc/paper_files/paper/2026/hash/77b874452cdb52ea04c15b33122969e9-Abstract-Conference.html) selects complementary small models and scales inference. | Keep provider substitution possible. Test multiple readers only on identical evidence and total budgets. | The small selection ceiling in our study applies only to the two archived pipelines, not to SLM-MUX or new models. |

### Architecture review

Two independent proposals from the same model family converged on a per-turn
evidence contract. No other vendor was available for cross-review. The first
proposal supplies the coordinator, immutable batches and typed gaps. The second
adds a bounded scan with explicit completeness checks. The resulting decision
adds provider-specific token limits, separate visual provenance and one source
of truth for export and display.

| Option | Coverage and grounding | Cost and migration | Decision |
|---|---|---|---|
| Continue adding direct handlers | Easy to verify individual cases, no shared completeness rule | Cheap per case, repeated orchestration | Retain as adapters during migration |
| Mandatory planner and autonomous agent | May find dispersed evidence, decisions depend on reader capability | More calls and uncertain latency on local hardware | Experiment only after a bounded baseline |
| Persist all inferred facts during ingestion | Enables scans but locks in extraction errors and schema assumptions | Re-indexing and migration when interpretation changes | Store source structure, derive facts per turn |
| One coordinator with typed evidence and bounded scans | Explicit coverage and per-claim support, still sensitive to reader errors | Reuses existing modules and allows incremental replacement | Adopt |

## Migration and release checks

1. **Measure before switching.** Freeze the current commit, models, scorer,
   budgets and a document-level development split. Treat the previously inspected
   public examples as regression cases. Reserve new papers and question templates
   for blind evaluation. Include single-paper, cross-paper and follow-up questions.
   Record per-stage reasons and evidence IDs in public benchmark runs only.
2. **First vertical slice.** Shadow the existing [count comparison](../crates/notebook/src/count_difference.rs)
   and [growth verifier](../crates/notebook/src/verified.rs) on identical batches.
   Start with lookup, signed difference, percentage-point difference and relative
   change. Check units, decimal scale, rounding, operand direction and zero
   denominators. Use written regression cases for full sentences with several
   numeric fields. Keep old behavior selectable per operation until parity.
3. **Complete sets.** Add exhaustive counting and lists only after section
   boundaries and row coverage are observable. Keep a separate limit on scanned
   records. Introduce a versioned source-location index only if current passage
   offsets cannot recover the necessary structure. Invalidate it on reprocessing.
4. **Images and synthesis.** Add adaptive page reading and matched cross-paper
   evidence behind the same interfaces. Preserve existing graph scope, dialogue
   and prose checks. Remove each legacy branch when its replacement passes.
   Revert an experiment by disabling its reader or operator without rewriting
   other stages or reprocessing all papers.

### Falsification plan

Use a paired diagnostic on development documents. Keep the reader, token budget,
questions and scorer constant. Human-selected evidence is available only in
diagnostic arms. Never supply reference answers or gold page IDs at production time.

| Contrast | Change one input | Action if it helps |
|---|---|---|
| A → B | Replace production retrieval with a human-selected complete excerpt or image crop | Improve extraction, localization and grouping |
| B → C | Present the same facts as labeled records, without adding missing values | Improve layout reconstruction and fact binding |
| C → D | Reuse the same selected operands, compare generated arithmetic with Rust execution | Expand the tested operator family |
| Draft → publication | Replay identical proposals through each verifier and exporter | Fix proven false rejections or lost fields while preserving negative controls |
| Reader substitution | Repeat B and C with a stronger reader at recorded cost | Change the reader if errors remain despite complete evidence |

Report eligible cases, answerable score, correct refusal rate, unsupported published
claims, claim-level citation precision and coverage, complete operand recall, list
item precision and recall, document failures, p50/p95 latency, tokens and memory.
Score matched streams and the whole cohort separately. Use paired intervals by
PDF or connected paper group. Audit disagreements blind to configuration and
permit valid alternative evidence. Track changed exports separately.

**Proposed release rule.** Before seeing holdout results, fix a primary metric
for each operation family and service budgets for each device. Require no
scope breaches or stale citations on adversarial checks, no newly unsupported
answers on the reviewed negative controls, and a positive lower bound on the
paired 95% interval for the target quality improvement. Keep the existing path
when evidence is inconclusive. Check prose and cross-paper quality separately
before widening rollout. These are proposed engineering gates, not measured gains.

**Reopen the core decision** only if a necessary task cannot express its evidence
or completeness requirement, a source identity cannot survive validation, or a
controlled alternative repeatedly wins on unseen documents under equal support
and resource constraints. A single missed question triggers a stage diagnosis
and regression case. It does not justify a new architecture.
