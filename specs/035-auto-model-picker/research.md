# Design choices
Reuse the structured chat completion format for GPT-OSS and Qwen, and the existing Workers AI CLI invocation for BGE. Cloudflare BGE large and M3 use separate 1024-dimensional namespaces. Local PaddleOCR runs at ingestion. The existing Kaggle CLI notebooks are evaluation jobs and supply no live inference URL.
