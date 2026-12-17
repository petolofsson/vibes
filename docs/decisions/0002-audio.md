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

## Phase 6.1 · Whole-song buffering · 2026-12-17

The listener wants media outages to affect the wait between songs. For authorized in-app YouTube Music, finish the transfer before sending audio to mpv. Only the current track may occupy this buffer. A rewind beyond mpv’s window now replays the same bytes through a new pipe, superseding the earlier network reopen. The decoder retains its own 4 MiB forward and 2 MiB backward limits.

Keep the existing 128 MiB ceiling on encoded audio. At 160 kbit/s a four-minute track uses about 4.6 MiB plus container overhead. Large recordings can exceed the proposed 40 MiB active core target and take longer to start. Show progress and honor cancellation. Keep next-song preparation limited to its link. Account expiry and decoder errors can still stop playback.

## Phase 6.1 · Progressive buffering · 2026-12-17

The listener wants playback to start while the song is still arriving. This supersedes the requirement above to finish the transfer before starting mpv. Keep the same memory and decoder limits. A single growing buffer supplies the pipe as bytes arrive. Pause and rewind leave the producer running. A skip, stop or session exit cancels both.

A connection drop before the song is complete can still cause a stall. Keep feeding verified bytes during retries. If the transfer fails, allow the decoder to finish the available audio. Treat the end of a partial response as a transfer failure and preserve the position for recovery. Only a complete transfer and a decoder end can advance the queue. Next-song preparation remains limited to one link.

## Phase 6.1 · Next-song preload · 2026-12-17

The listener approved preloading about ten seconds of one upcoming song. This supersedes the earlier link-only limit in private YouTube Music playback. Disclose the additional media request at sign-in and renew private playback agreements. Keep the existing browser playback agreement.

Let the current transfer finish first. During playback, use a fresh signed link for one range starting at zero. Estimate the bytes from encoded length and duration, with a fallback of 200,000 bytes at 160 kbit/s and a ceiling of 512 KiB. Variable bitrate and container headers affect the actual time covered. A short song may fit entirely. Apply the same media validation as foreground playback. Abandon failed preloads without spending playback retries.

On advance, reuse a completed preload only for the matching track and URL. Continue at the first missing byte with the same validated source and any strong ETag. Cancel unfinished work on early skip, queue edits, stop, quality changes or session exit. Keep one decoder and make no gapless guarantee.

## Phase 6.1 · Decoder reuse · 2026-12-17

The [transition measurements](../performance.md#private-audio-transitions) showed that restarting mpv cost about 37 ms even when the next song was ready. Hand the existing process to the next playing generation only after the transfer succeeds, the decoder reaches EOF and the player accepts the end. Use a fresh pipe and a new mpv playlist entry. Check the old process with a bounded stop command and replace it on failure. Open the foreground request concurrently so a cache miss can overlap output drain or initial decoder startup.

A skip, a superseded seek, a failed transfer, a stop or a session exit still retires the decoder. Keep existing limits on connections, retries and buffered audio. Measure output timing separately before promising gapless playback.
