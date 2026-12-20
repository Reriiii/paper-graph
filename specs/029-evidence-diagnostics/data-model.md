# Data model

Run identity includes arm, split, corpus and executable fingerprints. A prediction contains the displayed answer, citations, decision windows, source paragraph ranges and timing. Offsets are zero-based Unicode scalar positions, end exclusive. An attempt is independent of the checkpoint so a retry cannot erase a failure. The evidence-only loader never deserializes answer content.
