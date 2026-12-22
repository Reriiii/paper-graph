-- Keep the legacy passage.embedding column and all existing named vectors.
CREATE TABLE passage_vector_v4 (
    passage_id INTEGER NOT NULL REFERENCES passage (id) ON DELETE CASCADE,
    model TEXT NOT NULL CHECK (length(model) > 0),
    vector BLOB NOT NULL CHECK (
        length(vector) = CASE model WHEN '@cf/baai/bge-m3' THEN 4096 ELSE 2048 END
    ),
    PRIMARY KEY (passage_id, model)
) STRICT, WITHOUT ROWID;

INSERT INTO passage_vector_v4 SELECT passage_id, model, vector FROM passage_local_vector;
DROP TABLE passage_local_vector;
ALTER TABLE passage_vector_v4 RENAME TO passage_local_vector;
