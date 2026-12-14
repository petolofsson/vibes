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

## Phase 6.1 · Logarithmic volume · 2026-12-14

Store one [volume position](../../src/playback.rs) from 0 to 30. Reserve step 0 for zero gain and force decoder mute there. Manual mute stays independent so raising the level from zero restores sound only when manual mute is off. Steps 1–30 span −60 to 0 dB in 29 equal intervals. Convert dB to amplitude with `10^(dB/20)`. The desktop slider reports the normalized position and snaps writes to the nearest step.

The old startup value of 64 produced about −11.63 dB under [mpv’s cubic volume mapping](https://github.com/mpv-player/mpv/blob/v0.42.0/player/audio.c#L161-L170). The nearest new level is step 24 at −12.41 dB.

## Phase 6.1 · Smooth volume changes · 2026-12-14

The initial implementation inverted the cubic mapping for each step. [mpv’s output mixer](https://github.com/mpv-player/mpv/blob/v0.42.0/audio/out/ao.c#L572-L604) applies one gain per buffer, so a change can create a discontinuity. Keep that mixer at unity for audible levels and force both zero volume and mute for silence. Request a 50 ms audio buffer to limit the delay before a change reaches the output.

The [adapter](../../src/audio/ipc.rs) sends the selected amplitude over private IPC to a fixed FFmpeg filter graph. A 35 Hz single-pole low-pass filter smooths the gain signal, reaching 99% of a change in about 21 ms. [amultiply](https://ffmpeg.org/ffmpeg-filters.html#amultiply) scales each music sample by that signal. Only the numeric gain comes from the player. Seed the graph with the current gain before loading or seeking because mpv resets the graph and buffers samples before playback restarts. Confirm the filter accepts commands before resuming.

Recheck the [gain mapping](../../tests/playback.rs) and [decoded transitions](../../src/audio/volume_test.rs) with changes to the backend. The PCM test uses a generated signal and sends no audio to speakers. It cannot establish the cause of noise on a particular device.
