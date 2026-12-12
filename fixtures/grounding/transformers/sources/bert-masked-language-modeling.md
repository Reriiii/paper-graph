# Masked Language Modeling in BERT

## The pretraining task

BERT learns an encoder from text by recovering original tokens at selected input positions.
It feeds a corrupted sequence through a bidirectional Transformer encoder and uses the hidden
states at the selected positions to predict the originals. Each prediction can draw on words
to the left and right of the target position. For instance, in a sentence about a ferry that
crossed a river, a hidden verb can be inferred from both the subject that precedes it and
the object that follows it. This differs from a left-to-right language model, which predicts
the next token from earlier tokens. The masked language modeling target lives at the same
position as the corrupted input and can use context on either side.

## Choosing and perturbing positions

The original BERT recipe selects 15 percent of token positions for prediction, excluding
special markers. Among the selected positions, 80 percent receive the mask token. A further
10 percent receive a random vocabulary token, and the remaining 10 percent stay unchanged.
These percentages describe the selected positions, which form a smaller set than the full
input. For example, if an illustrative batch contains 1000 eligible positions, roughly
150 are selected and roughly 120 are replaced by the mask token. The token used to corrupt
an input is stored separately from the training label. A random replacement retains the
original token as its label, and a selected token that stays unchanged still contributes to
the objective. For example, if a vocabulary draw puts a different noun in a selected slot,
the task still scores recovery of the noun from the original sentence.

## Visibility and the loss

Masked language modeling alters token identities while leaving surrounding tokens visible on both sides.
A selected position remains part of the input sequence, even if it carries a special mask
embedding. BERT can attend to that position when producing a representation elsewhere in
the sequence. A padding mask may still rule out unused entries in a batch. The target list
has a separate job. The loss is computed only at selected positions, while unselected
tokens contribute through the context used to make those predictions. A typical implementation
gathers the hidden state for each selected slot, applies a vocabulary prediction head, and
computes cross-entropy against the original ID. This arrangement needs both the corrupted
input IDs and the original labels for the selected slots.

## Why use more than one replacement rule

Many downstream tasks present ordinary text without mask tokens. If every selected input
were replaced with the same conspicuous symbol, the encoder could learn to limit some useful
behavior to positions that carry that symbol during pretraining. Leaving some selected inputs
intact and substituting vocabulary tokens for others makes the target positions less obvious.
For an unchanged target, the input itself offers a strong clue. For a random replacement,
the input token at the slot may disagree with its context. Training combines these situations
in a single objective. The fraction that each sentence contributes can vary with its size
and the sampling decisions. The stated probabilities govern the construction of examples
over a training collection.

## Using an encoder after pretraining

The encoder outputs a contextual representation for each input slot. A downstream classifier
can take the representation of the initial classification token, while a labeling task can
read out individual token representations. A downstream task can replace the pretraining
vocabulary prediction head with its own task-specific head. In a span extraction system, for
example, two small prediction heads can instead score token positions as possible starts
and ends of an answer. This reuse explains why the pretraining objective needs to shape
representations at many positions. Masked language modeling encourages the encoder to combine
clues across a sequence for token recovery. A downstream head uses the same contextual
features to predict a label or a position appropriate to its own task.
