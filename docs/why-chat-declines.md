# Why Chat can decline a question after Search finds a match

A keyword match tells you where a term appears. Chat needs a passage that answers your question. A paper can mention a benchmark in the introduction without giving a score there.

## Search and Chat can use different papers

**Search** looks through ready papers in the topic and applies its own paper, author, and year filters. **Chat** uses the conversation's saved selection. Changing a search filter leaves that selection alone.

Suppose the topic contains three papers. Search finds the test score in paper C. If you checked only A and B in **Sources**, Chat cannot cite C.

```mermaid
flowchart LR
    Topic[Ready papers A, B, C] --> Search[Search all papers]
    Search --> Hit[Score in paper C]
```

The same topic can give Chat a smaller set of papers.

```mermaid
flowchart LR
    Topic[Ready papers A, B, C] --> Search[Search all papers]
    Search --> Hit[Score in paper C]
    Topic --> Chat[Chat with A and B]
    Chat --> Gap[No score in these papers]
```

## A selected paper can still lack a usable passage

Even with C selected, Chat ranks passages for each question. It can combine keyword matches with semantic matches when embeddings are available. The [retrieval settings](configuration.md#retrieval-and-graph) control how many passages it requests.

The introduction might rank highly because it repeats the benchmark name. The score might appear only in a table whose headings the PDF reader separated from the values. Without the headings, Chat may lack evidence that a number belongs to the test set.

## An answer can be partial

With NVIDIA Super, Chat first tries a concise answer and audits its claims. If that check fails, the reader can rewrite the query, replace misleading search results, open sections, look up bibliography clues or calculate from cited values. The bibliography provides search terms only. The reader still needs evidence in the selected papers. [Optional visual inspection](configuration.md#nvidia) can supply missing table cells or figure labels.

The same model reviews the draft in a separate request. A proposed refusal triggers a fresh assessment of the gap, previous searches and available evidence. If the question has several parts, Chat can return the verified subset with a **Partial answer** warning. A repeated action or stalled search triggers a final synthesis and citation check. An unsupported claim cannot be included just because the search has stopped.

An insufficient-evidence message can indicate a missing fact, conflicting evidence, limited coverage or an unavailable image. Provider failures and spending limits are separate outcomes. The model can still overlook useful evidence or approve an incorrect interpretation.

If no claims pass, Chat can decline the question. A refusal leaves open the possibility that the paper contains the answer elsewhere.

The [answer checks](../specs/008-evidence-based-answers/spec.md) also have a limit. A citation can point to a real passage even when the model misreads it. For a score, check the cited row against the column heading and the dataset split.

For steps to narrow a question, see [Troubleshoot a missing answer](troubleshooting.md#search-finds-the-term-but-chat-declines-the-question).
