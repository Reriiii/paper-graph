# Plan · Free provider routing
## Technical context
Rust workspace, existing typed chat interface and metering. No dependency or storage migration. A server-owned models.free_only flag is an operator assertion that configured Groq, Google and NVIDIA accounts have no paid billing. The application cannot inspect account billing. Keep the default for existing installations unchanged. Turn it on for this user's active configuration.
## Architecture
Domain owns model IDs and allowlist. Apply policy to metered calls and exclude direct alternate vision paths at startup. In free mode use NVIDIA-only automatic discovery and explicit selection for other hosted services. Filter menu and reject stale selections server-side. Keep paid OpenRouter outside free mode. Configure fixed Gemini and GLM routes in the hosted client. Limit free chat requests in process and preserve upstream throttling. Reuse the existing independent reading protocol before cross-model review. Compare with synthetic questions through the same typed reviewer.
## Constitution check
I and V use existing Rust crates. II retains proof validation. III isolates untrusted content and disallows provider redirects. IV adds local regressions, scripted cross-model tests and optional network comparisons. Rechecked after design. No exceptions.
## Deliverables
Reuse ChatEmbedding::Keyword and ChatReranker::Off when requested or when free embedding is unavailable. Retain the local text and skip further vector calls for this run. Stop on local indexing failures with the unprocessed offset and saved timing. Refuse comparisons across retrieval modes. No provider switch, workspace migration or new dependency.

Extend the existing 052 chat diagnostic with an explicit text-only NVIDIA route. Reuse the pinned dev corpus, current chat settings, NVIDIA client, per-case logs, scoring and comparison. Preserve the legacy 50-case Cloudflare/Cohere mode. Test the boundary and retrieval policy with offline doubles. Principles I–V still hold, no new dependencies or production changes.

Live finding. Gemini approved an extra property in a near-verbatim draft. Add a narrow deterministic check to the shared interactive claim validator before reviewer dispatch. Check a single contiguous insertion with two matching words on each side against one cited excerpt. Avoid inferring general semantic equivalence from word overlap. Test genuine paraphrases, evidence containing the qualifier, and ungrounded English and Vietnamese insertions.

crates/domain, crates/llm, crates/web, crates/notebook, docs/configuration.md, .env.example, synthetic observations and report in this feature directory.
