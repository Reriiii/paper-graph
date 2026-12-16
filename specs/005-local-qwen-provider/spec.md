# Local Qwen for Release 1

- A researcher can set Qwen2.5-7B-Instruct as the main answer and utility model in the existing workspace. Chat, analysis, and citations use the normal application paths.
- Local mode uses the localhost llama.cpp process and never falls back to a paid provider. Keyword retrieval, contextual expansion, and one bounded recovery round remain available. Existing indexes and settings can still be used.
- Settings explain which server and retrieval mode are active. An unavailable local server is reported as a model failure. A question with no relevant keyword evidence is handled as a grounded refusal.
- Verify streaming and schema-constrained answers on the actual local model, and run a QASPER pilot with the offline scorer. Save artifacts separately from archived GPT-6 Luna runs.
