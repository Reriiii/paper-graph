# Layer Normalization and Residual Connections

## Which values are normalized

Layer normalization estimates the mean and variance across the hidden features of a single token.
For an input arranged as batch, sequence, and hidden dimensions, each batch item and token
position gets its own pair of statistics. Centering subtracts that token's mean from every
hidden coordinate. The centered values are then divided by the square root of the variance
plus a small positive epsilon. The usual affine transformation multiplies each coordinate
by a learned gain and adds a learned bias. Those parameters are shared across positions, even
though the computed mean and variance are local to each token. The calculation depends on
that token's feature vector and works the same way for one example or a batch of many.

## Preserving an identity path

Residual connections leave an identity path around a sublayer by adding its output to its
input. If the branch produces a zero vector, the result of the addition is the input itself.
The branch and the shortcut need compatible shapes at the point of addition. In a Transformer
block, the internal feed-forward layer can expand the hidden representation as long as its
output projection returns to the residual stream's width. Adding a branch update lets the
block preserve its incoming representation while writing new information into the same stream.
Across a stack of blocks with unmodified identity shortcuts, this design also gives gradients
a direct route through the additions. Operations placed after the addition can affect that
route.

## Where the normalization goes

Pre-norm blocks normalize the input to the sublayer before adding the branch output.
The shortcut carries the original input around both normalization and the branch computation.
An attention branch therefore reads a normalized view of the incoming stream, but its output
is added to the stream that entered the block. A later feed-forward branch can repeat that
pattern with the stream updated by attention. In post-norm placement, the sublayer takes the
incoming stream, its output is added to the shortcut, and normalization acts on that sum.
The two placements use the same basic operations in a different order. A final layer
normalization is often applied after a stack of pre-norm blocks before sending its output
to a prediction head.

## A small numerical example

Take the feature vector with entries 2, 2, 6, and 6. Its mean is 4 and its variance is 4,
using the average of the four squared deviations. Centering gives two entries of negative
2 and two entries of positive 2. Before the learned affine transformation, division by the
standard deviation gives values close to negative 1 and positive 1. Epsilon makes the
absolute values slightly smaller than 1. With a constant feature vector, the variance is
zero, and the epsilon keeps the denominator positive. All centered coordinates are zero
in that case, so the affine bias determines the layer's output. This calculation is repeated
for each token with the same learned gain and bias.

## Inspecting a stack of blocks

A practical diagnosis can inspect the norm of the residual stream and the norm of each
branch update at several depths. A large stream norm can coexist with a branch that receives
normalized input, because a pre-norm shortcut bypasses the normalizer. Branch magnitude can
depend on the weight initialization and on any scaling used before addition. Dropout can
also change the branch values during training. Inspecting the stream before and after each
addition makes it possible to tell whether a change came from the shortcut or from the
sublayer. Shape checks at those locations help catch a common wiring mistake, such as
adding an expanded feed-forward activation before projecting it back down. A small test
with a zero branch can also distinguish the block orders. For a pre-norm block, its
output equals the original stream. For a post-norm block, the output equals the normalized
stream because the final normalizer acts on the shortcut even when the update is zero.
