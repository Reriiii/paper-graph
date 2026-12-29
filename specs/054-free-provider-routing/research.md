# Decisions
Use Google's OpenAI-compatible chat endpoint with a server-only GOOGLE_API_KEY. Use a fixed OpenRouter free model with explicit zero price caps. Groq and Gemini use the same URLs on paid accounts. Require operator confirmation before enabling this configuration. The user reports no payment methods set. Exclude unverified services and never infer billing from the presence of a key.
- [Google interface](https://ai.google.dev/gemini-api/docs/openai)
- [OpenRouter price caps](https://openrouter.ai/docs/guides/routing/provider-selection)
- [Groq limits](https://console.groq.com/docs/rate-limits)
- [Gemini pricing](https://ai.google.dev/gemini-api/docs/pricing)
