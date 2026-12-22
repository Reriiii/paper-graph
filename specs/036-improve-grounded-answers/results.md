# Verification on 22 December 2026

## Offline checks

`cargo xtask check` passed formatting, Clippy with warnings denied, workspace tests, SSR Clippy and tests, and WASM Clippy. The default Leptos build with ONNX Runtime succeeded. Fixture checks include empty cited replies, repeated rejected proposals, numbered captions, keyword scope, chat backoff and a real-call rate limit following a healthy probe. A failed Auto turn is never replayed. The subsequent Auto turn used the other healthy reader in the stub test.

## Playwright CLI, Windows debug build

Used isolated loopback workspaces containing public AirQA articles or synthetic scan PDFs. The same 9 question strings and one-paper filters as branch 035 ran on the Search page API. Keyword returned at least one passage on 9/9, up from 0/9. All 45 hits were in scope and all nine responses indicated broader matching. The median request took 16 ms. This measures coverage only. It does not measure answer quality or relevance.

With PP-OCRv4 English output, accented keyword lookups on the Vietnamese image went from 0/3 to 2/3. The UI displayed a broader-match notice and highlighted the original words. Native text remained at 3/3. Queries without accents still missed the native accented phrases on this index. The reranker picker showed NVIDIA, Cloudflare, Cohere, Kaggle, Off. Cancelling the tentative Cohere selection restored Auto.

## Live chat comparison

Three scoped questions, fresh conversations, 10 passages, automatic routing and a 150-second browser deadline. Compare outcomes with branch 035 on the same public sample. No automatic grading or subjective model judge.

| Case | 035 | 036 |
|---|---|---|
| 053401, minimum MAE | Linear, 85.6 s | Linear, 45.7 s. The excerpt matches pages 8–9. |
| 08bd3a, baselines and winner | Refused, 131.8 s | Cancelled at 150 s. Retrieval finished in 5.6 s of server time, review began at 110.7 s. |
| Missing model in Table 1 | Refused, 76.3 s | Answered in 120.3 s. Explicitly stated GPT-4 was absent, gave the three actual methods and correct values from pages 8–9. No invented GPT-4 measurement. |

The first browser helper misread the response status after consuming the body. The answer and citation were recovered directly from the saved conversation via Playwright. The 45.7 s includes the helper error. Single observations with variable service latency cannot show an overall speedup. The long reader call on 08bd3a remains unresolved.

## Local OCR experiment

Compared the installed English recognizer with [RapidOCR's Latin PP-OCRv5 mobile recognizer](https://github.com/RapidAI/RapidOCR/blob/main/python/rapidocr/default_models.yaml) in a separate test directory using the same PP-OCRv4 detector, CPU runtime and rendered inputs. Used version v3.10.0 of the model files, checked ONNX SHA256 `b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a`, matched the dictionary against model metadata and appended the space class for the current decoder. The [PaddleOCR language list](https://github.com/PaddlePaddle/PaddleOCR/blob/main/docs/version3.x/algorithm/PP-OCRv5/PP-OCRv5_multi_languages.en.md) includes Vietnamese in the Latin model.

One six-line page per language. Normalized Unicode NFC and collapsed whitespace before computing character edit distance. English errors fell from 3/221 to 2/221, Vietnamese from 47/196 to 33/196. Both recognizers yielded 2/3 Vietnamese keyword matches after the search fix, with different missed phrases. Retain the installed English model pending a wider evaluation. No original documents, weights or secrets are committed.
