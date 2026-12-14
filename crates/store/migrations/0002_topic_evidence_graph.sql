-- Replace tables whose CHECK constraints enumerate graph kinds. Existing IDs and
-- relationship overrides remain stable. The migration runner opens the transaction.
CREATE TABLE connection_v2 (
    id INTEGER PRIMARY KEY,
    topic_id INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('cites', 'similar', 'shared_references', 'manual')),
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
    CHECK (kind <> 'cites' OR directed = 1),
    CHECK (kind NOT IN ('similar', 'shared_references') OR (paper_a < paper_b AND directed = 0)),
    CHECK ((kind = 'manual') = (origin = 'manual')),
    CHECK (kind <> 'manual' OR (length(trim(label)) > 0 AND length(label) <= 80)),
    CHECK (kind = 'manual' OR (note IS NULL AND evidence IS NOT NULL)),
    CHECK ((kind = 'similar' AND score IS NOT NULL AND score BETWEEN -1 AND 1)
        OR (kind <> 'similar' AND score IS NULL)),
    CHECK (CASE WHEN kind <> 'shared_references' THEN 1
        WHEN json_valid(evidence) THEN coalesce(
            json_type(evidence, '$.SharedReferences.work_count') = 'integer'
            AND json_extract(evidence, '$.SharedReferences.work_count') BETWEEN 1 AND 4294967295, 0)
        ELSE 0 END),
    FOREIGN KEY (topic_id, paper_a) REFERENCES topic_paper (topic_id, paper_id) ON DELETE CASCADE,
    FOREIGN KEY (topic_id, paper_b) REFERENCES topic_paper (topic_id, paper_id) ON DELETE CASCADE
) STRICT;
INSERT INTO connection_v2 SELECT * FROM connection;
DROP TABLE connection;
ALTER TABLE connection_v2 RENAME TO connection;
CREATE INDEX connection_by_topic_paper_a ON connection (topic_id, paper_a);
CREATE INDEX connection_by_topic_paper_b ON connection (topic_id, paper_b);

CREATE TABLE connection_override_v2 (
    topic_id INTEGER NOT NULL REFERENCES topic (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('cites', 'similar', 'shared_references')),
    paper_a INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    paper_b INTEGER NOT NULL REFERENCES paper (id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (action IN ('hidden', 'removed')),
    PRIMARY KEY (topic_id, kind, paper_a, paper_b),
    CHECK (paper_a <> paper_b),
    CHECK (kind NOT IN ('similar', 'shared_references') OR paper_a < paper_b)
) STRICT;
INSERT INTO connection_override_v2 SELECT * FROM connection_override;
DROP TABLE connection_override;
ALTER TABLE connection_override_v2 RENAME TO connection_override;
CREATE INDEX connection_override_by_paper_a ON connection_override (paper_a);
CREATE INDEX connection_override_by_paper_b ON connection_override (paper_b);

CREATE TABLE topic_reference_work (
    topic_id INTEGER NOT NULL,
    paper_id INTEGER NOT NULL,
    work_key TEXT NOT NULL CHECK (length(work_key) > 0),
    reference_id INTEGER NOT NULL REFERENCES reference (id) ON DELETE CASCADE,
    PRIMARY KEY (topic_id, paper_id, work_key),
    FOREIGN KEY (topic_id, paper_id) REFERENCES topic_paper (topic_id, paper_id) ON DELETE CASCADE
) STRICT;
CREATE INDEX topic_reference_work_by_reference ON topic_reference_work (reference_id);

ALTER TABLE topic ADD COLUMN graph_refresh_flag INTEGER NOT NULL DEFAULT 1
    CHECK (graph_refresh_flag IN (0, 1));

CREATE TRIGGER topic_paper_graph_insert AFTER INSERT ON topic_paper BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id = new.topic_id AND graph_refresh_flag = 0;
END;
CREATE TRIGGER topic_paper_graph_delete AFTER DELETE ON topic_paper BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id = old.topic_id AND graph_refresh_flag = 0;
END;
CREATE TRIGGER topic_threshold_graph_update AFTER UPDATE OF similarity_threshold ON topic
WHEN old.similarity_threshold IS NOT new.similarity_threshold BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id = new.id AND graph_refresh_flag = 0;
END;
CREATE TRIGGER paper_graph_update AFTER UPDATE OF title, year, doi, arxiv_id, openalex_id, status ON paper
WHEN old.title IS NOT new.title OR old.year IS NOT new.year OR old.doi IS NOT new.doi
    OR old.arxiv_id IS NOT new.arxiv_id OR old.openalex_id IS NOT new.openalex_id
    OR old.status IS NOT new.status BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id IN
        (SELECT topic_id FROM topic_paper WHERE paper_id = new.id) AND graph_refresh_flag = 0;
END;
CREATE TRIGGER first_author_graph_insert AFTER INSERT ON paper_author
WHEN new.position = 0 BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id IN
        (SELECT topic_id FROM topic_paper WHERE paper_id = new.paper_id) AND graph_refresh_flag = 0;
END;
CREATE TRIGGER first_author_graph_delete AFTER DELETE ON paper_author
WHEN old.position = 0 BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id IN
        (SELECT topic_id FROM topic_paper WHERE paper_id = old.paper_id) AND graph_refresh_flag = 0;
END;
CREATE TRIGGER passage_embedding_graph_update AFTER UPDATE OF embedding ON passage
WHEN new.in_references = 0 AND old.embedding IS NOT new.embedding BEGIN
    UPDATE topic SET graph_refresh_flag = 1 WHERE id IN
        (SELECT topic_id FROM topic_paper WHERE paper_id = new.paper_id) AND graph_refresh_flag = 0;
END;
