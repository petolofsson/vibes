# ADR 0001 · Session ownership

**A · Approved 2026-12-12 for Phase 1**

The UI must feel immediate at 80×24 and remain optional for future session control. Core memory includes every in-process library. Separately report helpers.

| Choice | Benefit | Cost |
|---|---|---|
| A · Single foreground Rust application with typed effects | One writer, deterministic replay, direct shutdown. Easiest offline prototype | Blocking calls would stall input. Needs explicit offloading and bounded queues |
| B · Independent session service and UI client | Detach and multiple clients from day one | Persistent memory, version skew, process lifecycle, additional IPC and authentication |
| C · Foreground app with independently mutable worker state | Direct access to component state | Ordering, recovery and replay become harder to verify |

Use A with stable Rust, Ratatui, Crossterm and Tokio. The playback child in [ADR 0002](0002-audio.md) has no authority over navigation or account state. Start single-threaded for the executor and measure two workers under contention. Revisit B only with measured need for detach, a reviewed peer protocol and evidence of idle cleanup. [Design and diagrams](../architecture.md).

## Phase 5 · Local playback

The owner requested media keys, system controls and background playback and deferred CLI playback controls. Keep one application process per queue. The local player can run headless as a shell job or interactively. Reuse its player and supervisor. An optional Linux [MPRIS service](https://specifications.freedesktop.org/mpris/latest/) exposes limited controls on the local desktop only. No permanent daemon, CLI socket or account integration. Check resource use and platform behavior in review.
