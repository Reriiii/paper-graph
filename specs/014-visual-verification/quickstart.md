# Try Release 8 locally

Run the normal localhost text model. Start a second llama.cpp server with the Qwen3-VL-2B-Instruct checkpoint and its matching projector. Use the same model alias in llama.cpp and in the app configuration.

```powershell
$runtime = 'data/local-qwen/runtime/llama-server.exe'
$models = Join-Path $env:LOCALAPPDATA 'paper-graph/qwen3-vl-2b'
& $runtime -m "$models/Qwen3VL-2B-Instruct-Q4_K_M.gguf" --mmproj "$models/mmproj-Qwen3VL-2B-Instruct-F16.gguf" --alias qwen3-vl-2b-instruct-q4-k-m --host 127.0.0.1 --port 8082 --image-min-tokens 1024 --image-max-tokens 1024 -c 4096 -t 4 -ngl 0
```

Add these settings to the workspace's existing `[models]` section and restart the app.

```toml
[models]
provider = "llama_cpp"
local_vision_port = 8082
local_vision_model = "qwen3-vl-2b-instruct-q4-k-m"
```

For a Windows development server build, use `$env:CARGO_PROFILE_DEV_DEBUG = '0'` before `cargo build -p paper-graph --features ocr` to keep the server library within the MSVC linker size limit.

Upload the original slide deck or reprocess an existing ready PDF from the paper details. Select one source in chat and ask **How many children are being read to in the photograph of Page 3?** Use the physical PDF page number. Open the citation to see the image and switch to the complete original page. The app checks one substantial embedded raster per page and asks the local model twice with different counting instructions.

The same setup supports prompts such as **What is the color of Kailali in the map of page 12?** and **What is the word written in the orange box on page 17?** The app publishes a result when two local readings of the original embedded image agree. If the first reading has no verifiable result, the app abstains immediately.

For a PDF with selectable URL text inside a filled box, select that source and ask **What is the web address in the orange box on page 47?** New uploads index the box and URL together. For existing sources, open the paper details and choose **Reprocess** to index that layout evidence. The app can return a unique match without a vision model or an answer generation call.

For a survey with a structured country chart, ask **What is the percentage-point difference between Oman and Egypt for respondents for whom traditional values mean a lot?** The patterned question identifies the two countries and the chart series. The answer gives both percentages and their absolute difference.

## Verification

```powershell
cargo test -p extract extraction_selects_an_original_image
cargo test -p notebook --test grounding visual_and_numeric_grounding
cargo run -p notebook --example mmlong_eval -- local specs/013-targeted-recovery/benchmark-cohort.json data/benchmarks/release-8/control-recheck 8081 8080 qwen2.5-7b-instruct-q4-k-m
```

Follow the [Release 6 chart setup](../012-structured-retrieval/quickstart.md) to recover the original survey chart. Use a copy of the resulting diagnostic database for a chart arithmetic replay. The probe verifies that the saved citation resolves.

```powershell
$chart = 'data/benchmarks/release-8/chart-recheck'
New-Item -ItemType Directory -Force $chart
Copy-Item 'data/benchmarks/release-6/survey-recheck/run.sqlite' "$chart/run.sqlite"
Copy-Item 'data/benchmarks/release-6/survey-recheck/manifest.json' "$chart/retrieval.json"
$question = 'What is the percentage-point difference between Oman and Egypt for respondents for whom traditional values mean a lot?'
cargo run -p notebook --example ingestion_probe -- answer $chart 8080 8081 10 "$chart/events.json" $question
```

The native visual embedding endpoint is separate from the app. The pilot used the Qwen3-VL-Embedding-2B Q4 checkpoint with its projector, last-token pooling, and L2 normalization. It embedded the four previously saved image crops and ranked them by cosine similarity to the original questions. Read the running server's `media_marker` from `/props` when constructing its image prompts. [llama.cpp server documentation](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md)

## Replay the readiness benchmark

Use a completed benchmark run as the index input. Exit the indexing process first so SQLite has checkpointed its writes. The replay copies the database into a fresh run directory and matches each question to its saved single-paper scope.

```powershell
$runner = 'target/debug/examples/mmlong_eval.exe'
$cohort = 'specs/010-benchmark-diagnostics/holdout-cohort.json'
$out = 'data/benchmarks/release-8-readiness'
cargo build -p notebook --example mmlong_eval
& $runner local-replay $cohort "$out/holdout-recheck" 8081 8080 qwen2.5-7b-instruct-q4-k-m "$out/baseline-holdout/run.sqlite"
```

The replay uses normal scoped retrieval with the saved index. The benchmark annotations are used for reporting. Prediction files preserve abstentions and coverage. Review answered turns against their references for accuracy and use a separate oracle replay for diagnoses that supply annotated pages.
