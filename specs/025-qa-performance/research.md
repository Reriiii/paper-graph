# Decisions
- Reuse the [NVIDIA Super template](https://build.nvidia.com/nvidia/nemotron-3.5-super-vl-120b-a12b/modelcard) for controlled inference variants. Avoid mixing changes to the model, provider and retrieval without a control.
- Use [task-local scope](https://docs.rs/tokio/latest/tokio/macro.task_local.html) to isolate concurrent traces. Use [timeout](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html) for optional remote reads. A [buffered response](https://docs.rs/reqwest/latest/reqwest/struct.Response.html) gives no token arrival time.
- Existing Clippy and offline fixtures can verify cancellation and fallback. A new general linter or proof assistant cannot measure hosted latency.
