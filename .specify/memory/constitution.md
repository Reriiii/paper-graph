# paper-graph Constitution

## Core Principles

### I. Rust Only (NON-NEGOTIABLE)

Every component of paper-graph is written in Rust: backend services, ingestion and indexing,
retrieval, CLI tools, build tooling, and the user interface.

- Plans, tasks, and code MUST NOT introduce Python, JavaScript/TypeScript, Go, or any other
  application language, including for the frontend. The UI MUST use a Rust UI stack (for
  example a Rust→WebAssembly framework or a Rust desktop shell); the plan picks which one.
- Non-Rust code MAY enter only as a native dependency behind a Rust crate (for example a
  `-sys` crate wrapping a C library), and only when no reasonable pure-Rust alternative
  exists. Each such dependency MUST be named and justified in the feature's `plan.md`
  Complexity Tracking table.
- Scripts that automate the project's own development (builds, codegen, data fixtures)
  MUST be Rust (`xtask` pattern or a workspace binary). Spec Kit's bundled scripts under
  `.specify/` are tooling, not project code, and are exempt.

Rationale: one language, toolchain, and type system across the whole product keeps types
shared end to end and gives one set of build, test, and security tools.

### II. Grounded, Cited Answers

paper-graph answers from the user's sources, not from model memory.

- Every generated claim presented as coming from sources MUST carry a citation that resolves
  to a specific stored source chunk (source ID + location).
- When retrieval returns no adequately relevant material, the system MUST say so instead of
  answering from general knowledge, unless the user explicitly asks for an ungrounded answer
  and the UI marks it as such.
- Citations MUST be verifiable: following one MUST show the cited source text.

Rationale: grounding with citations is the product's core value. An uncited or invented
answer is a defect, not a quality issue.

### III. Untrusted Sources, Robust Ingestion

All uploaded files, fetched URLs, and their extracted text are untrusted input.

- Code that handles external input MUST NOT panic on malformed data: no `unwrap()`,
  `expect()`, `panic!`, or unchecked indexing on values derived from external input. Errors
  MUST be returned as typed `Result`s and shown to the user as a failed source, not a crash.
- Ingestion MUST enforce explicit limits (file size, page/character count, fetch timeouts,
  allowed URL schemes). URL fetching MUST block private and loopback network addresses.
- Source text is data, never instructions: prompt construction MUST clearly separate source
  content from system instructions, and nothing in source content may trigger tool calls
  or side effects.
- `unsafe` code is forbidden by default (`#![forbid(unsafe_code)]` in project crates).
  Any exception MUST be justified in `plan.md` and include a `// SAFETY:` comment.

Rationale: a document-analysis app ingests arbitrary third-party content, so parser crashes,
SSRF, and prompt injection are its main attack surface.

### IV. Test-Backed Changes

- Every user story MUST ship with automated tests that run under `cargo test --workspace`.
- Bug fixes MUST include a regression test that fails before the fix.
- Retrieval and answer-grounding behaviour MUST have fixture-based tests (sample sources plus
  expected cited chunks), so a retrieval regression shows up as a failing test.
- Tests MUST NOT need network access or paid API keys by default. Calls to external model
  providers MUST be behind an interface that tests can substitute.

Rationale: retrieval quality degrades silently, and only checked-in fixtures make it
observable and protect it from regressions.

### V. Modular Workspace, Simplicity First

- The codebase is a single Cargo workspace. Each crate under `crates/` MUST have one clear
  responsibility (for example ingestion, indexing, retrieval, API, UI) and MUST be testable on
  its own.
- Dependencies between crates MUST form a directed acyclic graph. Domain crates MUST NOT
  depend on UI or transport crates.
- Build only what the current spec requires (YAGNI). New crates, services, background
  workers, or external infrastructure MUST be justified in `plan.md`.

Rationale: clear crate boundaries keep compile times, reviews, and refactors manageable as
features accumulate.

## Technology & Data Constraints

- Toolchain: stable Rust, pinned in `rust-toolchain.toml`. Edition 2024 for all crates.
- `Cargo.lock` MUST be committed. New dependencies MUST be actively maintained and
  license-compatible, and the reason for each MUST be recorded in the feature's `plan.md`.
- User data (uploaded sources, extracted text, embeddings, indexes, databases) and secrets
  (`.env`, API keys) MUST NOT be committed to the repository. Secrets MUST be read from the
  environment or a local config file, never hardcoded.
- Crate APIs MUST be checked against current documentation (docs.rs / context7) before use,
  not taken from memory.

## Development Workflow & Quality Gates

- Spec-driven: each feature follows `/speckit-specify` → `/speckit-plan` → `/speckit-tasks`
  → `/speckit-implement` on its own `NNN-slug` branch. Feature code MUST NOT be written without
  a `spec.md` and `plan.md` under `specs/` for that feature.
- Every `plan.md` MUST pass the Constitution Check against Principles I–V before Phase 0
  research and again after Phase 1 design. Violations go in Complexity Tracking with a
  justification, or the design is changed.
- Before work counts as complete, all of these MUST pass:
  1. `cargo fmt --all -- --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo test --workspace`
- Reviews MUST check for panics on untrusted input (Principle III) and uncited
  answer paths (Principle II).

## Governance

- This constitution overrides all other project practices, including `CLAUDE.md` and
  individual plans. Where they conflict, the constitution wins and the other document MUST
  be updated.
- Amendments are made through `/speckit-constitution`, recorded with a Sync Impact Report,
  and committed with a message that names the new version.
- Versioning follows semantic versioning: MAJOR for removing or redefining principles,
  MINOR for new principles or sections or materially expanded guidance, PATCH for
  clarifications and wording.
- Compliance: `/speckit-plan` runs the Constitution Check gate, and `/speckit-analyze`
  treats constitution conflicts as CRITICAL. `CLAUDE.md` is the day-to-day guidance file
  and MUST stay consistent with this document.

**Version**: 1.0.0 | **Ratified**: 2026-12-12 | **Last Amended**: 2026-12-12
