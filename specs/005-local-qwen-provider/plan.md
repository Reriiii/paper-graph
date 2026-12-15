# Implementation plan

## Constitution check

Use Rust for application code, retain separate prompt channels and stored source citations, and preserve existing configuration defaults unless local mode is selected. Bind inference to a numeric loopback port. Disable proxies, redirects, and network fallbacks. Treat response bytes as untrusted, bound reads, and test malformed or incomplete output and keyword refusal. Avoid migrations or cloud-side deployment changes.

## Design

- Add models.provider, models.local_port and models.local_model. Keep the OpenAI model fields, prices and credentials independent of the llama.cpp alias. Local inference bypasses paid budget and embedding calls. Retain the existing OpenAI configuration path for workspaces that choose it.
- Add a LanguageModel implementation for the pinned llama.cpp Responses API. Decode only fields used by the app, handle streaming completion and errors, and request constrained JSON for utility calls.
- Route the local mode through regular Chat and analysis, including the Release 1 retrieval enhancements. Hide cloud model overrides and prerequisites while local mode is selected.
- Use the same verified Qwen Q4_K_M weights with partial Vulkan offload on this Windows machine. Run an offline-scored QASPER pilot on a small deterministic slice of the archived index.

| Capability | Dependency | Decision |
| --- | --- | --- |
| Local HTTP and streaming | reqwest 0.13.5 | Reuse the existing pure-Rust workspace version and its JSON/stream APIs under MIT/Apache-2.0. async-openai's fixed Response types expect fields absent in llama.cpp's tested output. A raw TCP client would need its own HTTP framing. |

## Post-design check

llama.cpp is an external user-run executable rather than a bundled native dependency. The pinned Vulkan binary lets the same GGUF run with partial GPU offload and preserves the tested Responses protocol. The application adds no native crate or schema changes. Existing prompt validators and Rust quality gates apply.
