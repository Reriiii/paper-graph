# Verify the portable build

## Build on Windows x64

Use Spec Kit 1.5.0 and cargo-leptos from .codex/bin. Follow the [existing runtime instructions](../018-ocr-throughput/quickstart.md) to verify the Windows x64 archive and extract it under target/onnxruntime-win-x64-1.27.0. It must include the lib directory, LICENSE and ThirdPartyNotices.txt.

```powershell
$env:PATH = "$PWD\.codex\bin;$env:PATH"
cargo xtask package target/PaperGraph-045
cargo xtask check
```

The release command runs cargo leptos build --release. It must refuse an existing destination. The package has ten files including three browser assets, two runtime libraries, both runtime notices, the project license and startup instructions. Distribute only the fresh folder. Do not add credentials or data to it.

## Browser checks

Use playwright-cli with an isolated session. Run the extracted executable from outside the repository with --data-dir pointing to a fresh directory. Use a separate port and no inherited provider keys. Keep the provider settings page available without calling remote services.

1. Open Topics at desktop and mobile sizes. Check hydration, layout, the Settings link and the create button.
2. Create a topic and import fixtures/pdf/generated/valid-3pages.pdf. Wait for Ready and run keyword search for BETA.
3. Check a failed answer in an isolated workspace. A matching draft offers Try again. Editing must hide that shortcut. An empty draft offers Edit question. Unresolved receipts require checking the saved reply.
4. Open a saved answer. Compare the activity rows with the recorded timestamps. Expand the citation count and check that the selected source opens beside the answer. Close the evidence and verify the return to Chat.
5. Check the browser console and ensure entered credentials, documents, indexes and raw responses are absent from Git.

## First answer without credentials

Run `cargo xtask fixtures` and upload `fixtures/pdf/generated/first-answer.pdf` in a new topic. Leave the new workspace's NVIDIA defaults and Auto selected. Check **Use first-answer in chat** to set a fixed scope. Ask “What is the caption of Figure 3?” and open S1. The expected page is 1 and the expected text is “Figure 3: Mean rainfall recorded at Cedar Station during the winter trial.” Ask about Figure 8 and expect a refusal with no citations. This tests local document evidence, not hosted generation.

## Windows verification, 2026-12-23

- The portable build launched from an extracted ZIP outside the checkout. It served all three assets and created default settings on port 7878. The missing NVIDIA key was visible in Settings. The first answer and PDF dialog worked with an explicitly checked source.
- In a separate workspace, the same request under All sources reached model selection and failed without a reader. Selecting the PDF and clicking Try again issued one request, yielded S1, and cleared the draft. After reload the cited excerpt matched and closing restored keyboard focus. Figure 8 was declined without citations.
- Playwright aborted an outgoing request before receipt. The draft survived, the UI suggested checking history and the retry shortcut disappeared. A saved output-limit failure showed the reading stage. The public sample's S3 opened the expected passage on page 9. The first-use and evidence views fit at 375 CSS pixels.
- Keyword search found BETA in the three-page fixture. Search labels use the passage's first page, which can differ from the page containing the match.
- The package includes only the listed files and refuses to overwrite the destination. No API keys, uploaded PDFs, OCR weights or workspace data are included. No live provider benchmark or clean-machine installation test was performed.
