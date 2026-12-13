# paper-graph

A NotebookLM-style app: users upload sources (papers, PDFs, web pages, notes), and the app
ingests, indexes, and analyzes them, then answers questions with citations grounded in those sources.

This file is the shared guidance for every coding agent (Codex reads it directly; Claude Code
imports it from `CLAUDE.md`). The binding rules are in `.specify/memory/constitution.md`; if
anything here conflicts with the constitution, the constitution wins.

## Language: Rust for everything

All components are Rust: backend, ingestion and indexing, CLI, dev scripts, and the frontend.
Don't plan or add Python, Node or TypeScript code. Only reach for a non-Rust dependency
(e.g. a C library behind a `-sys` crate) when no reasonable Rust option exists, and record
that choice in the feature's `plan.md`.

- Layout: a Cargo **workspace** (root `Cargo.toml`, members under `crates/`).
- Before declaring work done: run the `rust-quality-gate` skill (fmt check, clippy `-D warnings`, tests).
- Before adding a dependency: run the `crate-vetting` skill.
- Look up current crate APIs (context7 / docs.rs) before using a crate; they change between versions.
- The app uses Leptos with Axum for server-rendered pages and a Rust/WASM client. SQLite via
  `rusqlite` stores the workspace and indexes passages with FTS5. `pdf_oxide` extracts PDF text
  in a child process. `async-openai` provides the Responses API and embeddings behind testable
  traits. Stack decisions and native dependency exceptions are recorded in the feature plan.

| Crate | Responsibility |
|---|---|
| `crates/domain` | Shared IDs, entities, settings, errors, and API types |
| `crates/store` | SQLite migrations and repositories for papers, passages, and workspace data |
| `crates/extract` | PDF extraction, parser limits, and reference parsing |
| `crates/scholar` | Scholarly metadata lookup and PDF downloads |
| `crates/ingest` | Import and processing jobs, chunking, and embedding orchestration |
| `crates/llm` | Generation and embedding traits, OpenAI client, metering, and offline stubs |
| `crates/search` | Keyword and semantic passage retrieval |
| `crates/graph` | Reference matching, similarity, and graph layout |
| `crates/notebook` | Grounded Q&A, analysis, and citation validation |
| `crates/web` | Axum HTTP server, Leptos UI, and application wiring |
| `xtask` | Fixture generation, quality checks, and performance checks |

## Workflow: Spec-Driven Development (GitHub Spec Kit)

Both agents have the same spec-kit skills. Claude Code calls them as `/speckit-<name>`,
Codex as `$speckit-<name>`.

1. `speckit-constitution`: project principles (`.specify/memory/constitution.md`)
2. `speckit-specify <feature>`: creates branch `NNN-slug` and `specs/NNN-slug/spec.md`
3. `speckit-clarify` (optional): resolve ambiguities before planning
4. `speckit-plan`: technical plan, data model, contracts
5. `speckit-tasks`: ordered `tasks.md`
6. `speckit-analyze` (optional): cross-artifact consistency check
7. `speckit-implement`: execute tasks

Rules:
- Don't write feature code without a spec and plan under `specs/` for that feature.
- `.specify/`, `.claude/skills/speckit-*` and `.agents/skills/speckit-*` are managed by the
  `specify` CLI. Don't hand-edit them; change them with `specify` commands.
- Spec Kit scripts are PowerShell (`.specify/scripts/powershell/`); run them from PowerShell.
- Never commit uploaded documents, vector indexes, or `.env` files (see `.gitignore`).

## Project skills

| Skill | Use it when |
|---|---|
| `rust-quality-gate` | Before saying any code change is done |
| `crate-vetting` | Before adding or swapping a crate dependency |
| `ingestion-safety-review` | Reviewing code that touches uploaded files, fetched URLs, extracted text, or prompt building |
| `grounding-eval` | Adding or running retrieval/citation fixture tests |

The master copies are in `.agents/skills/<name>/`. `.claude/skills/<name>/` holds identical
copies for Claude Code. When you edit a project skill, change both copies in the same commit.

## Third-party skills

| Skill | Source | Pinned at | Use it when |
|---|---|---|---|
| `rust-skills` | [leonardomso/rust-skills](https://github.com/leonardomso/rust-skills) (MIT) | `0e94a9e` (v1.7.0, 2026-11-26) | Writing, reviewing, or refactoring any Rust code; cite rule ids (e.g. `err-no-unwrap-prod`) in reviews |

- Vendored unmodified (`SKILL.md`, `rules/`, `references/`, `LICENSE`). The upstream
  repo's `checks/` CI tooling (Python) is deliberately not vendored. Don't edit these files;
  to update, re-vendor from a newer upstream commit into both folders and update the pin above.
- Precedence: constitution > this file > `rust-skills` rules. In particular:
  - Any crate a rule suggests (`smallvec`, `mockall`, `ahash`, `insta`, …) still goes
    through `crate-vetting` before it is added.
  - `unsafe-*` rules apply only to an `unsafe` exception that was already approved in
    `plan.md`; project crates `#![forbid(unsafe_code)]` by default (Principle III).
  - `err-anyhow-app` is fine at the application top level. Ingestion and domain crates
    return typed (`thiserror`) errors so failures can be shown per source.
