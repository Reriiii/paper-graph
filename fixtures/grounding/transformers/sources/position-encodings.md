# Sinusoidal and Learned Position Encodings

## Representing sequence order

In a Transformer encoder, adding positional vectors to token embeddings can distinguish
repeated tokens even when every input token has the same identity. The embedding lookup
for a repeated word gives the same content vector each time. If the positional vectors
at two indices differ, adding them gives those occurrences different input vectors. The
two positions can then acquire different query, key, and value projections. Addition
requires content and position vectors to have the same width, and it leaves the width of
the input to the first block unchanged. An unmasked attention layer can still look at
positions on either side of a query. The position signal changes the representations
available for scoring, while the attention mask determines which scores may be used.

## Pairing sine and cosine channels

In a fixed sinusoidal table, each even channel and the following odd channel share a
frequency. The index `p` goes into the sine for the even channel and into the cosine
for its partner. With an even hidden width `d`, a standard choice for pair number `i`
uses an angle of `p / 10000^(2i/d)`. Higher pair numbers vary more slowly across the
sequence. At index zero the vector alternates zeros in the even channels and ones in the
odd channels. A pair with a higher frequency changes noticeably over a smaller change in
index. A lower frequency needs a larger step for the same change in phase. Combining
several frequencies gives the model signals that vary across several distance scales.
The table can be generated from the formula without updating it during training.

## Shifting the sinusoidal signal

Advancing a sequence index by a fixed offset amounts to a two-dimensional rotation within
each sine and cosine pair. This is a consequence of the addition formulas for sine and
cosine. The new pair is a linear combination of the old pair, with coefficients determined
by the offset and that pair's frequency. The coefficients are independent of the starting
index. The pair at index five and the pair at index forty therefore undergo the same
transformation for the same step, even though the two starting vectors differ. This
structure makes relative displacement accessible from the absolute sinusoidal codes.
Whether a trained layer uses this structure, especially beyond the sequence lengths seen
during training, depends on the learned weights.

## Learning an absolute position table

A learned absolute position table has one trainable vector per supported position. With
512 indices and a hidden width of 768, the table contains 393216 trainable scalars. During
training, gradients update the rows that were used to construct the input. A row can
therefore adapt to properties of the training examples seen at that index. There is no
requirement for adjacent rows to be close or to change smoothly. An input whose indices
exceed the allocated table needs a deliberate extension policy or a different position
representation. A sinusoidal table can instead evaluate its formula at a new index
without allocating a new parameter for that row. Both methods can be used with ordinary
query, key, and value projections.

## Indices in a batch

Position indices and padding decisions need to agree with the way each sequence is laid
out. For example, batching the same short sentence beside longer ones can preserve the
indices of its real tokens even as the amount of padding changes. If an input format
packs multiple independent sequences into one array, the format can restart the position
count for each sequence and use a separate mask to prevent attention between sequences.
The mask enforces isolation between the packed sequences.
Keeping position indices and visibility separate also simplifies diagnosis. With a
fixed position table, one check is to inspect the vectors for the first few indices.
Another is to verify that the allowed keys are identical before and after adding the
position vectors.
