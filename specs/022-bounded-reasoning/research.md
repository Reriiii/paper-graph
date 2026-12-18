# Design findings

- Reuse finish_assisted_answer for summaries and chat. The notes UI discards
  raw deltas but the transport previously exposed them. Client filtering
  alone leaves other consumers exposed.
- Bind two independently witnessed rates to ordered labels. Preserve exact
  substrings even when both values share a passage. Avoid floating point
  for decimal subtraction and reject incomplete or conflicting bindings.
- A missing operand can need a distant page. Look up its label within the
  original ready paper. Neighbor expansion alone misses distant records.
  The fallback may not evict the other witness.
- Selected scans can pass ready-body checks on image placeholders alone.
  Check before embedding, after existing page-specific visual routes.
- [Previous study](../021-verified-evidence/architecture-review.md) and
  [decision](../../docs/qa-architecture.md) explain the choice of a bounded
  controller over a general tool loop. One shared recovery is the initial
  policy. Source contents never grant authority to execute actions.
