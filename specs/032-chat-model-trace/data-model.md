# Data model
An assistant message may own an activity record with the selected model ID, total elapsed milliseconds and a bounded sequence of stage names and elapsed offsets. The optional SQLite column is null on existing messages and deleted with the message. Citation counts and outcomes come from the saved answer.
