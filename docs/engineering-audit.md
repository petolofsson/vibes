# vibes engineering audit · Phase 6.1 · 2026-12-13

The independent engineering review identified 14 concerns and proposed 15 implementation steps. This pass covered steps 1–14, including tests and the small module extractions. Step 15 changes navigation and remains a separate design decision. The original review was a local build artifact. This record uses the resulting source locations and can be read after a clean build.

## Findings and evidence

| Review finding | Result | Regression evidence |
|---|---|---|
| 1 · Queue and Google access | Remove is restricted to Queue. Google connections in the browser is the default route for managing access. A configured `revoke` shortcut opens a separate warning with Back selected. It is unbound in [shortcuts.toml](../src/shortcuts.toml). | `queue_remove_never_opens_account_access` and `only_deliberate_confirmation_revokes_once` cover custom Remove, repeated Enter, cancellation, tiny resize and exactly one deliberate fake revocation. |
| 2 · Failure after seek | An older failure pauses playback and keeps the requested time and duration for retry. The reproduced error previously moved 75 seconds back to 10 seconds. | `src/playback.rs:238`, `tests/playback.rs:215` |
| 3 · Hidden network reads | [Shared visibility](../src/app/visibility.rs) removes the Lyrics and Comments targets while Help replaces the panes. The readers cancel pending work, reject obsolete results and resume on visibility. | `tests/input.rs:2092`, `src/youtube/session.rs:1171,1215` exercise resize, permission and the 350 ms delay. |
| 4 · End during a newer seek | A superseded end requests a fresh generation at the desired time for the same queue occurrence. Only a current natural end advances playback or radio. | `src/local.rs:41`, `src/youtube/session/player.rs:210`. Controlled delivery tests in `src/audio.rs:329`, `src/youtube/session.rs:1795` and `tests/playback.rs:131`. |
| 5 · Broken dialog edge | [Overlay clearing](../src/ui.rs) clears a wide character spanning either boundary. Closing Search restores the title. | `src/ui.rs:244`, `tests/input.rs:1754` check terminal updates with wide, joined and combining characters. |
| 6 · Audio during permission prompts | [Prompts](../src/youtube/session/prompts.rs) keep one input owner. The [stream](../src/youtube/direct.rs) coalesces progress and holds a terminal result once. The player can advance after dismissal. | `src/youtube/direct.rs:536`, `src/youtube/session.rs:1696` cover completion, failure, resize, cancellation and timeout. |
| 7 · Editor remapping | [Input](../src/app/input.rs) and [hints](../src/ui/controls.rs) use the editor's eligible single-key aliases. Printable input stays literal. | `tests/input.rs:2188` covers function keys, Ctrl, Alt, Vim typing, paste, mouse dismissal and reload. |
| 8 · Sidebar contract | **Deferred.** The signed-in rail can remain visible at 80×24. The [brief](../BRIEF.md#navigation) specifies one working pane and temporary sidebars. The latest signed-in layout and tests still show the rail. | `src/app/visibility.rs:27`, `src/app/navigation.rs:230`, `tests/input.rs:1247,1323`. Preserve current behavior until the compact layout is settled. |
| 9 · Queue Filter | Empty text maps directly to queue order. Typed queries keep matching occurrence positions keyed by text and queue revision. Rendering borrows visible labels. | `src/app/dialogs.rs:61`, `tests/input.rs:2235` cover duplicate titles, Unicode case, removal, appending and no matches. |
| 10 · Destination preview | The destination picker and confirmation share the same scope. Signed-in additions say “session only”. | `src/app/dialogs.rs:125`, `tests/input.rs:2286` cover demo, local and signed-in paths without provider writes. |
| 11 · Placeholder selection | The unloaded playlist row gets a highlight or plain cursor only when the list owns focus. | [List renderer](../src/ui/list.rs) and `tests/input.rs:2269`. |
| 12 · Graphics recovery | The writer commits placements after flush. Interrupted output and panic recovery attempt to clear the app's reserved graphics IDs before leaving the screen. A permanently broken output stream can still prevent cleanup. | `src/terminal/edges.rs:241` and [panic PTY](../tools/check_panic.py). Before the fix a synthetic panic sent 26 tiles with zero explicit deletes. Both UI and worker panic paths now delete their tiles before restoration. |
| 13 · Shuffle invariant | Restoration verifies the playing occurrence before mutating order or undo state. An inconsistent order returns an explicit error. | `src/playback.rs:398` and the deliberately inconsistent duplicate fixture in that module. |
| 14 · Shutdown and file errors | Decoder shutdown distinguishes graceful exit, forced exit, failed kill and failed wait. Cancelled lyric reads stay file errors. Terminal restoration precedes final worker cleanup on exit. | `src/audio/ipc.rs:182,434,474`, `src/youtube/session/player.rs:561,575`. After the two-second grace period the final child wait remains unbounded if the OS cannot complete termination. No detached reaper was added. |

## Rendering and diagnostics

[Frame presentation](../src/terminal/frame.rs) runs resize, target selection, rendering, hit-map replacement and optional graphics output in one synchronous frame. The two event loops retain their own I/O and playback policies. See [architecture](architecture.md) for the ownership boundaries.

The [Search test](../tests/input.rs) checks the hit map from the actual draw. The [graphics test](../src/terminal/edges.rs) follows live placement IDs across Search, typing, an unchanged frame, compact resize, dismissal, submission, Help and exit. Three disposable broken variants each failed as intended when both sidebar descriptors disappeared, only Info disappeared or an explicit delete was omitted. No golden images were replaced.

The resize test rendered 1,088 frames across the breakpoints in both directions with padding on and off, four sidebar choices and both signed-in playback modes. All six themes matched the picker and sidebar fills and strokes at 119×41 and 80×24. A separate local Ghostty VT check accepted and cleared 20 synthetic screens across five sizes. These checks cover protocol output and simulated cells. Physical pixels and font alignment still need a terminal check.

### Debug demo trace

Use a fresh filename. Start the offline demo, open a filter, resize, close the filter and quit normally.

```sh
VIBES_TRACE="$PWD/target/demo-$$.trace" cargo run --locked --offline -- --no-config --demo
```

[Trace format](../src/diagnostics/trace.rs) begins with a version and overwrite count. Each frame lists sequence number, width, height, surface mask, focus, overlay kind, playback generation and seek revision. The mask adds 1 for Browse, 2 for Info, 4 for player and 8 for dialog. In a split graphics-capable layout, 7 → 15 → 7 shows a dialog opening and closing while both sidebars remain registered. If a sidebar disappears while its bit remains set, inspect the writer and terminal output next. Text fallbacks can legitimately report zero.

Only the latest 256 records are retained, with a 64 KiB output limit. A new private file is created after normal terminal restoration. Debug demo only. A signal, panic or release run leaves no trace. [Aggregate event and draw timings](refactoring.md) remain available separately. No query text or raw events are recorded.

## Linux measurements

A single profiling run of the 120×35 synthetic demo used the text-only PTY in [baseline.py](../tools/baseline.py). The harness now isolates terminal capabilities and drains the PTY during shutdown. This avoids inherited graphics commands contaminating samples or blocking the child on exit.

| Metric | Result |
|---|---|
| Warm first frame, 50 launches after five warm-ups | 1.246 ms median, 1.393 ms p95 |
| Paused navigation, 1,000 keypresses | 0.075 ms median, 0.107 ms p95 |
| Paused after 30 s settling, 30 s sampled | 0.000036% of one core, zero frames, zero output bytes |
| Simulated playback, same intervals | 0.01549% of one core, 31 frames, 4,636 bytes |
| Both states | 7,056 KiB RSS, three threads, 16 descriptors, no child process |
| Stripped release executable | 6,314,088 bytes |

A separate optimized fixture rendered a 10,000-entry local queue with long synthetic Unicode titles at 120×35. It reused hit storage, reset the buffer outside the timer, discarded ten renders and measured 100 more. The first query scan, terminal and decoder are outside these numbers.

| Queue Filter repaint | Before median / p95 | After median / p95 |
|---|---|---|
| Empty | 5.428 / 5.534 ms | 0.063 / 0.065 ms |
| Unchanged query with no matches | 5.031 / 5.110 ms | 0.044 / 0.045 ms |

A changed query still scans titles. These samples do not measure live streaming, device audio, emulator painting or cold starts. See the [full performance protocol](performance.md).

## Verification

Run from the checkout on Linux with the cached dependencies, private loopback, test D-Bus, the reviewed local resolver, ffmpeg and mpv available. The host checks use synthetic data, private buses and silent audio.

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --no-default-features
cargo test --locked --offline --workspace
cargo test --locked --offline --workspace --all-features
cargo test --locked --offline --workspace --all-features -- --ignored --test-threads=1
cargo build --locked --offline
cargo build --locked --offline --release
python3 -B tools/check_input.py
python3 -B tools/check_login.py
python3 -B tools/check_playback.py
python3 -B tools/check_catalog.py
python3 -B tools/check_trace.py
cargo build --locked --offline --profile profiling
python3 -B -c 'import sys; sys.path.insert(0,"tools"); import baseline as b; b.BINARY=b.Path("target/profiling/vibes"); b.main()' --output target/engineering-profile.json
```

Passed 216 minimal, 218 default and 218 all-feature tests. The ten additional Linux host tests passed separately, including the resolver version check. The configurations overlap. The 43 signed-in session tests use simulated accounts. The PTYs covered remapping, consent, denial, restoration, 1×1 resize and recovery, synchronized lyrics, seeking, retry and independent players.

## Remaining work

1. Reconcile the 80×24 layout with [the sidebar decision](decisions/0004-layout.md). The recommendation is to follow the brief and use a temporary overlay. Verify independent pins, returning to the same selection, resizing and restart before enabling persistence.
2. Check Search, Queue and the picker with the owner's terminal, font and display scale. Exercise wide titles, close and reopen both panes, then quit with a dialog open.
3. Check sustained YouTube Music listening, seeking near the end and recovery on the intended account. No real login, provider write, revocation, hardware audio, graphical desktop, macOS or distribution matrix was exercised during this pass.
