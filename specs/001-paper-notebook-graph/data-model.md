# Data Model: Paper Notebook with Connection Graph

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Research**: [research.md](./research.md)

Storage is one SQLite database (research R3). In Rust, every ID is a **newtype** over `i64`
(`TopicId`, `PaperId`, …), so IDs of different entities can't be mixed up. All timestamps
are UTC, stored as ISO-8601 text. "→ FR-xxx" marks the requirement a rule comes from.

## Entity overview

```text
Topic ─┬─< TopicPaper >─┬─ Paper ─┬─< PaperAuthor >── Author
       │                │         ├─< Passage (+ embedding, + FTS row)
       │                │         ├─< Reference ──(matched_paper)──> Paper
       │                │         └── PaperFile (original PDF)
       ├─< Connection (paper_a, paper_b)
       ├─< ConnectionOverride
       ├─< GraphLayout (paper → x,y)
       ├─< Conversation ─< Message ─< Citation ──> Passage (nullable after delete)
       └─< Note ─< Citation
UsageRecord ──> Topic (nullable)     Job ──> Paper     ScholarCache (by identifier)
```

## Entities

### Topic
| Field | Type | Rules |
|---|---|---|
| id | TopicId | PK |
| name | text | 1–120 chars after trim, unique (case-insensitive) → FR-001 |
| description | text | ≤ 2,000 chars, optional |
| similarity_threshold | real | 0.0–1.0, default 0.55 (research R7) |
| created_at, updated_at | timestamp | |

Deleting a topic deletes its TopicPaper rows, connections, overrides, layout, conversations
and notes. **Papers are not deleted** (they may belong to other topics, → FR-007). A paper
left in no topic stays in the workspace library.

### Paper
| Field | Type | Rules |
|---|---|---|
| id | PaperId | PK |
| title | text | required once status ≥ `metadata_only` |
| abstract | text | optional |
| year | integer | optional, 1900–(current year + 1) |
| doi | text | optional, normalized lowercase `10.xxxx/...`, **unique** → FR-006 |
| arxiv_id | text | optional, normalized without version (`2401.01234`), **unique** → FR-006 |
| openalex_id | text | optional, unique |
| content_hash | text | SHA-256 of the PDF bytes, **unique** when present → FR-006 |
| status | enum | see state machine below → FR-005 |
| failure_reason | text | required when status = `failed`. Plain language, no stack traces |
| metadata_source | enum | `identifier` \| `pdf` \| `llm` \| `user` |
| user_edited_fields | set | fields the user corrected. Never overwritten by automatic updates → FR-004 |
| page_count | integer | ≤ 500 → FR-009 |
| created_at, updated_at | timestamp | |

**Metadata precedence** (→ FR-004): `user` > `identifier` (arXiv/OpenAlex/Crossref) > `pdf` > `llm`.

**Paper status state machine** (→ FR-005, edge cases):

```text
            add PDF / arXiv ID with PDF
   ┌──────────────────────────────────────┐
   │                                      ▼
 (new) ── DOI, no open PDF ──> metadata_only ── upload PDF ──> processing
                                                              │      │
                                          all stages succeed  │      │ any stage fails /
                                                              ▼      ▼ app restarted mid-job
                                                            ready   failed ── retry ──> processing
```

- `metadata_only`: listed and shown in the graph (can be a "cites" target), but **excluded from
  Q&A, search and analysis** (no passages).
- `processing` never survives a restart: on start-up it becomes `failed` with the reason
  "Processing was interrupted" (research R10).
- `ready` → `processing` again only through an explicit "reprocess" action.

### PaperFile
| Field | Type | Rules |
|---|---|---|
| paper_id | PaperId | PK/FK, 1:1 |
| stored_name | text | **generated** (`<content_hash>.pdf`). Never derived from the uploaded filename (Principle III: path traversal) |
| original_name | text | display only, ≤ 255 chars, sanitized |
| size_bytes | integer | ≤ 50 MB → FR-009 |

Files live under `<data_dir>/files/`. Deleting the paper deletes the file → Assumptions (retention).

### Author / PaperAuthor
| Author field | Type | Rules |
|---|---|---|
| id | AuthorId | PK |
| display_name | text | as written |
| normalized_name | text | lowercase, diacritics folded. Used for filtering and reference matching |

PaperAuthor: (paper_id, author_id, position). `position` 0 = first author (used in reference
matching, research R7).

### TopicPaper
(topic_id, paper_id, added_at). PK (topic_id, paper_id). Removing a paper from a topic deletes
only this row, plus that topic's connections touching the paper → FR-008, FR-021.

### Passage
| Field | Type | Rules |
|---|---|---|
| id | PassageId | PK |
| paper_id | PaperId | FK, cascade delete |
| ordinal | integer | 0-based order within the paper |
| section | text | heading the passage falls under, optional |
| page_start, page_end | integer | 1-based. page_end ≥ page_start |
| char_start, char_end | integer | offsets into the paper's full extracted text |
| text | text | ~350 tokens (research R9) |
| embedding | blob | 512 × f32 LE (2,048 bytes). NULL until embedded |
| in_references | bool | true for the references section. **Excluded from Q&A/search retrieval** |

An FTS5 table `passage_fts(text)` is kept in sync with `passage` (triggers). Search and Q&A only
consider passages of `ready` papers in the target topic (or selected papers) → FR-011, FR-023.

### Reference
| Field | Type | Rules |
|---|---|---|
| id | ReferenceId | PK |
| citing_paper_id | PaperId | FK, cascade |
| ordinal | integer | position in the reference list (for `[12]`-style markers) |
| raw_text | text | entry as written |
| doi, arxiv_id, openalex_id | text | optional, normalized |
| parsed_title, parsed_first_author, parsed_year | | best-effort |
| matched_paper_id | PaperId | nullable. Set only for an **unambiguous** match (research R7) |
| match_method | enum | `doi` \| `arxiv` \| `openalex` \| `title` \| `none` |
| source | enum | `openalex` \| `parsed` |

References are stored even when the cited paper is not in the workspace (spec FR-016: kept
with the paper, no node). Re-matching runs when papers are added or removed.

### Connection
| Field | Type | Rules |
|---|---|---|
| id | ConnectionId | PK |
| topic_id | TopicId | FK |
| kind | enum | `cites` \| `similar` \| `manual` → FR-016, FR-020 |
| paper_a, paper_b | PaperId | `cites`: a = citing, b = cited (directed). `similar`: stored with a < b (undirected). `manual`: direction optional |
| directed | bool | true for `cites`, user choice for `manual` |
| label | text | required for `manual` (≤ 80 chars). Fixed for automatic kinds |
| note | text | optional (manual) |
| evidence | json | `cites`: {reference_id, citing_sentence?, citing_passage_id?}. `similar`: {score, description?, cited_passage_ids[]} (description generated lazily, research R7) |
| score | real | `similar`: cosine. Others: null |
| origin | enum | `auto` \| `manual` → FR-017 |
| created_at | timestamp | |

Constraints: no self-links. Unique (topic_id, kind, paper_a, paper_b). Both papers must be in the topic.

### ConnectionOverride (→ FR-020)
| Field | Type | Rules |
|---|---|---|
| topic_id, kind, paper_a, paper_b | | identifies an *automatic* connection |
| action | enum | `hidden` \| `removed` |

Automatic recomputation **rebuilds `auto` connections, then applies overrides**, so a
removed link never comes back. `manual` connections are never touched by recomputation.

### GraphLayout
(topic_id, paper_id, x, y, pinned). Recomputed by the layout engine. `pinned = true` positions
(user-dragged) are kept as fixed inputs (research R8).

### Conversation / Message
| Conversation field | Rules |
|---|---|
| id, topic_id, title (auto from first question, editable), created_at | |
| scope_paper_ids | optional list. Empty = whole topic → FR-011 |

| Message field | Rules |
|---|---|
| id, conversation_id, ordinal | |
| role | `user` \| `assistant` |
| content | user text, or assistant text with `[S#]` markers resolved (see contracts/answer-format.md) |
| outcome | assistant only: `answered` \| `not_found` \| `error` \| `refused_budget` |
| flags | `invalid_citations_removed`, `has_uncited_paragraphs` → FR-014 |
| model, usage_record_id | assistant only |

### Citation
| Field | Type | Rules |
|---|---|---|
| id | CitationId | PK |
| message_id **or** note_id | FK | exactly one is set |
| marker | text | `S1`…`S10` as shown in the text |
| passage_id | PassageId | **nullable**. Set to NULL when the paper is deleted |
| snapshot_paper_title, snapshot_page, snapshot_quote | text | copied at answer time, so a citation can still render "source removed: <title>, p. 4" → spec edge case |

### Note (→ FR-029)
id, topic_id, kind (`answer` \| `summary` \| `comparison` \| `overview` \| `freeform`), title,
content (Markdown + markers), source_message_id (optional), created_at, updated_at.
Comparison notes store their table as structured JSON: rows = papers, columns = aspects,
cells = {text, markers[]} or `not_reported` → FR-027.

### UsageRecord (→ FR-033)
id, at, operation (`answer` \| `analysis` \| `embed` \| `metadata` \| `link_description`), topic_id
(nullable), model, input_tokens, output_tokens, estimated_cost_usd (from the configured price
table at call time).

### Job (research R10)
id, paper_id, stage (`extract` \| `metadata` \| `chunk` \| `embed` \| `references` \| `connect`),
status (`queued` → `running` → `done` \| `failed`), attempts, last_error, updated_at.
On start-up: `running` → `failed`.

### ScholarCache
(source, identifier) → response body + fetched_at. Avoids repeat calls and rate-limit hits. TTL 30 days.

## Validation rules mapped to requirements

| Rule | Where enforced | Requirement |
|---|---|---|
| File ≤ 50 MB, starts with `%PDF-` | upload stream (before full read) | FR-009, Principle III |
| ≤ 500 pages, has a text layer | extraction subprocess | FR-009, edge cases |
| Duplicate by DOI / arXiv / hash | before insert, offers reuse | FR-006 |
| User-edited metadata never overwritten | metadata merge | FR-004 |
| Citations ⊆ retrieved passages | answer validation | FR-012, FR-014 |
| Overrides applied after recompute | graph engine | FR-020 |
| Spending limit not exceeded | before each paid call | FR-033 |
| Passages of non-`ready` papers excluded | retrieval queries | FR-005 |
