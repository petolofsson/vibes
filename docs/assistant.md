# Optional assistant design

The owner deferred implementation until the rest of vibes is complete. This document records the proposed design for that later work. Once available, a disabled shortcut may explain settings. It must not initialize a client, read provider keys, spawn a model, allocate a worker, start a timer or make a request.

| Mode | Allowed model context |
|---|---|
| Disabled | None |
| Local only | Explicitly configured local endpoint, user prompt and previewed permitted records only. No fallback on failure |
| Minimal cloud | Disclosed provider, current request only by default. Keep library, personal history and identifying context local |
| Personalized cloud | Separate, revocable grants for each data category and an exact context preview. Provider rights still apply |

Catalog searches still contact the music service. Disclose that separately. Keep conversation storage off. Show provider, usage, shared fields, stop, clear, regenerate and deletion of saved keys, profiles, history and embeddings. Do not retain prompts in CLI history or diagnostic output. Offer stdin and an in-app editor.

## Delivery order

1. Configure Ollama or an OpenAI-compatible endpoint explicitly. Probe only with consent. Test endpoint identity, locality, cancellation, schema adherence, streaming, usage reporting and limits. Later evaluate LM Studio, llama.cpp, OpenRouter, Gemini and Anthropic individually with the same suite. Unsupported capability means unavailable.
2. Offer read-only search and contextual prompts. Permit only bounded typed catalog search, current and selected tracks, related music and explicitly permitted library reads. Resolve opaque IDs in application code. No arbitrary URL, path, shell, SQL, generic network or approval tool.
3. Build Playlist Studio. Convert the request into typed mood, language, era, activity, vocals, exclusions, duration, explicit-content preferences, familiarity and energy progression. Have Rust query permitted providers, check every candidate ID, deduplicate, rank, space artists, total known durations and disclose unknowns or unmet constraints. Keep inferred traits distinct from source facts.
4. Render editable native rows. Lock, replace, reorder, play and queue through ordinary actions. Refine while preserving locked IDs. Revalidate availability at play time. Bind a human confirmation to the exact remote change, account, ownership and current revision. Offer conversational controls only after preview safety passes.
5. Evaluate opt-in personalization, smart rules, adaptive batches and embeddings last. Prefer deterministic counts, filters, shuffling and timers. Keep restricted metadata out of models and derived profiles until independently cleared.

Proposed limits per turn are 8 tool calls, 45 seconds total, 4,096 input tokens, 1,024 output tokens, 256 KiB streamed response, 100 candidate records, one active request and at most one transient read retry inside the same budget. Require a configured spend ceiling and known upper cost before metered calls. Cancel when any ceiling is reached. Discard invalid or stale partial plans. Never retry a write automatically.

## Adversarial acceptance

Use fake providers without accounts. Request two hours of late-night instrumental jazz, favoring unfamiliar artists. With history unavailable, label familiarity unknown. Lock the first three IDs, request more piano and deduplication, verify locks, spacing, totals and disclosed shortfalls. Inject a nonexistent ID, a malicious playlist description, a changed account, malformed tool JSON, a provider timeout and a lost acknowledgement. Reject invalid plans, cap retries and confirm zero writes without approval. Compare playback and request counters with AI absent, local-only, cloud denied and interrupted.
