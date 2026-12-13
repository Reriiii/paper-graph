# Quickstart & Validation Guide: Paper Notebook with Connection Graph

How to run the app and prove each user story works. Details live in
[contracts/](./contracts/) and [data-model.md](./data-model.md); this guide only references them.

## Prerequisites (Windows, owner's machine)

1. Rust toolchain: `winget install Rustlang.Rustup` (accept the MSVC build tools prompt), then
   `rustup target add wasm32-unknown-unknown`.
2. `cargo install cargo-leptos --locked`.
3. Secrets in the environment or a git-ignored `.env` ([contracts/config.md](./contracts/config.md)):
   `OPENAI_API_KEY` (required for Q&A, analysis, embeddings), `OPENALEX_API_KEY` (optional, recommended).

## Automated checks (offline, no keys needed)

```powershell
cargo xtask check          # fmt --check, clippy -D warnings, cargo test --workspace
```

Expected: all pass. This includes:
- grounding fixtures (`fixtures/grounding/`): citation validity and must-refuse cases (SC-002, SC-003),
- graph fixtures: known citation pairs found, no false links (SC-009),
- PDF fixtures: malformed, password-protected, no-text and oversized files fail cleanly (SC-008),
- localhost guard: foreign `Host` → 421, foreign `Origin` on POST → 403 (FR-030).

## Run

```powershell
cargo leptos watch         # dev; or: cargo leptos build --release, then run target\release\paper-graph.exe
```

Open `http://127.0.0.1:7878`. On first start the app writes a default `paper-graph.toml` in the
data directory and prints its path. Open **Settings → Check models** and confirm all models
show OK.

## Validation scenarios

Use 5–10 open-access papers on one subject (e.g. arXiv papers that cite each other:
"Attention Is All You Need" `1706.03762`, BERT `1810.04805`, GPT-2/3, T5 `1910.10683`).

### V1 – Library (US1, SC-001, SC-011)
1. Create topic "Transformers". Expected: it appears with 0 papers.
2. Import `1706.03762` by arXiv ID. Expected: status Processing → Ready within 2 min, with
   correct title, authors and year, and no manual fixes.
3. Upload two PDFs at once by drag-and-drop. Expected: both reach Ready, and metadata is
   filled in.
4. Upload the same PDF again. Expected: duplicate notice offering to reuse the existing paper.
5. Upload a renamed `.txt` file and a password-protected PDF. Expected: rejected or Failed with
   a plain reason, and the other papers are unaffected.
6. Import a DOI with no open PDF. Expected: Metadata only, with an "Upload PDF" action.
7. Edit a paper's title, then click Retry/Reprocess. Expected: your title is kept.

### V2 – Cited Q&A (US2, SC-002, SC-003, SC-005)
1. Ask "What problem does the Transformer architecture solve?". Expected: text starts within
   5 s, and every paragraph carries citation chips. Each chip opens the passage highlighted in
   its paper.
2. Ask "What is the capital of France?". Expected: "couldn't find this in the papers" (and
   Settings → Usage shows no answer cost for it).
3. Limit the scope to one paper and ask again. Expected: all citations come from that paper.
4. Reload the page. Expected: the conversation and citations are still there. A follow-up
   ("and how is it trained?") uses the context.
5. Unset `OPENAI_API_KEY` and restart. Expected: Ask shows "OpenAI key not configured", while
   the library, keyword search and graph still work.

### V3 – Graph (US3, SC-004, SC-009, SC-010)
1. Open the graph. Expected: one node per paper, within 3 s. "Cites" arrows go from BERT/T5 to
   "Attention…". "Similar" links are dashed.
2. Click a "cites" edge. Expected: the matching reference entry (and the citing sentence when
   found).
3. Click a "similar" edge. Expected: a short description of what the papers share, with
   citations (generated on first click only).
4. Hide one automatic link, and add a manual link "extends" between two papers. Add a new paper
   to the topic. Expected: the graph updates, the hidden link stays hidden, the manual link
   remains.
5. Filter by year range and by kind. Expected: only matching nodes and edges remain.

### V4 – Search (US4, SC-006)
1. Search "positional encoding". Expected: ranked passages with paper and page, in < 2 s.
2. Search a paraphrase ("how token order is represented"). Expected: semantically matching
   passages appear in Hybrid mode.
3. Switch to Keyword mode with the network disconnected. Expected: results still return.

### V5 – Analysis (US5)
1. Summarize one paper. Expected: Problem / Method / Data / Findings / Limitations, each cited.
2. Compare three papers on "architecture, pre-training objective, dataset". Expected: a table
   whose cells are cited or "not reported".
3. Save both as notes, reload, and open a citation from a note. Expected: the passage opens.

### V6 – Local-only & cost (FR-030, FR-033)
1. From another device on the same network, open `http://<this-pc-ip>:7878`. Expected: it
   doesn't connect.
2. Set `monthly_limit_usd` just below the current month's spend. Expected: Ask and analysis
   refuse with a budget message. Search and graph keep working.

## Validation results

### V1 on Windows, 2026-12-13 — partial

- In Chrome with an isolated workspace and no model key, created Transformers, imported
  `1706.03762` to Ready, filtered by author, and imported `10.18653/v1/N19-1423` to
  Metadata only with an Upload PDF control.
- Submitted two valid fixtures, an encrypted PDF and renamed text in one multipart request.
  The library updated live. Both valid files reached Ready, the encrypted file failed with
  an explanation, and the text file was rejected. Editing the failed title and retrying
  preserved the edit. The browser driver blocked local file selection, so drag-and-drop
  and the file picker still need a manual check.
- Repeating the upload returned the original paper ID. The current API automatically
  reuses the existing copy. V1 step 4 calls for an explicit choice.
- Opened the extracted text, checked the highlight and PDF page link for a matching
  passage, and confirmed a passage belonging to a different paper showed an error.
