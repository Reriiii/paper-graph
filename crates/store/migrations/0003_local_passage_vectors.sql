-- Vectors produced by a local model are incompatible with legacy OpenAI vectors.
CREATE TABLE passage_local_vector (
    passage_id INTEGER NOT NULL REFERENCES passage (id) ON DELETE CASCADE,
    model TEXT NOT NULL CHECK (length(model) > 0),
    vector BLOB NOT NULL CHECK (length(vector) = 2048),
    PRIMARY KEY (passage_id, model)
) STRICT, WITHOUT ROWID;
