# Try Release 9

Start the local text, embedding, and vision servers using the existing [Release 8 setup](../014-visual-verification/quickstart.md). Upload a PDF or reprocess a previously indexed source. Select that paper in chat and name a physical page or numbered caption. Try **What is the color of the line in Figure 5?** or **What percentage does the chart on page 14 show for 2010?** Open the citation to inspect the page used.

The page is the physical PDF page shown by the reader. For tables, name the table and ask for one value, such as **In Table 3, what F1 score does RAPTOR with GPT-4 achieve on QASPER?** For scanned PDFs, configure the [local OCR models](../012-structured-retrieval/quickstart.md) before indexing. Visual counts on a full page require a figure or other visual region named in the question.

## Reproduce the benchmark

Use the IDs in both cohort JSON files to look up the original questions and PDF filenames in the pinned MMLongBench-Doc `official/data/samples.json`. Build Release 8 at `dffafc8` and Release 9 with `cargo build -p paper-graph --features ocr`. Run them against separate data directories. Use the loopback models listed in the [release results](results.md) and set the vision server to 1,024–2,048 image tokens. Use local OCR for the scanned manual in the additional cohort.

In each app, create a topic and upload the whole original PDF. Wait until the paper is ready. Ask the original question with that paper selected. Save the response and compare it with the reference answer, including correct abstentions. Use the reference pages to check the citations after scoring. To compare a citation preview with the worker output, use `paper-graph image-region PDF PAGE page 50000000 500` and compare its data URI with the image in the citation preview. The Release 8 fixed text control can be replayed from its saved index using the [existing replay procedure](../014-visual-verification/quickstart.md#replay-the-readiness-benchmark).
