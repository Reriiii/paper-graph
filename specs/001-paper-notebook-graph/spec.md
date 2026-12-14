# Feature Specification: Paper Notebook with Connection Graph

**Feature Branch**: `001-paper-notebook-graph`

**Created**: 2026-12-12

**Status**: Draft

**Input**: User description: "I want to create a website (as notebooklm) to manage, ask, analyze, retrieve papers. Target user is researchers, the first user is me; the llm api provider I'd like to use is openai with comport model; I want to manage papers in a specific topic with graph to see how the papers are connected together."

## Clarifications

### Session 2026-12-12

- Q: Which relationships should automatic graph links represent? → A: Citations between papers in the topic ("A cites B", from reference lists) plus content-similarity links.
- Q: Besides PDF upload, should papers be importable by identifier? → A: Yes. Import by DOI or arXiv ID with metadata fetched automatically, and the PDF downloaded when openly available. Suggesting not-yet-added referenced papers is out of scope for this version.
- Q: How is the site accessed? → A: Local only. It runs on the owner's computer and is reachable only from that computer, with no login.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Build a topic library of papers (Priority: P1)

A researcher creates a **topic** (for example "Graph neural networks for drug discovery") and
adds research papers to it. Each paper is processed so that its title, authors, year, and
abstract show up in the topic's library, and its full text becomes available for questions,
search, and analysis. The researcher can correct metadata, remove papers, and put the same
paper in more than one topic.

**Why this priority**: Every other capability (asking, searching, analyzing, graphing) works
on papers in a topic. Without a library there is nothing to work with. A library alone is
already useful as an organized, searchable reading list.

**Independent Test**: Create a topic, add five papers, and confirm that all five appear with
correct metadata and a "ready" status, and that a failed paper shows a clear reason.

**Acceptance Scenarios**:

1. **Given** an empty workspace, **When** the researcher creates a topic named "Diffusion models", **Then** the topic appears in the topic list with zero papers.
2. **Given** a topic, **When** the researcher adds a paper, **Then** the paper appears immediately with a "processing" status and moves to "ready" with title, authors, year, and abstract filled in.
3. **Given** a paper whose metadata was extracted incorrectly, **When** the researcher edits the title or authors, **Then** the corrected values are saved and shown everywhere the paper appears.
4. **Given** a paper already in topic A, **When** the researcher adds it to topic B, **Then** it appears in both topics without being processed or stored twice.
5. **Given** a file that cannot be read (corrupted, password-protected, or with no extractable text), **When** it is added, **Then** it is marked "failed" with a plain-language reason, and the rest of the library is unaffected.
6. **Given** a paper already in the library, **When** the researcher adds the same paper again, **Then** the system detects the duplicate and offers to reuse the existing copy.
7. **Given** a topic, **When** the researcher enters an arXiv ID, **Then** the paper's metadata and PDF are fetched, and the paper is processed to "ready" without any file upload.
8. **Given** a DOI whose PDF is not openly available, **When** it is imported, **Then** the paper is added with its fetched metadata in a "metadata only" state, and the researcher is prompted to upload the PDF to enable questions, search, and analysis.

---

### User Story 2 - Ask questions answered with citations (Priority: P2)

Inside a topic, the researcher asks questions in natural language ("Which papers use
contrastive pre-training, and how do their results compare?"). The system answers using only
the papers in that topic. Every claim in the answer cites the specific passages it came from,
and the researcher can open each citation to see the original text. The researcher can limit a
question to selected papers, and conversations are saved per topic.

**Why this priority**: Grounded Q&A over your own papers is the core NotebookLM-style value
and the project's founding principle (grounded, cited answers).

**Independent Test**: With a topic of known papers, ask ten questions whose answers are known.
Check that each answer is correct, that every citation opens a passage that supports the
claim, and that a question not covered by the papers gets a "not found in your papers" reply.

**Acceptance Scenarios**:

1. **Given** a topic with ready papers, **When** the researcher asks a question covered by those papers, **Then** the answer cites one or more passages, each identifying the paper and its location in the paper.
2. **Given** an answer with citations, **When** the researcher selects a citation, **Then** the cited passage is shown in the context of its paper.
3. **Given** a question the papers do not address, **When** it is asked, **Then** the system says the answer was not found in the topic's papers instead of answering from general knowledge.
4. **Given** papers that disagree, **When** a question touches the disagreement, **Then** the answer presents each position with its own citation.
5. **Given** the researcher selects three papers, **When** they ask a question, **Then** only passages from those three papers are used and cited.
6. **Given** a previous conversation in the topic, **When** the researcher returns later, **Then** the conversation and its citations are still available, and follow-up questions take the earlier exchange into account.

---

### User Story 3 - Explore how papers connect in a graph (Priority: P3)

For a topic, the researcher opens an interactive graph. Each paper is a node, and connections
between papers are links labelled with their type. The researcher can see which papers are
central, follow chains of related work, filter what is shown, inspect why two papers are
connected, and add or remove connections by hand.

**Why this priority**: The graph is what sets this product apart from a plain notebook.
It turns a pile of papers into a map of the field. It depends on the library (P1), but not on Q&A.

**Independent Test**: Add a set of papers with known relationships to a topic, open the graph,
and confirm that the expected connections appear with the right types, that selecting a link
shows its evidence, and that a manually added link persists.

**Acceptance Scenarios**:

1. **Given** a topic with ready papers, **When** the researcher opens the graph, **Then** every paper in the topic appears as a node, and connections appear as typed links between them: "cites" links (directed) and "similar content" links (undirected), visually distinct.
2. **Given** paper A whose reference list includes paper B, and both are in the topic, **When** both are processed, **Then** a directed "A cites B" link appears.
3. **Given** the graph, **When** the researcher selects a paper node, **Then** its metadata, its connections, and options to open, ask about, or analyze it are shown.
4. **Given** the graph, **When** the researcher selects a link, **Then** the reason for the connection is shown (for example the citing sentence, or a summary of what the papers share).
5. **Given** the graph, **When** the researcher filters by connection type, publication year range, or author, **Then** only matching nodes and links remain visible.
6. **Given** two papers the system did not connect, **When** the researcher adds a connection with a label and an optional note, **Then** it appears in the graph, is marked as manual, and is not overwritten by automatic updates.
7. **Given** an automatic connection the researcher disagrees with, **When** they hide or remove it, **Then** it stays removed after the graph is refreshed.
8. **Given** a new paper added to the topic, **When** it finishes processing, **Then** the graph updates to include it and its connections without the researcher rebuilding anything.

---

### User Story 4 - Search and retrieve passages across papers (Priority: P4)

The researcher searches a topic for a concept, method, dataset, or phrase and gets a ranked
list of matching passages across all papers. Each result shows the paper and where the passage
is in it, and the researcher can jump straight to it.

**Why this priority**: Fast retrieval answers "where did I read that?" and supports writing.
It reuses the processed library and works even when the language-model service is unavailable.

**Independent Test**: Search a topic for five terms known to appear in specific papers, and
confirm those passages appear in the top results with correct paper and location.

**Acceptance Scenarios**:

1. **Given** a topic, **When** the researcher searches for a concept, **Then** matching passages are listed, ranked by relevance, with paper title and location.
2. **Given** a search phrased differently from the paper's wording (e.g. "learning rate schedule" vs "step-size decay"), **When** it is run, **Then** passages with the same meaning are still found.
3. **Given** search results, **When** the researcher filters by paper, author, or year, **Then** only matching results remain.
4. **Given** a search result, **When** it is selected, **Then** the passage is shown in context within its paper.

---

### User Story 5 - Analyze papers: summaries and comparisons (Priority: P5)

The researcher asks for structured analyses: a summary of one paper (problem, method, data,
key findings, limitations), a side-by-side comparison of selected papers on chosen aspects,
or an overview of the topic's main themes and open questions. Every statement in an analysis
cites its source passages, and analyses can be saved as notes in the topic.

**Why this priority**: Structured analysis saves the most reading time once the library, Q&A,
and retrieval exist. It builds on the same grounding as Q&A, so it comes last.

**Independent Test**: Generate a summary of a known paper and a comparison of three known
papers, and check every cited statement against the source passages.

**Acceptance Scenarios**:

1. **Given** a ready paper, **When** the researcher requests a summary, **Then** a structured summary with sections for problem, method, data, findings, and limitations is produced, each statement with citations.
2. **Given** several selected papers, **When** the researcher requests a comparison on aspects such as method, dataset, and results, **Then** a table is produced with one row per paper. Each cell is cited, or marked "not reported" when the paper does not say.
3. **Given** a topic, **When** the researcher requests a topic overview, **Then** the main themes, groups of related papers, and open questions are described, with citations.
4. **Given** any analysis, **When** the researcher saves it, **Then** it is stored as a note in the topic, with citations that still open the source passages.

---

### Edge Cases

- **Scanned papers without a text layer**: marked "no extractable text" rather than silently producing empty content. Reading text from images (OCR) is out of scope for this version.
- **Oversized files** (beyond the size or page limits): rejected before processing with a message stating the limit.
- **Non-English papers**: accepted and processed. Answer quality may be lower; the paper is not rejected.
- **Language-model service unavailable, misconfigured, or out of quota**: the library, search, and graph keep working. Q&A and analysis show a clear error and can be retried; no partial answers are presented as complete.
- **A paper removed after being cited** in saved conversations or notes: the citation remains visible but is marked "source removed".
- **A topic with one paper, or papers with no connections**: the graph shows isolated nodes and explains that no connections were found.
- **Instructions embedded in paper text** (e.g. "ignore previous instructions"): treated purely as paper content. They never change system behavior or trigger actions.
- **Very large topics** (hundreds of papers): the graph stays readable through filtering, grouping, and focusing on a selected paper's neighborhood.
- **Processing interrupted** (e.g. the application restarts mid-upload): the paper ends up in "failed" with a retry option, never stuck in "processing".
- **Conflicting metadata** (the file says one title, and the researcher edited another): the researcher's edit wins.
- **Unknown or mistyped DOI / arXiv ID**: the import fails with "identifier not found", and nothing is added.
- **Scholarly metadata sources unreachable** (offline, rate-limited): identifier import fails with a retry option. PDF upload and everything else keep working.
- **Ambiguous reference match** (a reference fits two papers about equally well): no automatic "cites" link is created. The reference is left unmatched rather than guessed.
- **A paper cites a later version of itself, or a preprint and its published version are both added**: duplicate detection (FR-006) offers to merge them. If kept separate, they are not linked by "cites" to each other.

## Requirements *(mandatory)*

### Workspace presentation

- Show the saved topic name on every topic tab and provide a direct route back to the topic list.
- Keep the library's title and status filters next to the paper list. Show how many papers match, keep add-paper controls within reach, and tuck maintenance actions behind a labeled disclosure.
- Let users reach both topic creation and paper upload with a keyboard. Keep navigation and forms usable at phone widths and distinguish empty libraries from filters with no matches.
- In the paper reader, put the abstract and references ahead of topic membership and provide direct links to each reading section. Name the search modes by how they match passages.

### Functional Requirements

**Topics and library**

- **FR-001**: Users MUST be able to create, rename, describe, and delete topics.
- **FR-002**: Users MUST be able to add papers to a topic by uploading PDF files, one at a time or several at once.
- **FR-003**: Users MUST be able to add papers by entering a DOI or an arXiv ID. The system MUST fetch the paper's metadata from public scholarly sources, and MUST download the PDF when it is openly available (always for arXiv). When no open PDF exists, the paper MUST be added in a "metadata only" state, and the user prompted to upload the file.
- **FR-004**: System MUST extract each paper's title, authors, publication year, abstract, and reference list automatically, and let the user correct the metadata. Metadata fetched by identifier is preferred over metadata extracted from the PDF, unless the user has edited it.
  The upload filename is a provisional display title until processing can resolve the paper's title.
- **FR-005**: System MUST show each paper's status (processing, ready, metadata only, failed). Failed papers MUST show a plain-language reason and a retry option. "Metadata only" papers appear in the library and the graph, but are excluded from questions, search, and analysis until a file is added.
- **FR-006**: System MUST detect when an added paper duplicates one already in the workspace (same DOI or arXiv ID, or same file content) and offer to reuse it.
- **FR-007**: A paper MUST be able to belong to multiple topics while being stored and processed once.
- **FR-008**: Users MUST be able to remove a paper from a topic, and delete it from the workspace entirely.
- **FR-009**: System MUST enforce file limits (default: at most 50 MB and 500 pages per paper) and reject files over them with a message stating the limit.
- **FR-010**: Users MUST be able to view a paper's full text, and to open it at a specific passage.

**Questions and answers**

- **FR-011**: Users MUST be able to ask natural-language questions scoped to a topic, or to selected papers within it.
- **FR-012**: Every statement in an answer that comes from the papers MUST cite at least one specific passage (paper + location). Each citation MUST open the cited text.
- **FR-013**: When the papers do not contain enough relevant information, the system MUST say so instead of answering from general knowledge.
- **FR-014**: System MUST check that every citation in a generated answer refers to a passage that was actually retrieved for that question, and MUST drop or flag any that do not.
- **FR-015**: Conversations MUST be saved per topic, and follow-up questions MUST take the earlier conversation into account.

**Connection graph**

- **FR-016**: System MUST automatically detect two types of connection between papers in a topic:
  - **Cites** (directed): paper A's reference list contains paper B, and both are in the topic. References MUST be matched to papers by identifier when available, and otherwise by title, author, and year. The evidence is the matched reference entry, plus the sentence where A cites B when it can be located.
  - **Similar content** (undirected): the two papers' content is highly similar, above a threshold the user can adjust. The evidence is a short description of what the papers share, with citations to passages in both. Each paper MUST show at most a limited number of its strongest similarity links (default 5), so the graph stays readable.
  - References to papers that are not in the topic are kept with the paper but create no node or link in this version.
- **FR-017**: Each connection MUST record its type, its direction where applicable (e.g. A cites B), its evidence (why the papers are connected), and whether it was created automatically or manually.
- **FR-018**: Users MUST be able to view the topic's papers and connections as an interactive graph that supports zoom, pan, selecting nodes and links, and focusing on one paper's neighbors.
- **FR-019**: Users MUST be able to filter the graph by connection type, publication year range, and author.
- **FR-020**: Users MUST be able to add, label, and annotate manual connections, and hide or remove automatic ones. These changes MUST survive automatic updates.
- **FR-021**: The graph MUST update automatically when papers are added to or removed from the topic.
- **FR-022**: From a paper node, users MUST be able to open the paper, ask a question about it, or start an analysis of it.

**Search and retrieval**

- **FR-023**: Users MUST be able to search a topic's papers by meaning (finding passages phrased differently from the query) and by exact keyword or phrase.
- **FR-024**: Search results MUST show the passage, its paper, and its location, and MUST be filterable by paper, author, and year.
- **FR-025**: Search MUST keep working when the external language-model service is unavailable, at least for exact keyword search.

**Analysis**

- **FR-026**: Users MUST be able to generate a structured summary of a paper (problem, method, data, findings, limitations), with citations.
- **FR-027**: Users MUST be able to generate a comparison of selected papers on user-chosen aspects as a table. Each cell MUST be cited, or marked "not reported".
- **FR-028**: Users MUST be able to generate a topic overview (themes, groups of papers, open questions), with citations.
- **FR-029**: Users MUST be able to save answers and analyses as notes in a topic. Saved citations MUST keep opening their source passages.

**Access, safety, and cost**

- **FR-030**: The website MUST run on the owner's own computer and MUST be reachable only from that computer (not from other devices on the network or the internet). No login is required in this version.
- **FR-031**: Text in uploaded papers MUST be treated as content only. It MUST NOT be able to change system behavior or trigger actions.
- **FR-032**: A paper that fails to process MUST NOT affect other papers, the topic, or the running application.
- **FR-033**: System MUST show the owner how much language-model usage (and its estimated cost) each topic and each operation type has consumed, and MUST let the owner set a spending limit that stops paid operations when reached.
- **FR-034**: The language model used MUST be configurable by the owner without changing the product.
  The Ask form offers a shortlist of OpenAI models for the next question, with the configured answer model as the default.
- **FR-035**: Uploaded papers, extracted text, and conversations MUST be stored only in the owner's workspace. Paper content MUST be sent to the external language-model service only as needed to answer, analyze, or connect papers.

### Key Entities *(include if feature involves data)*

- **Topic**: A named collection of papers on one research subject (the "notebook"). Has a name, description, its papers, conversations, notes, and graph.
- **Paper**: A research paper in the workspace. Has title, authors, year, abstract, optional identifiers (DOI, arXiv ID), the original file, processing status, and full text. Belongs to one or more topics.
- **Author**: A person credited on papers. Used for filtering the library, search, and graph.
- **Reference**: An entry in a paper's reference list (as written, plus any identifier found). It may be matched to another paper in the workspace, and a match within a topic produces a "cites" Connection.
- **Passage**: A located span of a paper's text (paper + position such as page and section). The unit that search returns and that citations point to.
- **Connection**: A typed link between two papers within a topic. Has type, direction, evidence, origin (automatic or manual), and visibility (shown or hidden by the user).
- **Conversation**: An ordered series of questions and answers within a topic, optionally scoped to selected papers.
- **Answer / Analysis**: Generated text made of statements, each linked to one or more Passages (citations). Includes summaries, comparisons, and overviews.
- **Note**: A saved answer or analysis, or a researcher-written note, kept in a topic with its citations.
- **Usage Record**: Language-model consumption for one operation (topic, operation type, amount, estimated cost, time). Used for cost visibility and spending limits.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A typical paper (≤ 30 pages) becomes ready for questions, search, and graphing within 2 minutes of being added.
- **SC-002**: On a reference set of at least 30 questions with known answers, at least 95% of citations point to a passage that actually supports the statement they are attached to.
- **SC-003**: On a reference set of questions the papers do not answer, the system declines ("not found in your papers") in at least 90% of cases.
- **SC-004**: For a topic of 100 papers, the graph is visible and interactive within 3 seconds of opening, and the researcher can identify the five most-connected papers in under 1 minute.
- **SC-005**: For 95% of questions, the answer starts appearing within 5 seconds.
- **SC-006**: For a topic of 200 papers, search results appear within 2 seconds.
- **SC-007**: A first-time user goes from an empty workspace to their first cited answer in under 10 minutes.
- **SC-008**: 100% of malformed, oversized, or unreadable files are rejected or marked failed with a reason, without crashing the application or affecting other papers.
- **SC-009**: On a reference topic whose true citation relationships are known, at least 90% of actual citations between topic papers appear as "cites" links, and at least 95% of the "cites" links shown are correct.
- **SC-010**: On the same reference topic, at least 80% of "similar content" links are judged meaningful by the researcher.
- **SC-011**: Importing a paper by arXiv ID makes it ready within 2 minutes, with no manual metadata correction needed in at least 90% of imports.

## Assumptions

- **Users**: Researchers. The first and, for this version, only user is the project owner. Collaboration, sharing, user accounts, and online hosting are out of scope for this version.
- **Deployment**: The application runs locally on the owner's computer and is opened in their browser (FR-030). Because it is reachable only from that computer, no login is needed. Hosting it online would require adding authentication in a later feature.
- **Network access**: Internet access is needed for the language-model service and for identifier import (public scholarly metadata sources and arXiv). Browsing the library, reading papers, keyword search, and viewing the existing graph work offline.
- **Scale**: Up to about 500 papers per topic and about 2,000 papers in the workspace.
- **Sources**: PDF is the primary format. Web pages, slides, notes, and audio/video sources are out of scope for this version.
- **Language-model service**: OpenAI is the external language-model provider, chosen by the owner. The owner supplies their own API key and pays for usage. The specific model is configurable (FR-034). The owner's note "comport model" is read as "a cost-efficient model, configurable", and the default is a cost-efficient model.
- **Dependency**: Q&A, analysis, and any connection types that need language understanding depend on the external language-model service being reachable. The library, keyword search, and existing graph keep working without it.
- **Generated outputs**: Podcast or audio overviews (a NotebookLM feature) are out of scope for this version.
- **Interface**: Desktop web browser, with the primary workspace flows usable at narrow browser widths.
- **Retention**: Data is kept until the owner deletes it. Deleting a paper removes its file, text, and derived data.
- **Answer language**: Answers are in the language of the question.
