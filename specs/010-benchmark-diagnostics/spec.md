# Release 4.5 benchmark diagnostics

Run repeatable MMLongBench-Doc pilots with a fixed list of question IDs, local embeddings, and either local Qwen or Groq GPT-OSS 120B. Save predictions in an isolated run directory. Keep selected questions without a prediction in the coverage denominator.

Analyze saved predictions offline using annotation coverage, citation coverage and abstentions. Oracle experiments must explicitly identify inputs containing annotated pages. The first increment covers the normal retrieval baseline and offline diagnostics.
