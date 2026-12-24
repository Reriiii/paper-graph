# Data model

Ranked passages already have unique passage IDs, paper IDs, vector rank, cosine and FTS rank. Retain these through candidate selection. Excerpts borrow stored text and carry stable citation IDs and optional row IDs. No new persisted fields.
