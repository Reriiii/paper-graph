# Find a passage in a sample PDF

You'll upload a three-page PDF, search for `BETA`, and check the match against the original page. You only need the [local app](../README.md#run-locally) and a second terminal. You can leave the API keys unset.

## Generate the sample

The fixture generator also creates a file larger than 50 MiB to test upload limits. In the second terminal, run this command at the repository root.

```sh
cargo xtask fixtures
```

The [sample files](../fixtures/pdf/README.md) appear in `fixtures/pdf/generated/`. Use `valid-3pages.pdf` for this exercise.

## Add the paper

1. Open [Paper Graph](http://127.0.0.1:7878). On **Topics**, select **New topic**.
2. In **Name**, enter `Sample paper`. Select **Create topic**. The new topic appears in the list.
3. Open **Sample paper**. If you see only **Chat**, select **Sources**.
4. If **Add papers** is closed, expand it. Drop `valid-3pages.pdf` into the upload area or select **choose files**.
5. Wait for **valid-3pages** to show **Ready**. The paper is now searchable.

## Check the match

1. Open **Tools** and select **Search**. The search form opens with **Keyword + semantic** selected.
2. Choose **Keyword only**. Enter `BETA` and select **Search**.
3. Find **valid-3pages** in the results. The label **Page 1 · Introduction** marks the start of a passage that spans several pages.
4. Select the title. Under **Extracted text**, find **Page 2**. The sentence reads "PAGE TWO BETA describes the synthetic method."
5. Select **Open PDF**. Go to page 2 in the PDF viewer and compare the sentence with the extracted text.

If the result is missing, [check the paper status and search filters](troubleshooting.md#search-returns-no-passages). To try the same process with your own sources, [compare a result across two papers](compare-papers.md).
