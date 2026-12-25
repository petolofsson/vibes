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

## Phase 6.1 · Playlist picker · 2026-12-23

Allow `vibes add` to open the picker in the first eligible Linux in-app YouTube Music player. This narrows the earlier deferral of CLI control. Keep the existing foreground session in charge of selection, review and saving. Use a versioned Unix socket under a private runtime directory and check peer identity on both sides. Exchange only fixed request and status bytes. A successful response means the picker opened. The first implementation covered only the picker.

## Phase 6.1 · Running player commands · 2026-12-24

The owner selected [eight commands](../../plan.md#cli-controls-for-a-running-player). Extend the existing listener in the first Linux in-app YouTube Music session, including read-only playback. Keep the original one-byte picker request for compatibility. Use bounded, typed messages for the other commands. The foreground session applies changes and reports accepted requests. Only the player can confirm a playlist save.

Keep local paths and playback flags local. Search a single bare title with the existing catalog permission. Play the first available song in provider order and preserve the remaining queue. Reject delayed results when the caller disconnects, playback changes or a dialog opens. See the [control boundaries](../threat-model.md#youtube-music-player-controls).

## Phase 6.1 · Duplicate launches · 2026-12-25

Two builds could play at once while CLI commands reached only one. Take the existing private directory lock before opening the Linux player and keep it through shutdown. This includes source selection, interactive sign-in, external browser mode and audible local playback. A competing launch exits with status 5. Only an in-app Music session accepts commands. Keep explicit demo, silent decoding, offline checks and client commands available.

The lock works across builds using the same directory, including older players that already hold the listener lock. It cannot detect an older player that started without the lock. Without `XDG_RUNTIME_DIR`, reserve a per-user abstract socket name for the lifetime of the process. This separate fallback provides no CLI endpoint. Refuse an explicitly configured unsafe directory.
