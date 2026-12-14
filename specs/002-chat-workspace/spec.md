# Feature Specification: Chat Workspace

**Feature Branch**: `002-chat-workspace`  
**Created**: 2026-12-14  
**Status**: Ready for planning  
**Input**: Rework the topic workspace so Sources sits on the left, a working chatbot
occupies the center, and each available research tool is visible on the right.

Opening a topic currently lands in Library. A researcher has to switch to Ask to start a
conversation, then open Notes to discover the analysis actions. The workspace gives each
activity a visible place. It takes its panel organization from the supplied notebook
reference and retains Paper Graph's minimal Graphite, Slate, and Paper palette.
[Google's notebook workspace guide](https://support.google.com/gemininotebook/answer/16206563?co=GENIE.Platform%3DDesktop&hl=en)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Carry on a grounded conversation (Priority: P1)

A researcher opens a topic and sees Chat ready for a message. They can follow the answer
as it arrives, check a cited passage, ask a follow-up, and resume an earlier conversation.

**Why this priority**: Chat is the main working area for questioning and verifying sources.

**Independent Test**: Send two related messages in a topic with ready papers. Verify a
citation, switch conversations, and return to the original thread.

**Acceptance Scenarios**:

1. **Given** an empty conversation with ready sources, **when** the researcher chooses a
   starter question, **then** it fills the editable composer and sending requires a separate action.
2. **Given** generation is available, **when** the researcher sends a message, **then** their turn
   appears immediately, the assistant's progress is visible, and the response appears in the same
   transcript as it arrives.
3. **Given** a completed reply, **when** the researcher opens a citation, **then** they see the
   claim and its supporting passage together. Closing the reader returns focus to that citation.
4. **Given** an existing conversation, **when** the researcher sends a follow-up that refers to
   the preceding turn, **then** the reply uses that context and the conversation's source selection.
5. **Given** separate drafts in two conversations, **when** the researcher switches threads or
   refreshes the topic in the same tab, **then** the appropriate draft returns with each thread.
6. **Given** generation is unavailable or interrupted, **when** the researcher tries to continue,
   **then** Chat explains the state, preserves the draft, and provides access to keyword search.

### User Story 2 - Manage and select sources beside Chat (Priority: P2)

A researcher adds and manages papers in Sources and can see which ready papers will
inform the next reply in a conversation. Source management keeps the current chat and draft available.

**Why this priority**: A researcher can add missing evidence and make the conversation's scope visible.

**Independent Test**: Upload a PDF from the workspace, wait for Ready, select it for a new
conversation, and confirm the composer identifies that selection.

**Acceptance Scenarios**:

1. **Given** a topic workspace, **when** the researcher opens Sources, **then** they can add PDFs
   or import a DOI or arXiv ID, see each paper's status, and access its existing management actions.
2. **Given** a newly added paper becomes Ready, **when** a researcher selects sources for a
   new conversation, **then** the paper is available without refreshing the workspace.
3. **Given** a new conversation, **when** a researcher chooses a subset of sources, **then** the
   composer shows the selection and the first answer uses that scope. Starting with no selection
   uses all ready papers in the topic.
4. **Given** a conversation has started, **when** the researcher adds papers to its selection
   or chooses all ready sources, **then** the same conversation uses the updated scope for future
   replies and retains its earlier citations.
5. **Given** an empty topic or failed upload, **when** the researcher looks at the workspace,
   **then** the available source action or recovery is clear and their draft stays editable.

### User Story 3 - Discover and open research tools (Priority: P3)

A researcher can see every supported research action in Tools. Search passages, Connection graph,
Notes, Summarize paper, Compare papers, and Topic overview each have their own entry point.

**Why this priority**: Researchers can discover an analysis or navigation action while working in Chat.

**Independent Test**: Open each of the six tools from the workspace on desktop and in a narrow
window. Return to Chat with a draft still in place.

**Acceptance Scenarios**:

1. **Given** a wide workspace, **when** the researcher opens a topic, **then** Sources is on the
   left, Chat in the center, and the six named tool entries on the right.
2. **Given** a narrow viewport, **when** the topic opens, **then** Chat appears first. Labeled
   controls give keyboard and touch access to Sources, Tools, and a return to Chat.
3. **Given** a named tool entry, **when** the researcher selects it, **then** the corresponding
   view or analysis controls open for the current topic. Any generation starts after an explicit
   action in those controls.
4. **Given** an active conversation and a draft, **when** the researcher opens a tool and returns
   in the same tab, **then** both are restored.
5. **Given** an existing topic, library, or paper-scoped Ask bookmark, **when** it is opened,
   **then** it leads to its intended topic, source view, or paper-scoped conversation.

### Edge Cases

- With ready papers but insufficient evidence for a question, the chat says what it could not
  establish from the selected sources.
- With a missing key, unavailable provider, or exhausted limit, keep the draft editable and
  make the reason apparent. Keyword search remains available.
- If a source is removed, preserve any saved excerpt in existing citations. Later answers use
  the eligible sources still available within the conversation's scope.
- Long source names, tool labels, and chat messages stay readable in a narrow viewport.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Opening a topic MUST open the workspace with Chat as its primary working area.
- **FR-002**: Sources MUST support adding PDFs, importing by DOI or arXiv ID, opening papers,
  inspecting status and failure recovery, and using the existing metadata and removal controls.
- **FR-003**: Sources MUST let researchers select ready papers before or during a conversation.
  The composer MUST show the selected scope or indicate that all ready papers are in scope.
  Ready status changes MUST appear without a page refresh. A started conversation
  MUST save whether it uses all ready papers or an explicitly selected subset. Only available
  papers within the current scope remain eligible for new answers.
- **FR-004**: Chat MUST provide a labeled composer, distinct researcher and assistant turns,
  visible response progress, starter questions for an empty composer, and controls to start
  or reopen conversations. Selecting a starter question MUST leave sending to the researcher.
- **FR-005**: Chat MUST use conversation context for follow-ups and eligible sources for
  answers. Citations MUST open the supporting passage alongside the original claim, with
  focus restored when the reader closes. When evidence is insufficient, Chat MUST say so.
- **FR-006**: Chat MUST restore the active thread and separate drafts on refresh or navigation
  in the same browser tab. Switching threads, a failed send, and unavailable generation MUST
  preserve unsent messages. A blocked composer MUST explain why it cannot send and link to
  keyword search when generation is unavailable.
- **FR-007**: Tools MUST expose Search passages, Connection graph, Notes, Summarize paper,
  Compare papers, and Topic overview as individually labeled entries. Each entry MUST open
  the relevant tool for the current topic. Opening an analysis entry MUST leave generation
  to an explicit user action.
- **FR-008**: On desktop, Sources, Chat, and Tools MUST appear side by side. At narrow widths,
  labeled keyboard and touch controls MUST provide access to all three within the viewport.
- **FR-009**: Existing topic, source management, conversation, and paper-scoped links MUST
  remain usable. Each tool MUST offer a clear way back to the current topic's Chat.

### Key Entities *(include if feature involves data)*

- **Topic** holds the sources, conversations, and saved research outputs for one workspace.
- **Source** is a paper in the topic with a readiness state and passages that can support answers.
- **Conversation** contains an ordered history of researcher and assistant turns and a source scope.
- **Citation** connects a claim to a passage and carries a saved excerpt.
- **Draft** is an unsent message associated with a saved conversation or an unsent new conversation.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: At 1440 × 900, a first-time reviewer can identify Sources, Chat, and all six
  research tools from their labels without opening another screen. At 390 × 844, each pane
  is reachable with one labeled control and the workspace has no horizontal page scrolling.
- **SC-002**: In a topic with two ready papers, a reviewer can start a scoped conversation,
  send a question and a contextual follow-up, verify a cited passage, and reopen both turns
  from history. Every sampled claim presented as evidence has an opening citation.
- **SC-003**: A reviewer can upload a valid PDF from the workspace and select it within the same
  visit once it reaches Ready. A separate failed upload exposes its specific recovery.
- **SC-004**: All six tool entries open the expected controls for the current topic. After each
  round trip the same thread and exact draft text are present, including after a browser refresh.
- **SC-005**: In the no-key scenario, a reviewer can explain from the workspace why sending is
  unavailable, type a draft, and reach keyword search in one activation of the recovery link.

## Assumptions

- The topic list remains the workspace picker. The layout changes the experience inside a topic.
- The six tool entries represent capabilities already available in Paper Graph. The reference
  informs feature visibility and layout. New output formats are outside this feature's scope.
- Supported source types, local data handling, and model settings carry forward.
- Researchers can hide, restore and resize either desktop side panel independently.
  Opening a citation or a source control reveals the relevant panel. A long thread
  scrolls inside Chat and keeps the composer in view. The selected chat model persists
  through subsequent turns and same-tab revisits to that topic.
- Chat is grounded in the topic's papers. The researcher controls the eligible sources for each
  new conversation.
