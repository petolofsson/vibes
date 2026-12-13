# ADR 0002 · Audio isolation

**Approved for Phase 2 · 2026-12-12**

The player needs audio-only operation, event-driven progress, a replaceable backend and private source delivery.

Prefer a single persistent mpv child with an inherited bidirectional Unix socket and typed JSON commands. Only the supervisor can issue a small fixed command set. Disable user configuration, scripts, terminal control, video, auto-discovery, external resolvers and playback history. Keep links and media references off the command line.

- Linking libmpv could reduce IPC overhead. It introduces native ABI, licensing, unsafe boundary and shared crash risks.
- One invocation per track simplifies setup but pays repeated startup cost and makes event continuity harder.
- A public or discoverable mpv endpoint exposes much more authority than playback controls need.

The supervisor must handle event ordering, process exits, patched dependency checks and secure descriptor inheritance. Verify these on the oldest proposed builds with owned fixtures in Phase 2. Reopen if private IPC or cleanup fails. [mpv IPC manual](https://mpv.io/manual/stable/#json-ipc) and [threat model](../threat-model.md).

## Phase 2 observations · 2026-12-12

The [Linux implementation](../architecture.md#phase-2-implementation) passed the [local playback checks](../acceptance.md) with the system mpv 0.42.0 package. Each session controlled its own child, including during simultaneous playback and shutdown. Retain the private socket design. The pinned source path depends on Linux procfs. Review an equivalent mechanism and qualify packages on each remaining target before enabling playback there.

## Phase 6 · Seeking streamed audio · 2026-12-13

The private Linux preview sends audio to mpv through a forward-only anonymous pipe. The decoder cannot reposition that input. A start offset alone began playback at zero on generated WebM and fragmented MP4 streams. Fragmented MP4 also reported only the buffered duration at first. Use a single positive, finite `dur` hint up to 24 hours from the validated stream URL to supplement the decoder duration.

The [IPC adapter](../../src/audio/ipc.rs) pauses mpv and seeks only inside its reported range. For a distant forward jump, advance through successive buffered windows without playing intermediate audio. The [stream worker](../../src/youtube/direct.rs) checks for newer requests between steps, allows up to 30 seconds to position an open stream and confirms decoder time before publishing the seek. Apply the latest pause, volume and mute settings on arrival.

A rewind before the retained window closes the pipe, stops the current file and opens a new validated response for the same song. Allow one reopen per seek revision. Reuse the same isolated decoder and the existing short-lived link cache. Keep the 4 MiB forward and 2 MiB backward cache limits. Reading through to the requested point costs bandwidth and time, especially on long recordings. The decoder never receives a network address and no media file is written.
