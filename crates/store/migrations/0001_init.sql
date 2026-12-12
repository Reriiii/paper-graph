-- The database runner enables foreign keys and applies this migration in a transaction.
-- Timestamps are ISO-8601 UTC text supplied by the application.

CREATE TABLE topic (
    id INTEGER PRIMARY KEY,
    -- FR-001: trim the same Unicode whitespace as TopicName, and use its lowercase key
    -- for uniqueness while preserving the user's display spelling.
    name TEXT NOT NULL CHECK (length(trim(name, char(
        9, 10, 11, 12, 13, 32, 133, 160, 5760, 8192, 8193, 8194, 8195, 8196,
        8197, 8198, 8199, 8200, 8201, 8202, 8232, 8233, 8239, 8287, 12288
    ))) BETWEEN 1 AND 120),
    name_key TEXT NOT NULL UNIQUE CHECK (length(name_key) > 0),
    description TEXT CHECK (length(description) <= 2000),
    similarity_threshold REAL NOT NULL DEFAULT 0.55 CHECK (similarity_threshold BETWEEN 0 AND 1),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE paper (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL CHECK (length(trim(title)) > 0),
    abstract TEXT,
    -- PublicationYear checks the upper bound against the caller's current year.
    year INTEGER CHECK (year >= 1900),
    -- FR-006: the app normalizes identifiers before looking up or inserting a paper.
    doi TEXT UNIQUE,
    arxiv_id TEXT UNIQUE,
    openalex_id TEXT UNIQUE,
    content_hash TEXT UNIQUE CHECK (length(content_hash) = 64 AND content_hash NOT GLOB '*[^0-9a-f]*'),
    status TEXT NOT NULL CHECK (status IN ('metadata_only', 'processing', 'ready', 'failed')),
    failure_reason TEXT,
    metadata_source TEXT NOT NULL CHECK (metadata_source IN ('identifier', 'pdf', 'llm', 'user')),
    user_edited_fields TEXT NOT NULL DEFAULT '[]'
        CHECK (CASE WHEN json_valid(user_edited_fields) THEN json_type(user_edited_fields) = 'array' ELSE 0 END),
    -- FR-009: configurable upper limits are enforced during upload and extraction.
    page_count INTEGER CHECK (page_count >= 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (status <> 'failed' OR (failure_reason IS NOT NULL AND length(trim(failure_reason)) > 0))
) STRICT;

CREATE TABLE paper_file (
    paper_id INTEGER PRIMARY KEY REFERENCES paper (id) ON DELETE CASCADE,
    -- Principle III: the only stored filename form is a lowercase SHA-256 digest plus .pdf.
    stored_name TEXT NOT NULL CHECK (
        length(stored_name) = 68 AND substr(stored_name, 65) = '.pdf'
        AND substr(stored_name, 1, 64) NOT GLOB '*[^0-9a-f]*'
    ),
    original_name TEXT NOT NULL CHECK (length(original_name) <= 255),
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0)
) STRICT;

CREATE TABLE author (
    id INTEGER PRIMARY KEY,
    display_name TEXT NOT NULL,
    normalized_name TEXT NOT NULL
) STRICT;
CREATE INDEX author_by_normalized_name ON author (normalized_name);

CREATE TABLE paper_author (
    paper_id INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    author_id INTEGER NOT NULL REFERENCES author (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (paper_id, position)
) STRICT;
CREATE INDEX paper_author_by_author ON paper_author (author_id);

-- FR-007: deleting a topic removes its memberships. Papers remain in the workspace.
CREATE TABLE topic_paper (
    topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
    paper_id INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    added_at TEXT NOT NULL,
    PRIMARY KEY (topic_id, paper_id)
) STRICT;
CREATE INDEX topic_paper_by_paper ON topic_paper (paper_id);

CREATE TABLE passage (
    id INTEGER PRIMARY KEY,
    paper_id INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    section TEXT,
    page_start INTEGER NOT NULL CHECK (page_start >= 1),
    page_end INTEGER NOT NULL CHECK (page_end >= page_start),
    char_start INTEGER NOT NULL CHECK (char_start >= 0),
    char_end INTEGER NOT NULL CHECK (char_end >= char_start),
    text TEXT NOT NULL,
    -- A vector contains 512 little-endian f32 values.
    embedding BLOB CHECK (length(embedding) = 2048),
    in_references INTEGER NOT NULL DEFAULT 0 CHECK (in_references IN (0, 1)),
    UNIQUE (paper_id, ordinal)
) STRICT;

-- FR-011, FR-023: retrieval joins these hits to passages to apply paper and topic filters.
CREATE VIRTUAL TABLE passage_fts USING fts5(text, content='passage', content_rowid='id');

CREATE TRIGGER passage_fts_insert AFTER INSERT ON passage BEGIN
    INSERT INTO passage_fts (rowid, text) VALUES (new.id, new.text);
END;

CREATE TRIGGER passage_fts_delete AFTER DELETE ON passage BEGIN
    INSERT INTO passage_fts (passage_fts, rowid, text) VALUES ('delete', old.id, old.text);
END;

CREATE TRIGGER passage_fts_update AFTER UPDATE ON passage
WHEN old.id <> new.id OR old.text <> new.text BEGIN
    INSERT INTO passage_fts (passage_fts, rowid, text) VALUES ('delete', old.id, old.text);
    INSERT INTO passage_fts (rowid, text) VALUES (new.id, new.text);
END;

CREATE TABLE reference (
    id INTEGER PRIMARY KEY,
    citing_paper_id INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    raw_text TEXT NOT NULL,
    doi TEXT,
    arxiv_id TEXT,
    openalex_id TEXT,
    parsed_title TEXT,
    parsed_first_author TEXT,
    parsed_year INTEGER,
    -- FR-016: the reference survives deletion of the matched paper for future re-matching.
    matched_paper_id INTEGER REFERENCES paper (id) ON DELETE SET NULL,
    match_method TEXT NOT NULL CHECK (match_method IN ('doi', 'arxiv', 'openalex', 'title', 'none')),
    source TEXT NOT NULL CHECK (source IN ('openalex', 'parsed')),
    UNIQUE (citing_paper_id, ordinal)
) STRICT;
CREATE INDEX reference_by_matched_paper ON reference (matched_paper_id);

CREATE TABLE connection (
    id INTEGER PRIMARY KEY,
    topic_id INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('cites', 'similar', 'manual')),
    paper_a INTEGER NOT NULL,
    paper_b INTEGER NOT NULL,
    directed INTEGER NOT NULL CHECK (directed IN (0, 1)),
    label TEXT NOT NULL,
    note TEXT,
    evidence TEXT CHECK (CASE WHEN evidence IS NULL THEN 1
        WHEN json_valid(evidence) THEN json_type(evidence) = 'object' ELSE 0 END),
    score REAL,
    origin TEXT NOT NULL CHECK (origin IN ('auto', 'manual')),
    created_at TEXT NOT NULL,
    UNIQUE (topic_id, kind, paper_a, paper_b),
    CHECK (paper_a <> paper_b),
    -- FR-016: cites preserve citing -> cited order. Similar pairs are canonical and undirected.
    -- Manual pairs preserve the order supplied by the user.
    CHECK (kind <> 'cites' OR directed = 1),
    CHECK (kind <> 'similar' OR (paper_a < paper_b AND directed = 0)),
    CHECK ((kind = 'manual') = (origin = 'manual')),
    CHECK (kind <> 'manual' OR (length(trim(label)) > 0 AND length(label) <= 80)),
    CHECK (kind = 'manual' OR (note IS NULL AND evidence IS NOT NULL)),
    CHECK ((kind = 'similar' AND score IS NOT NULL AND score BETWEEN -1 AND 1)
        OR (kind <> 'similar' AND score IS NULL)),
    -- FR-008, FR-021: both endpoints must be in the topic. Removing either membership drops the edge.
    FOREIGN KEY (topic_id, paper_a) REFERENCES topic_paper (topic_id, paper_id) ON DELETE CASCADE,
    FOREIGN KEY (topic_id, paper_b) REFERENCES topic_paper (topic_id, paper_id) ON DELETE CASCADE
) STRICT;
CREATE INDEX connection_by_topic_paper_a ON connection (topic_id, paper_a);
CREATE INDEX connection_by_topic_paper_b ON connection (topic_id, paper_b);

-- FR-020: overrides outlive recomputed edges and can be reapplied when a paper is re-added.
CREATE TABLE connection_override (
    topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('cites', 'similar')),
    paper_a INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    paper_b INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (action IN ('hidden', 'removed')),
    PRIMARY KEY (topic_id, kind, paper_a, paper_b),
    CHECK (paper_a <> paper_b),
    CHECK (kind <> 'similar' OR paper_a < paper_b)
) STRICT;
CREATE INDEX connection_override_by_paper_a ON connection_override (paper_a);
CREATE INDEX connection_override_by_paper_b ON connection_override (paper_b);

CREATE TABLE graph_layout (
    topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
    paper_id INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    x REAL NOT NULL,
    y REAL NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    PRIMARY KEY (topic_id, paper_id)
) STRICT;
CREATE INDEX graph_layout_by_paper ON graph_layout (paper_id);

CREATE TABLE usage_record (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL,
    operation TEXT NOT NULL CHECK (operation IN ('answer', 'analysis', 'embed', 'metadata', 'link_description')),
    -- FR-033: keep the usage and cost history after a topic is deleted.
    topic_id INTEGER REFERENCES topic (id) ON DELETE SET NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL CHECK (input_tokens >= 0),
    output_tokens INTEGER NOT NULL CHECK (output_tokens >= 0),
    estimated_cost_usd REAL NOT NULL CHECK (estimated_cost_usd >= 0)
) STRICT;
CREATE INDEX usage_record_by_time ON usage_record (at);
CREATE INDEX usage_record_by_topic_time ON usage_record (topic_id, at);
CREATE INDEX usage_record_by_operation_time ON usage_record (operation, at);

CREATE TABLE conversation (
    id INTEGER PRIMARY KEY,
    topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,
    -- FR-011: a missing or empty scope selects the whole topic.
    scope_paper_ids TEXT CHECK (CASE WHEN scope_paper_ids IS NULL THEN 1
        WHEN json_valid(scope_paper_ids) THEN json_type(scope_paper_ids) = 'array' ELSE 0 END)
) STRICT;
CREATE INDEX conversation_by_topic ON conversation (topic_id);

CREATE TABLE message (
    id INTEGER PRIMARY KEY,
    conversation_id INTEGER NOT NULL REFERENCES conversation (id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content TEXT NOT NULL,
    outcome TEXT CHECK (outcome IN ('answered', 'not_found', 'error', 'refused_budget')),
    -- FR-014: a set of AnswerFlag strings serialized as a JSON array.
    flags TEXT NOT NULL DEFAULT '[]' CHECK (CASE WHEN json_valid(flags) THEN json_type(flags) = 'array' ELSE 0 END),
    model TEXT,
    usage_record_id INTEGER REFERENCES usage_record (id) ON DELETE SET NULL,
    UNIQUE (conversation_id, ordinal),
    CHECK (role = 'assistant' OR (outcome IS NULL AND model IS NULL AND usage_record_id IS NULL))
) STRICT;
CREATE INDEX message_by_usage_record ON message (usage_record_id);

CREATE TABLE note (
    id INTEGER PRIMARY KEY,
    topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('answer', 'summary', 'comparison', 'overview', 'freeform')),
    title TEXT NOT NULL,
    content TEXT NOT NULL DEFAULT '',
    -- FR-027: comparison notes also store the structured table.
    comparison TEXT CHECK (CASE WHEN comparison IS NULL THEN 1
        WHEN json_valid(comparison) THEN json_type(comparison) = 'object' ELSE 0 END),
    source_message_id INTEGER REFERENCES message (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK ((kind = 'comparison') = (comparison IS NOT NULL))
) STRICT;
CREATE INDEX note_by_topic ON note (topic_id);
CREATE INDEX note_by_source_message ON note (source_message_id);

CREATE TABLE citation (
    id INTEGER PRIMARY KEY,
    message_id INTEGER REFERENCES message (id) ON DELETE CASCADE,
    note_id INTEGER REFERENCES note (id) ON DELETE CASCADE,
    marker TEXT NOT NULL CHECK (marker IN ('S1', 'S2', 'S3', 'S4', 'S5', 'S6', 'S7', 'S8', 'S9', 'S10')),
    -- FR-029 and the source-removal edge case: keep snapshots after the passage disappears.
    passage_id INTEGER REFERENCES passage (id) ON DELETE SET NULL,
    snapshot_paper_title TEXT NOT NULL,
    snapshot_page TEXT NOT NULL,
    snapshot_quote TEXT NOT NULL CHECK (length(snapshot_quote) <= 300),
    CHECK ((message_id IS NULL) <> (note_id IS NULL))
) STRICT;
CREATE INDEX citation_by_message ON citation (message_id);
CREATE INDEX citation_by_note ON citation (note_id);
CREATE INDEX citation_by_passage ON citation (passage_id);

CREATE TABLE job (
    id INTEGER PRIMARY KEY,
    paper_id INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    stage TEXT NOT NULL CHECK (stage IN ('extract', 'metadata', 'chunk', 'embed', 'references', 'connect')),
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'done', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_error TEXT,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX job_by_status ON job (status);
CREATE INDEX job_by_paper ON job (paper_id);

-- The cache repository enforces the 30-day TTL using fetched_at.
CREATE TABLE scholar_cache (
    source TEXT NOT NULL,
    identifier TEXT NOT NULL,
    body TEXT NOT NULL,
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (source, identifier)
) STRICT;
