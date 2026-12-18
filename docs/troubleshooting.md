# Troubleshoot Paper Graph

For a problem with a specific paper, start with its status under **Sources**. For a problem across all papers, [test keyword search with the sample PDF](first-search.md).

## The paper shows Metadata only

Paper Graph found the paper's details but could not retrieve the PDF.

1. Open **Manage paper** next to the title.
2. Select **Attach PDF** and choose your copy of the paper.
3. Wait for **Ready** before you search for a passage.

## The upload says Duplicate

Select **Existing paper** to check the title. If the paper belongs to another topic, select **Reuse in this topic** beside the duplicate message. If you see **Already in this topic**, clear the source filters to find the paper.

## The PDF fails to process

Read the message next to **Failed** before you try again.

| Symptom | What to do |
| --- | --- |
| The PDF is encrypted. | Select **Add unlocked PDF** and choose an unlocked copy you have permission to use. |
| The file exceeds the size or page limit. | Check the [PDF limits](configuration.md#pdf-processing). If you change a limit, restart the server before you retry the upload. |
| The PDF has no extractable text. | Try selecting text in the original PDF. For a scan, use a searchable copy or [configure OCR](../specs/018-ocr-throughput/quickstart.md). |
| Extraction timed out. | Check `extract_timeout_secs` in `[ingest]`. After you change the timeout, restart the server and select **Retry**. |

If the paper shows **Ready** but some scanned pages lack text, enable OCR first. Open **Manage paper** and select **Reprocess**.

## Search returns no passages

1. Confirm that the paper shows **Ready** in the current topic.
2. In **Search**, expand **Filters**. Select **All papers** and clear the author and year fields.
3. Choose **Keyword only**. Search for one distinctive word from the page without quotation marks.
4. If you get a match, open the result by its title. Check the extracted text for spelling and word breaks before you try an exact phrase.

## Semantic search is unavailable

If you see **Showing keyword results**, the text index still works. To restore semantic search, follow the steps for your [model provider](configuration.md#models).

- For NVIDIA, verify [the provider and model](configuration.md#nvidia) and check the key status in **Settings**. Restart after setting `NVIDIA_API_KEY`. Allow time for indexing existing papers. If the service reports a rate limit, wait before trying again.
- For local chat, start the [embedding server](../specs/006-local-vector-retrieval/quickstart.md). Check that its port and alias match `local_embedding_port` and `local_embedding_model`. Restart Paper Graph to queue missing vectors.
- For OpenAI, check the key status in **Settings**. Review **Estimated usage** and the monthly limit. Select **Check saved models** to check the embedding model.

## Search finds the term but Chat declines the question

1. Open the search result and find the passage that gives the answer. Note the paper title and the exact wording of the metric or finding.
2. Return to **Chat**. Under **Sources**, check that paper. Check the source count beside the question.
3. Ask about one detail. For example, ask "What test accuracy does the paper report for CIFAR-10?"
4. If Chat still declines, inspect the original page for a table or figure. Check whether the extracted text includes the labels and the value together.

See [why Chat can decline a question](why-chat-declines.md) for an example of how the source selection affects an answer.

## The server ignores a setting or refuses to start

1. Check the path beside `Loaded notebook settings` in the startup log. If startup failed earlier, check the [data directory order](configuration.md#data-directory).
2. For an unknown key, verify its spelling and section. For invalid TOML, check the reported line and column. Edit the existing section if the file already contains it.
3. For a missing key in **Settings**, check the environment of the process that starts Paper Graph. Check `.env` in the launch folder.
4. Restart the server. For model changes, select **Check saved models** in **Settings**.

If the problem persists, [report it with a public or synthetic example](../CONTRIBUTING.md#report-a-problem). Keep credentials and private papers out of the report.
