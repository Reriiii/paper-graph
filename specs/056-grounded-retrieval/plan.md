# Plan 056

## Context
Rust workspace, existing notebook, domain, search, web and evaluation example. In-process text operations only for local retrieval.

## Constitution gate before research
I Rust. II Require stored scoped quotes. III Treat excerpts as untrusted input and keep checks bounded. IV Offline regressions with deterministic stubs. V Reuse existing retrieval, row parsing and typed generation. All pass.

## Structure
US1 Isolate short binary review in notebook agent. Ask for an independent conclusion with literal evidence in the existing review slot. Keep prior local rejection checks and conventional review for prose.
US2 Use on-demand sparse lexical vectors in search with separate local reranking. Route free Auto and QASPER embedding outages locally. Expose policy in domain settings, web status and evaluation logs. Preserve keyword controls and pinning.
US3 Reuse table::rows and decimal checks to resolve single numeric cells by exact key in a complete single paper. Preserve source marker creation and group rows when prioritizing a requested metric.

## Constitution gate after design
I–V passed. No persisted vector format, new storage, unsafe code, network destination, OCR or schema migration. Keep failure controls and cite only validated passages.

## Complexity Tracking

Release CI flagged [RUSTSEC-2026-0733](https://rustsec.org/advisories/RUSTSEC-2026-0733.html) in the SSE parser used internally by async-openai 0.43.0. There is no fixed registry release. Disabling streaming would remove an existing feature. Pin the reviewed [upstream PR 10](https://github.com/jpopesculian/eventsource-stream/pull/10) by full revision until a fixed release is available. Relative to 0.2.3, only the BOM length and its use in the first slice change. The license (MIT or Apache-2.0), public API, features, native dependencies and toolchain requirements stay unchanged. Allow only the upstream repository and require a revision. Exercise the same parser in llm tests. Preserve advisory checks, SSR and WASM gates.
