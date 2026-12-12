# Scaled Dot-Product Attention

## Routing information between tokens

An attention layer updates a sequence by letting each output position gather information from
input positions. In self-attention, three learned projections of the same input produce
queries, keys, and values. At a given position, the query represents what that position is
looking for. The keys are compared with that query, and the resulting weights determine how
much of each value to include in the output. A value carries the information that gets passed
along, while its key affects the chance that it will be selected. The same input position
can contribute to many output positions because each query computes its own distribution.
A layer can therefore move information between distant tokens in a single step when its
mask permits the connection.

## Scaling before softmax

Scaled dot-product attention scores each query and key pair with a dot product. To obtain
the logits, divide by the square root of the key width. For example, a head with 64 key
features uses a divisor of 8. Under a simplified model with independent, centered,
unit-variance features, the variance of the unscaled dot product grows in proportion to
the number of features. The square-root divisor compensates for that growth. Very spread
out logits can make softmax concentrate on one entry, leaving little gradient to adjust
other entries. Once logits are scaled and any masks applied, softmax is taken separately
for each query over its keys. The resulting weights sum to one for a row that contains
at least one valid key. Multiplying the weights by the values and summing completes the
update for that query.

## Restricting which keys are visible

For a causal attention mask with query positions as rows and key positions as columns,
the blocked entries are strictly upper triangular. A query at position four can read
positions one through four but cannot read positions five or later. This keeps training
on a whole sequence consistent with generation, where later tokens have yet to be
produced. Implementations can set blocked logits to negative infinity before softmax,
which assigns them zero weight when there is a visible key. Applying the mask before
normalization lets the weight mass go to the visible entries. A padding mask has a
different purpose. It ignores key slots introduced to make examples share a tensor shape.
An implementation can apply both rules when it trains a decoder on a batch of unequal
sequence lengths.

## Combining attention heads

Multi-head attention uses separate learned projections so that one layer can compute
several distributions from the same input. Each head has its own query, key, and value
channels, and each softmax is local to a head and query. The results from separate heads
are concatenated before a learned output projection. That projection mixes the head
channels and returns them to the width expected by the surrounding block. As an example,
eight heads with 64 output channels each give a concatenated width of 512. Each head's
attention matrix still has one entry per query and key pair. Splitting the feature
channels into heads lets the model learn different patterns of interaction in parallel.
An unrestricted head still computes a dense attention matrix.

## Order in the encoder

In a Transformer encoder, adding positional vectors to token embeddings can distinguish
repeated tokens before attention scores are computed. The extra information matters
because unmasked self-attention with no position signal preserves the effect of a
permutation. If the input rows are reordered, the operation produces the same outputs
reordered in the same way. This follows because the projections are shared over positions,
and because changing the order of the keys and values together leaves the weighted sum
unchanged for the corresponding query. The dot product itself contains no term for a
token's absolute sequence index. A position signal can change the initial queries and
keys, allowing tokens with the same embedding to produce different attention patterns.
