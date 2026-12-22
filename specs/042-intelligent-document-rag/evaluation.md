# Frozen 042 evaluation
Selected before code changes on 2026-12-22, using local public AirQA inputs and the previous 041 comparison.

- Development only: all 041 cases including tables 0b1cad and 13a0a5, chart 14ec99, diagram 08a9f1, paraphrases and missing-data probes. Test lookup, complete proof, absent evidence and Auto cold/warm.
- Held apart by PDF for this change: 12a70e, 16e480 and 179702. Do not use their text, answers or geometry for tuning. Keep failures in denominator. Record semantic and literal disagreements separately.
- Offline: synthetic single-paper comparisons, ambiguous metrics, missing data, visual geometry, source changes, cancellation, health/key and quota errors. Keep labels out of prompts. Use the workspace tests without credentials.
- Count live requests, time to completion, refusals, errors, source and quote resolution, manual evidence sufficiency, provider usage where observed. No published leaderboard claims.
