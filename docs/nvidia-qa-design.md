# NVIDIA models for grounded answers

**Experimental implementation • 19 December 2026**

The [public evaluation runner](../specs/028-evidence-routing/quickstart.md)
now supports evidence replay, draft-blind verification, Lightning lookups,
Decision shadow and directed routing, and optional Parse guidance.
The [pilot protocol](../specs/028-evidence-routing/protocol.md) separates
the diagnostic from the two-paper comparison. The [results](../specs/028-evidence-routing/results.md)
support keeping the web configuration on audited Super. The diagram describes
the target architecture.

This proposal extends [Decision 001](qa-architecture.md). It assigns model roles
inside the existing Rust application. It changes no running configuration.

**Decision.** Keep Super responsible for scientific interpretation. Test Lightning
as the first worker for a specific missing fact. Give Decision a narrow advisory
role when several evidence sources are available. Remove its power to approve
drafts from the proposed path. Keep the experimental reviewer for comparison.

## Why change the division of work?

In [19 matched questions](../specs/027-decision-reviewer/routing-study.md),
the Decision reviewer used 44 Super calls and 19 checks. Archived Adaptive v2 used
50 Super calls. The combined count grew from 50 to 63 and Answer F1 fell from
54.53 to 45.05. All 11 direct approvals happened on quick drafts. Two questions
consumed 17 Super calls and ten rewritten searches before ending in refusal.
The current traces do not establish whether the right evidence survived retrieval.

Start with **the effect of a search on the missing fact**. Verify whether the
evidence identifies the correct subject before deciding how much answer text to
generate. A smaller model has to earn each extra call.

## Turn design

```mermaid
flowchart TD
    Q[Question and authorized sources] --> S[AskService owns scope, budget and cancellation]
    S --> H[FTS5 and Embed 8B]
    H --> R[Rerank 8B and preserve source locations]
    R --> A[Super reads evidence and proposes cited claims or gaps]
    A -->|Candidate claims| V[Verify requested role, coverage and cited support]
    V -->|Clear support| P[Validate references and source revision in Rust]
    V -->|Ambiguity or conflict| B[Blind evidence check without draft]
    A -->|Missing fact| G[Identify gap and available operations]
    B -->|New fact or conflict| A
    B -->|Still missing| G
    G -->|Several viable operations| D[Decision 8B ranks allowed options]
    G -->|One viable operation| T[Prepare scoped operation]
    D --> T
    T -->|Needs text arguments| L[Lightning proposes query or arguments]
    L --> X[Rust validates and executes operation]
    T -->|Arguments already known| X
    X -->|Text search| H
    X -->|Authorized original page| I[Parse for layout or Super VL for visual facts]
    I -->|Verified page evidence| A
    X -->|New local evidence or calculation| A
    G -->|No productive lead| F[Super reports supported parts and unresolved gaps]
    F --> P
    P --> O[Answer, partial answer or insufficient evidence]
    S -->|Service or deadline failure without recovery| E[Technical failure]
```

Arrows show available transitions. The coordinator retains the same turn,
scope, progress record and deadline throughout. In the first trial the normal
successful path still uses Super draft plus review. It pays no routing overhead.
The optional Decision step starts in shadow mode and cannot affect the answer.

### Roles and limits

| Owner | Responsibility | Limit |
| --- | --- | --- |
| Rust coordinator | Keep authorized source IDs and revision, control tool access, validate citations, perform checked arithmetic and commit results | No keyword-based verdict on scientific correctness |
| [Embed 8B](https://build.nvidia.com/nvidia/nemotron-3_5-embed-8b) and [Rerank 8B](https://build.nvidia.com/nvidia/nemotron-3_5-rerank-8b/modelcard) | Retain lexical and semantic retrieval. Rank candidate passages for each question or missing fact | A relevance score cannot establish a claim. Preserve the hybrid order on rerank failure and flag degraded retrieval |
| [Super VL 120B A12B](https://build.nvidia.com/nvidia/nemotron-3.5-super-vl-120b-a12b/modelcard) | Interpret the question, distinguish target from baseline, reason across papers, read complex visual evidence, reconcile conflicts and compose cited answers | A previous draft cannot count as evidence. Keep deep reasoning available for difficult turns |
| [Lightning 30B A3B](https://build.nvidia.com/nvidia/nemotron-3.5-lightning-30b-a3b/modelcard) | Propose a scoped lookup, rewritten query or parameters for an existing tool. Later test blind extraction of witnesses | Cannot publish, refuse, change source scope or execute code. Escalate malformed or unproductive proposals to the existing investigation |
| [Decision 8B](https://build.nvidia.com/nvidia/nemotron-3.5-decision-8b/modelcard) | Choose among supplied evidence operations with the hosted choice interface. Record scores and disagreement | No open-ended arguments, semantic veto, publication permission or global confidence cutoff |
| [Parse](https://build.nvidia.com/nvidia/nemotron-3.5-parse/modelcard) | Optional recovery of page layout, reading order, tables and coordinates when ordinary extraction leaves a gap | An extraction is provisional. Verify the required cell, header and unit against the original. No automatic page sharing |
| Ultra | Preserve the existing user-selectable text model. Evaluate as a separate challenger only if difficult cases remain with complete evidence | No silent model switch or routine extra review call |

Use the existing NVIDIA credential boundary. The hosted [Decision contract](../specs/027-decision-reviewer/contracts/decision.md)
currently implements boolean checks. A ranking trial needs a separate typed
choice decoder and a menu of allowed action IDs. Use the hosted systemone
route. The [Parse endpoint](https://build.nvidia.com/nvidia/nemotron-3.5-parse/apireference)
accepts a rendered image. Verify its response formats and availability on a
synthetic page before enabling any real page workflow.

## Evidence and answer contract

1. **Source identity.** Carry paper, passage, extraction revision and exact start
   and end in canonical text through each split. For page evidence keep physical
   page, image identity, coordinate transform, region, header and cell. Keep
   normalized text as a view. Preserve a link to the original for every claim.
2. **Question requirements.** Include the original wording and extract the target,
   requested relation, scope, comparison direction, units and required parts in
   the reader's existing structured response. Allow multiple parts and unknowns.
   Each fact must bind its subject and role to cited spans. A description of a
   competing system cannot identify the proposed system's parser.
3. **Evidence window.** Preserve query ranks, selected IDs and source spans
   before and after reranking and window construction. Prefer coverage across
   requested parts, methods, results and counterevidence. Keep directly related
   headings or neighbors with their value. The current 300-character cuts and
   32-excerpt window are starting parameters to measure. Do not enlarge every
   prompt before measuring which supporting spans were lost.
4. **Extraction state.** Track present, unresolved formula, absent table cells,
   unavailable page and unverified visual per affected span. Only trusted
   extraction metadata or the dataset adapter can mark structural gaps.
   Literal text in a user PDF cannot enable an operation. A missing value may
   justify inspecting a page only when an authorized original exists.
5. **Verification.** Super checks whether cited spans establish each claim for
   the requested subject and whether other visible evidence contradicts it.
   For a disputed role, negative conclusion, conflicting number or omitted
   subgroup, ask a fresh reader a neutral question about that fact without
   showing the draft, previous verdict or confidence. Include an independently
   located excerpt when possible. Compare the returned witnesses with the draft.
   Super resolves differences from the cited evidence. A shared model can
   repeat the same error even with a separate prompt. Test model diversity separately.
   Reuse a completed check on the same question part and unchanged evidence.
   Send unresolved disputes to the gap handler instead of rechecking the same draft.

### What changes on the difficult cases?

| Observation | Required behavior |
| --- | --- |
| `863d8d` approved the comparison system as the parser | Ask which component generates candidates in the proposed method. Search for the component's role and distinguish it from the baseline. Give a supported description if a name is absent |
| `95af7a` confused retrospective evaluation with actual use | Look for who used the system, in which setting and which outcome was measured. Separate practitioner use from a controlled timing study. State the distinction when the evidence warrants it |
| `4d824b` lost a percentage during extraction | Recover the original page when available. On text-only input, preserve a supported direction of change and disclose the missing magnitude. Never print a formula marker as the value |
| `c316d7` asked for a missing count | Distinguish examples and named rule families from an exhaustive count. If a targeted check finds no complete basis, report the missing count and any relevant verified subset |

These are regression cases. Do not put their IDs, answers or paper-specific
search terms into production prompts.

## Search and failure policy

For each gap retain the missing relation, evidence already inspected, operations
tried, their result IDs, and any new witness, contradiction or available page.
The planner may choose local open, section, references, grep, search, reset,
inspect or checked calculation as allowed by the existing tool boundary.

- Execute a fully bound lookup directly. For missing text arguments, trial one
  Lightning call that supplies both operation and arguments. Compare it against
  Decision selecting the operation followed by Lightning only if arguments
  remain unknown. A small model in front of every tool can increase work.
- Suppress an identical operation on unchanged inputs. Paging into new matches
  is a distinct operation. If rewrites keep returning the same coverage, expose
  the remaining alternatives and the unmet fact. The reader can change modality,
  search a different section or request an independent check. A new query string
  alone does not reset progress. Keep source revision, action, evidence IDs
  and gap identity in the progress record.
- Preserve deep investigation while a useful lead and the user's budget remain.
  If there is no actionable lead, return the verified subset with specific gaps,
  or disclose insufficient evidence. A provider timeout, exhausted spend or a
  missing permission is operational information. Never convert it into a claim
  that the paper contains no answer.
- If optional routing fails, fall back to the existing Super path within the
  same deadline. Record elapsed time, retries, HTTP status, model ID and usage
  by role. Meter new clients before app use. Do not assume separate account
  quotas. Preserve cancellation and avoid retrying a cancelled turn.
- Keep PDF rendering local. Require explicit authorization for each cloud
  image capability. Existing page verification consent must not silently
  authorize batch image indexing or a new Parse service. A neighboring page
  is a new disclosure. Preserve the current text-only workflow.

## Where it fits in this repository

| Boundary | Implementation direction for a later feature |
| --- | --- |
| [Search](../crates/search/src/hybrid.rs) and [excerpt selection](../crates/notebook/src/agent/evidence.rs) | Emit stable spans and ordered candidate IDs for instrumented public evaluations. Keep document scope enforcement upstream of ranking |
| [Agent](../crates/notebook/src/agent.rs) and [recovery](../crates/notebook/src/agent/recovery.rs) | Retain AskService as coordinator. Separate action proposals, claim witnesses and review outcomes. Keep the human-visible answer independent of the benchmark formatter |
| [NVIDIA transport](../crates/llm/src/nvidia.rs) and [Decision](../crates/llm/src/nvidia/decision.rs) | Add role-specific, mockable operations. Keep a fixed allowlist of endpoints, payload limits, timeouts and sanitized errors. No arbitrary model-selected URLs or shell commands |
| [Evaluation](../crates/notebook/examples/agentic_eval.rs) and [scoring](../crates/notebook/examples/agentic_score.rs) | Export exact paragraph provenance alongside the legacy mapping. Keep legacy scoring frozen. Store public replay data locally and omit text and drafts from web telemetry |

The [web server](../crates/web/src/main.rs) configures audited Super behavior and
[AskService](../crates/notebook/src/ask.rs) sets no Decision reviewer. The current
`adaptive2` and `recovery` benchmark labels both select audited mode in the
[current runner](../crates/notebook/examples/agentic_eval.rs). Reusing the label
does not reproduce archived v2. Pin the build, settings, prompt and corpus hashes,
model IDs, scorer and checkpoint directory for every comparison.

## Evaluation and rollout

**First implementation milestone.** Add evidence tracing and a replay harness
before changing the serving policy. Record the original question, ranked and
visible evidence IDs, exact offsets, initial draft, approved claims and decision
route on opt-in public fixtures. Keep reference answers and human labels outside
model inputs. Existing logs cannot fully reconstruct those intermediate states.

| Trial | Only change from its control | Acceptance question |
| --- | --- | --- |
| A | Freeze the current Super-only control. Keep archived v2 as historical context | Can the same corpus, scorer, input mode and IDs be reproduced? |
| A1 | Replay the same inputs with role-bound witnesses and targeted blind verification | Do wrong-entity and false-negative answers decrease without increasing unsupported claims or false refusals? |
| C1 | Replace Super's recovery lookup proposal with Lightning on A1 | Does it recover the missing fact with fewer Super and combined calls per resolved gap? |
| C2 | Add Decision in shadow on the identical C1 states, then enable only in a separate arm | Does routing produce more newly supported facts than C1 at comparable total work? |
| V | On a separate authorized image cohort, compare existing Super VL inspection with Parse-assisted inspection | Does exact cell and unit recovery improve with correct page references? |

Score captured proposals against identical evidence before testing end to end.
Use manual review blind to variant for changed claims, refusals and legitimate
alternative citations. Measure evidence recall after extraction, retrieval,
reranking and final packing, then claim support, citation completeness, answer
correctness, false refusal and failure rates. Report denominators, paired scores
on common completions and all-attempt scores. Track supervised evidence gains
per tool call, all model invocations, retries and tokens separately.

Use the 19 questions for debugging only. Pre-register the primary quality metric
and budgets on development data, freeze policy and test on unseen paper groups
with answerable, unanswerable, multi-part, visual and cross-paper cases. Keep
text-only and image-assisted results separate. Apply the [existing release
criteria](qa-architecture.md) including paper-grouped paired uncertainty and
zero scope or stale-citation violations. If evidence for a new role is weak,
leave it disabled. No automatic restart of the paused 200-question job.

## Research basis

- [NVIDIA RAG Blueprint](https://docs.nvidia.com/rag/latest/self-reflection.html)
  separates context relevance and response grounding.
  [Sufficient Context, ICLR 2025](https://research.google/pubs/sufficient-context-a-new-lens-on-retrieval-augmented-generation-systems-2/)
  motivates distinguishing missing evidence from failures to use available evidence.
- [Adaptive-RAG](https://aclanthology.org/2024.naacl-long.389/) motivates choosing
  retrieval effort per question. Paper Graph retains source grounding on every path.
- [Chain-of-Verification](https://aclanthology.org/2024.findings-acl.212/) motivates
  independent verification questions. Our proposed check adds source witnesses.
- [ALCE](https://aclanthology.org/2023.emnlp-main.398/) motivates separate citation
  quality metrics. [QASPER](https://aclanthology.org/2021.naacl-main.365/) supplies
  the paper QA setting. These studies do not establish a win for this model mix.
