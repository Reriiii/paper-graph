# Feature Specification: Topic Evidence Graph

**Feature Branch**: `003-topic-evidence-graph`  
**Created**: 2026-12-14  
**Status**: Ready for planning  
**Input**: Build a local, interactive evidence graph, cited paper comparisons, and graph-assisted Chat for papers already in a topic.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Inspect why papers are connected (Priority: P1)

A researcher opens a topic graph, selects a paper, and sees its immediate connections grouped by relationship. They select a connection and inspect the material behind it, such as a citing sentence or the entries two papers share in their bibliographies. They can open the original passage when the app has located it.

**Why this priority**: Researchers can verify what each connection represents and decide which papers to read together.

**Independent Test**: Open a topic with a direct citation, a shared-reference pair, a similarity link, a manual annotation, and an isolated paper. Select papers and links using a pointer and keyboard, then verify the relationship labels, supporting material, and navigation.

**Acceptance Scenarios**:

1. **Given** a paper with visible neighbors, **When** the researcher selects it, **Then** the graph highlights that paper and its immediate connections, dims unrelated papers, and lists its visible neighbors by relationship. Clearing selection restores the topic overview.
2. **Given** a direct citation with a located citing passage, **When** the researcher selects the link, **Then** the inspector identifies which paper cites the other, shows the citing text and reference entry, and opens the passage on request.
3. **Given** two topic papers with the same identifiable bibliography entry, **When** the researcher selects their shared-reference link, **Then** the inspector shows the number of distinct shared works and the entries from both papers. An outside work can appear in these entries while every graph node remains a topic paper.
4. **Given** a similarity link or manual annotation, **When** the researcher opens its inspector, **Then** the app identifies the relationship type and shows available source excerpts or the user's note, with a clear indication when source evidence is unavailable.
5. **Given** a topic with hidden links, manual notes, and pinned papers, **When** its connections are refreshed after a paper is added or removed, **Then** the graph reflects current membership and retains the applicable visibility edits, notes, and pins.

---

### User Story 2 - Compare two papers and ask Chat (Priority: P2)

A researcher chooses two papers in the graph and opens a side-by-side comparison or starts a conversation scoped to those papers. The comparison makes it easy to check methods, datasets or study populations, evaluation measures, and findings against the source text.

**Why this priority**: The researcher can turn a graph connection into a concrete research question and verify both sides of a comparison.

**Independent Test**: Select two ready papers, including a pair without a graph link. Open Compare evidence and Chat, verify the exact two-paper scope, open cited cells, and check the display of missing fields.

**Acceptance Scenarios**:

1. **Given** two ready papers in the topic, **When** the researcher selects both papers or opens a connection between them and chooses Compare evidence, **Then** the comparison identifies both papers and shows their methods, datasets or populations, measures, and findings side by side.
2. **Given** a reported finding with relevant source text, **When** the researcher opens the cell citation, **Then** it shows the stored passage from the paper represented by that cell. If the available material cannot support a cell, the comparison marks the evidence as unavailable.
3. **Given** two studies that use different datasets or evaluation conditions, **When** the comparison presents their findings, **Then** it shows the conditions available in the sources and limits any judgment about agreement or disagreement to comparable findings.
4. **Given** two ready graph papers and a previously used conversation with different sources, **When** the researcher chooses Ask Chat about these papers, **Then** a new conversation opens with exactly the two selected sources visible before the first message is sent.
5. **Given** one selected paper has no ready text or has left the topic, **When** the researcher attempts either action, **Then** the app identifies the unavailable paper and explains what the researcher can do with the remaining selection.

---

### User Story 3 - Retrieve evidence using topic connections (Priority: P3)

A researcher asks how two topic papers relate or whether a paper's finding applies under a particular condition. Chat can consult local graph links to find passages it might otherwise miss and lets the researcher verify the passages it used.

**Why this priority**: Graph cues may improve cross-paper questions. Their value can be measured against the current search before researchers rely on them by default.

**Independent Test**: Run graph-assisted and baseline retrieval on the same held-out topic questions with identical evidence budgets. Include a direct citation, a comparison requiring both papers, a strong but irrelevant neighbor, an inaccessible source, and an unanswerable question. Verify source selection, answer coverage, and citation links.

**Acceptance Scenarios**:

1. **Given** a relationship question about an identified paper, **When** graph-assisted retrieval is used, **Then** Chat can consider its local citing passage and relevant passages from a bounded set of immediate neighbors in the conversation's source scope. The answer links to passages that support its statements.
2. **Given** a strongly linked paper outside the conversation scope or a neighbor whose passages do not address the question, **When** Chat retrieves evidence, **Then** neither supplies evidence for the answer.
3. **Given** a question that asks for both papers' findings, **When** the available passages support only one side or neither side, **Then** Chat states what it could establish and identifies the unsupported side or says the topic sources provide insufficient evidence.
4. **Given** a missing or unavailable graph, **When** the researcher asks a question, **Then** Chat can still retrieve passages using the current keyword and semantic search within the selected sources.
5. **Given** the graph-assisted variant misses the release criteria for evidence coverage, source scope, or citation quality, **When** its evaluation is reviewed, **Then** Chat defaults to the current retrieval behavior.

### Edge Cases

- An empty topic shows how to add a source. A selected paper with no connections shows its details and an empty neighbor list.
- Several relationship types can connect the same two papers. Each type is independently discoverable and inspectable.
- Duplicate entries for a shared work count once. Ambiguous references stay unlinked until a reliable match is available.
- A bibliography match can exist without a located in-text passage. The inspector shows the available entry and indicates that the citing passage is unavailable.
- If a source is removed or reprocessed, an unavailable passage location is labeled as such. Generated material derived from an invalidated passage is withheld until supported by current source text.
- If a generation provider is unavailable, users can still inspect the local graph, stored references, and any valid saved evidence. Model-assisted comparisons and Chat explain the service failure.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The graph MUST derive its nodes and relationships from locally stored papers, passages, references, or annotations for the active topic. Every node MUST be a member of that topic. Bibliography evidence MAY identify works mentioned in topic papers.
- **FR-002**: The graph MUST make direct citations, shared references, text similarity, and manual annotations distinguishable by labeled relationship type. Directional citations MUST identify the citing and cited papers.
- **FR-003**: The graph MUST support pointer and keyboard selection of papers and relationships, immediate neighbor highlighting, a clickable grouped neighbor list, and return to the full topic overview.
- **FR-004**: The connection inspector MUST show the source material available for each relationship, its origin as stored or user-authored material, and a link to the applicable source location when available. Unavailable evidence MUST have an explicit state.
- **FR-005**: A shared-reference link MUST require at least one reliably matched stored work identifier in both bibliographies. The link MUST report the number of distinct shared works and allow inspection of the supporting entries from each paper.
- **FR-006**: Similarity and manual annotations MUST be presented as related text and researcher annotations, respectively. A statement about agreement, disagreement, or qualification MUST apply to a specific claim and cite the passages that establish it. A claim whose evidence cannot establish its relationship MUST be shown as uncertain or unavailable.
- **FR-007**: The topic graph MUST continue to support filters, pins, manual link changes, and existing visibility controls. Refreshing computed links MUST preserve applicable manual edits and pins, exclude papers that leave the topic, and keep suppressed links out of visible results until restored.
- **FR-008**: Users MUST be able to select any two ready papers in the same topic for Compare evidence or Ask Chat about these papers. Selecting an eligible connection MUST offer the same actions for its endpoints. If either paper is unavailable, the action MUST identify why.
- **FR-009**: Compare evidence MUST display both papers with comparable fields for methods, datasets or populations, measures, and findings. Each populated cell MUST cite a passage from its paper. Missing evidence MUST have a visible state, and cross-paper judgments MUST cite comparable conditions when available.
- **FR-010**: The graph's Chat action MUST start a new conversation with exactly the two papers selected and show that source scope before the user sends a question.
- **FR-011**: For citation, relationship, and cross-paper comparison questions with identified in-scope papers, graph-assisted retrieval MUST start from the current passage search, consider up to three additional ready papers immediately connected to an identified paper, and rank candidate passages against the question. It MUST operate within the conversation's source scope and respect hidden and removed links.
- **FR-012**: Chat MUST cite the source passages for grounded claims and provide a path from the answer to those passages. When adequate evidence is unavailable for part or all of the question, Chat MUST identify the gap. Chat MUST continue to work through the current retrieval path when graph cues are unavailable.
- **FR-013**: Before turning on graph-assisted retrieval by default, the feature MUST compare it with the current retrieval on the same fixed, held-out questions using an equal evidence context budget. Default activation requires meeting SC-004 and SC-005.
- **FR-014**: The app MUST treat stored passages, bibliography text, and annotations as source data. When processing those sources, Chat MUST preserve the user-selected scope and take instructions and action authorization from the application and the user.

### Key Entities *(include if feature involves data)*

- **Topic paper** — A paper included in the active topic, with metadata and a readiness state for passage-backed actions.
- **Paper connection** — A typed relationship between two topic papers, with direction where applicable, available evidence, and visibility.
- **Connection evidence** — One or more stored passages, matched bibliography entries, or user annotations associated with a connection. A located passage includes its source paper and location.
- **Paper comparison** — Two topic papers and corresponding evidence fields. Each field has source passages or a visible missing-evidence state.
- **Conversation source scope** — The set of ready topic papers the user allows Chat to use.
- **Retrieval evaluation case** — A fixed question with allowed papers, expected supporting passages or expected refusal, and outcome criteria.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In desktop and keyboard-only walkthroughs, a researcher can open an available citing passage from the topic graph by activating at most three controls. The connection type is visible before opening the passage.
- **SC-002**: In the evaluation topic, all annotated direct and shared-reference examples display the expected source records, duplicate bibliography entries count once, and every visible paper is a topic member.
- **SC-003**: For all tested comparisons and graph-started chats, both selected papers appear in the scope. Every populated comparison cell opens a passage from the correct paper and all unsupported test cells show missing evidence.
- **SC-004**: Across a fixed set of at least 12 local questions covering factual lookup, citation relations, comparisons, misleading neighbors, and unanswerable questions, graph-assisted retrieval recovers at least one additional expected passage on a cross-paper question at the same evidence context budget. It matches or exceeds baseline passage coverage for direct factual questions and appropriate refusals for unanswerable questions. Factual questions that the baseline answers correctly still receive correct answers.
- **SC-005**: Across all release evaluation cases, every response citation comes from an allowed topic paper and opens its stored passage. The percentage of citations that support the accompanying statement matches or exceeds the baseline in a manual review.

## Assumptions

- The first release includes interactive link inspection, exact-match shared references, and graph-launched comparison and Chat. The retrieval pilot allows up to three neighbors per question and follows the measured release criteria above.
- The graph uses papers already in the topic and the bibliographies and passages already stored with them. External paper discovery and collection-wide knowledge extraction are beyond this feature's scope.
- The initial shared-reference signal uses exact stored identifiers such as DOI, arXiv ID, or OpenAlex work ID. Identifier coverage varies by paper and determines which overlaps the inspector can show.
- The existing comparison and Chat capabilities are available for ready papers. Missing text and generation availability affect which actions can run, and the graph can still display available local evidence.
- Topic graph filters affect the visible view. The visible source selection in Chat defines the allowed sources for retrieval.
