# Implementation plan

Use a notebook Rust example adapted from the archived MMLongBench-Doc runner. Reuse the isolated extractor, ingestion, AskService, and local llama.cpp embedding client. Use the existing reqwest dependency for Groq Chat Completions. Require an explicit request cap for Groq. The coverage report grades evidence pages offline.

## Constitution check

I. Rust workspace and existing dependencies. II. Reuse notebook citation checks. III. Validate source names, keep isolated extraction and sanitize provider failures. IV. Add offline provider and coverage tests. V. No new services required for offline diagnostics. Hosted generation is opt-in.
