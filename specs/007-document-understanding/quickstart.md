# PDF evidence in Release 2

New imports and reprocessed PDFs preserve figure and table caption lines as individual citeable passages. For a page with a single matching table caption and a grid with a clear header, Paper Graph indexes rows with their column labels. The numeric values keep their original PDF page. Tables with ambiguous headers, merged cells, or multiple possible grids retain their normal text extraction.

## Local OCR

The optional OCR feature uses the Rust Tract backend with the PP-OCRv4 English checkpoints. It attempts up to 32 sparse pages within the normal extraction deadline. Starting new OCR pages stops after 60 seconds, so large scans may be partially indexed. It uses the largest qualifying embedded image on each page. If the OCR worker fails, the app uses the native extraction result. Verify OCR text against the original PDF page when quoting it.

Use an optimized build for OCR, for example `cargo build --release -p paper-graph --features ocr`. Point `ingest.ocr_model_dir` in the workspace's `paper-graph.toml` to a directory with these three files.

- `ch_PP-OCRv4_det_infer.onnx` and `en_PP-OCRv4_rec_infer.onnx` from the [pinned ONNX model archive](https://huggingface.co/xberg-io/paddleocr-onnx-models/tree/e1f72a27a851a52ee36c8ea51a461485a8650c89).
- `en_dict.txt` from the [pinned PaddleOCR source](https://github.com/PaddlePaddle/PaddleOCR/blob/2172c14bf65ceacf37a839ebbe61117a6339a865/ppocr/utils/en_dict.txt).

Restart the app. Reprocess a PDF if you want it to use the new extraction rules. Existing conversations are preserved and earlier citations may display their saved excerpts after a source is reprocessed.

Chat can cite native text, recovered text, and captions. The vision pilot used benchmark pages supplied directly to the local model. See the plan for its results.
