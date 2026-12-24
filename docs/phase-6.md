# Phase 6 review

See the [roadmap](../ROADMAP.md) for the latest verification and the [handoff](../handoff.md) for pending checks. The [Phase 6.1 checkpoint](#phase-61-checkpoint) records earlier Linux results and the owner’s live playback result. The [native platform ledger](platforms.md#compatibility-ledger) remains open. The [demo samples](performance.md#results) record the source and lockfile hashes for the tested player.

## Linux preview 1

Published [v0.1.0-preview.1](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1) on 2026-12-24. The tag points to `af1fc73a2594f55f7b025618c2a188b03f559f7e`. The executable reports `vibes 0.1.0`. Use the archive’s `COMMIT` file to identify the exact build.

The default desktop build used Rust 1.96.0 with locked, vendored dependencies on Ubuntu 22.04 x86-64. The archive contains `vibes`, both Vibes Mono 1.02 editions under `assets/fonts/`, licenses, a README, `COMMIT` and `RUSTC`. Packaging sorted the tar entries by name, used numeric owner and group 0, set timestamps to the source commit time and compressed with `gzip -n`.

Both anonymous downloads matched the originals byte for byte. Run `sha256sum --check SHA256SUMS` alongside the archive. The [formula](../Formula/vibes.rb) pins the same digest.

```text
91ab4a1477a7e5531a7a545e6bed86636c228a000cca6ed0b80c1bb1aff0db2c  vibes-linux-x86_64.tar.gz
```

| Check | Result |
|---|---|
| Packaged executable | Setup, repeat setup, doctor, configuration creation and validation, and demo search passed in Ubuntu 22.04, 24.04 and 26.04, Debian 13 and Arch containers with system D-Bus libraries. |
| Local tap | Install, reinstall, formula tests and removal passed. Repeat setup preserved an edited theme. |
| [Public tap](../README.md#homebrew-on-linux) | Linuxbrew 6.0.9 installed into an isolated prefix with a fresh home and download cache. The executable matched the download. Formula tests and both font checks passed. Setup found the command on `PATH` without creating another link. Interactive setup and the silent demo both restored the terminal on exit. Uninstall and untap passed. |
| [GitHub Actions](https://github.com/petolofsson/vibes/actions/runs/51494727858) | The later formula commit `09a950e` passed Ubuntu and macOS 15 offline checks, formatting, dependency checks, Linux image tests and Ready for review. The private preview job was skipped on the public repository. |

These checks cover installation and offline use. The [native platform ledger](platforms.md#compatibility-ledger) tracks desktop integration and playback separately. No live sign-in, listening or restart took place during packaging.

## Phase 6.1 checkpoint

### Playback reliability

**2026-12-21 · Linux · private playback update.** All 32 transfer checks passed, including interrupted requests, combined MP4 playback with video off and saved audio replay with lookup disabled. The [35-second release run and resolver measurements](performance.md#resolver-reuse-and-saved-audio) used generated audio and synthetic format data. The separate resolver process held about 58 MiB after 128 additional lookups. The [earlier live timings](performance.md#live-playback-timings), queue wrap and eight-hour run predate resolver reuse.

The owner requested a restart and deferred further listening. The updated `--youtube` process started. Neither that launch nor a prefetch redirect warning confirms the result for the previously denied song. Live switch times, audible continuity, radio after a playlist and sustained memory with the resolver remain open.

**2026-12-20 · Linux · working tree based on `c42a982`.** The [audio decision](decisions/0002-audio.md#phase-61--buffered-listening-and-queue-intros--2026-12-19) covers the RAM buffer and queue. The [provider decision](decisions/0003-providers.md) covers consent, link expiry and the single verified media redirect. See the [disconnect measurements](performance.md#buffered-playback-during-a-disconnect) and [automated check](../handoff.md#run-the-test).

| Offline check | Result |
|---|---|
| Default and all-feature workspaces | 379 passed and 34 ignored in each |
| Minimal workspace | 377 passed and 31 ignored |
| Media transfer tests including loopback and silent playback | 25 passed |
| Additional silent decoder tests | 4 passed |
| Formatting, strict Clippy for full and minimal features, release build | Passed |

The [release runner](performance.md#automated-playback-checks) pairs immediate skips with and without preparation, checks for duplicate opening requests, tests timing diagnostics against a known failure and runs the focused transfer and decoder suites.

To repeat the workspace checks from the repository root, use cached dependencies, isolated XDG directories, local loopback access, FFmpeg and mpv. The focused transfer suite also runs ordinary tests counted in the workspace totals. The commands below skip the separate performance measurements and resolver installation check.

```sh
cargo fmt --all -- --check
for features in --all-features --no-default-features; do
    cargo clippy --locked --offline --workspace --all-targets "$features" -- -D warnings || exit 1
done
cargo test --locked --offline --workspace -- --test-threads=1
cargo test --locked --offline --workspace --all-features -- --test-threads=1
cargo test --locked --offline --workspace --no-default-features -- --test-threads=1
cargo test --locked --offline --bin vibes youtube::direct::transfer::tests:: -- --include-ignored --skip measurements --test-threads=1
cargo test --locked --offline --bin vibes youtube::direct::tests:: -- --ignored --skip resolver_preflight --test-threads=1
cargo build --locked --offline --release --bin vibes
```

WebM and MP4 advanced from one to three seconds in 1.979 and 1.961 seconds respectively while the server withheld the resumed response. After an underrun and two 503 replies, the WebM clock reached five seconds within 436 ms of a short refill. A new [offline test](../src/youtube/direct/transfer/tests.rs) waits for full transfer, closes the listener and pauses playback. A seek to six seconds stayed paused. Both formats resumed, reached the end without retrying and advanced one queue entry. The rate-limit case stayed on the current entry.

The release passed the desktop registration, mpv path and resolver version check with `login --authorized-audio --read-only --no-cache --no-config --check`. The [session measurements](performance.md#session-memory-and-recovery) separate generated audio from live counters.

The [switch tests](performance.md#first-selection-and-manual-switches) verified reuse across WebM and MP4. An interrupted IPC command left a pending reply. The worker rejected that decoder and playback started on its replacement. A 65-second release session after the timing changes exercised four starts, reconnected at byte 102,030 and closed cleanly.

**2026-12-21 · Live YouTube Music.** The owner previously heard the affected song, retained the queue and confirmed seeking in both directions. An error from a launch with logging disabled remains unidentified. On the optimized release, the [read-only session with timing enabled](performance.md#live-playback-timings) recorded 11 actions reaching Playing. Two prepared switches took 7–8 ms. One switch with an available link took 53 ms. Two others took 1.26–1.30 seconds, including more than a second in the combined lookup and shutdown stage. The first song recovered from a denied link in 2.87 seconds. The [log summary](troubleshooting.md#reading-signed-in-player-errors) now includes recovered attempts and excludes failed or interrupted ones from successful timings. First audible sound, live connection loss and remembered renewal remain unverified.

**Sustained playback.** The [eight-hour test](performance.md#eight-hour-playback-check) on the earlier build made 160 starts with one decoder and closed cleanly. The updated release passed a separate [905-second queue wrap](performance.md#session-memory-and-recovery). A six-minute live sample peaked at 24.0 MiB core RSS. The 30-minute generated recording exceeded the 40 MiB core target in all six trials.

### Spotify terminal player

**2026-12-21 · Linux · source build.** The [separate test player](../examples/spotify_stream.rs) now asks for a Spotify Connect device by default. Use `--browser-player` to request browser audio. Simulated device selection, transfer and queue recovery passed. Live Connect playback still needs verification with an authorized Premium device. The December 16 ZIP is unchanged.

**2026-12-16 · Private Linux x86_64 build** — The owner reported that the tester’s Spotify TUI run worked. The package supplied was `vibes-spotify-tui-linux-x86_64.zip`, build `9393e91-local-c2fd3090727c`. This is one overall result. The browser, distribution, use of other Spotify devices and individual checks for sound, navigation, queue transitions and exit were not reported separately.

The December 16 build used the browser path in the [test procedure](../INSTALL_SPOTIFY_STREAM.md) with a Premium account and a ten-minute session. After sign-in and **Enable audio**, the shared Ratatui player handled search, playlists, queue and playback controls. The browser tab played the stream. Local verification covered extracted checksums, terminal consent and cancellation, simulated catalog and playback events, and the browser page with a simulated SDK in light and dark Firefox. Repeat the individual checks on the next build and record only the outcomes.

### Two-launch check

**2026-12-14 · CachyOS x86_64** — After the [resolver fix](#resolver-selection), the owner confirmed that sign-in and private playback worked on [both launches](../handoff.md#run-the-test) of `./target/release/vibes login --authorized-audio --remember`. This adds partial live evidence for T09 and T10 on one host. The owner did not report prompts, timings, individual controls or a natural track transition separately. Grant expiry and rotation remain unverified.

### Resolver selection

**2026-12-14 · CachyOS x86_64** — Reproduced the [earlier mismatch](#sidebar-edge-checks) with the ignored version test on the host. After the [selection change](decisions/0003-providers.md#phase-61--private-resolver-selection--2026-12-14), all three commands below passed. The sandbox maps root ownership to UID 65534, so the protected executable checks require the native host.

```sh
cargo build --frozen --release
./target/release/vibes login --authorized-audio --remember --check
cargo test --frozen --bin vibes youtube::direct::tests::resolver_preflight -- --ignored --exact
```

[Fixtures](../src/youtube/direct/resolver.rs) checked version mismatch, first match, empty stdin, reuse, replacement, lost trust, a change during the probe and cancellation. The frozen workspace suites including ignored tests with four test threads passed 293 tests on minimal and 298 each on default and all features. These include synthetic saved grants, collection restoration, silent stream playback and recovery. Formatting and strict all-target Clippy passed for minimal and all features.

With a synthetic desktop registration and isolated settings, the release returned `missing_dependency` (exit 4) with only the mismatched system copy available. The same check passed three times with both paths. External login validation passed with only the system copy. See [measurements](performance.md#resolver-selection).

- The three frozen release builds passed. Minimal and all-feature builds used a separate target directory to preserve the desktop binary. [Simulated sign-in](../tools/check_login.py) passed for desktop and minimal with the manual link. [Terminal input](../tools/check_input.py) passed at 80×24 and 120×35 with mouse on and off. [Isolated installation](../tools/check_review.py) passed both tmux journeys, upgrade and removal.
- [Silent local playback](../tools/check_playback.py) with `--formats` passed WAV, FLAC, Ogg and MP3, transport, end of track, retry, child recovery and shutdown. No native audio device was opened.
- Offline Cargo audit used 1,641 cached advisories for 245 dependencies with fetching and yank checks disabled. Cargo deny passed offline with duplicate version warnings. Machete found no unused dependencies.

### Sidebar edge checks

**2026-12-14 · Linux** — All 82 [input tests](../tests/input.rs) passed in each build. Repeated outward movement kept the focused pane, selected row, active Info tab and Esc destination. The tests covered pinned and temporary sidebars, six sizes from 40×10 to 120×35, demo and signed-in fixtures, Tab, Shift+Tab and remapped keys. The rebuilt desktop release passed [terminal checks](../tools/check_input.py) at 80×24 and 120×35 with and without mouse capture. The 120×35 mouse test also checked pins after relaunch.

The standard frozen workspace suites passed 280 tests on minimal and 282 each on default and all features. The [isolated installation check](../tools/check_review.py) passed both tmux journeys, resizing, upgrade and removal on the host. Rebuilt the desktop release afterward. Formatting, strict Clippy for minimal and all features, and both minimal and desktop frozen release builds passed.

With the single failing `youtube::direct::tests::resolver_preflight` excluded, the extended suites including ignored tests passed 288 cases on minimal and 293 each on default and all features.

**Playback prerequisite** — The host passed `vibes login --authorized-audio --remember --check`, which at the time checked executable paths only. The separate offline version test failed. The first protected path, `/usr/bin/yt-dlp`, reported 2026.12.12. The second installation reported the [required 2026.12.06](authentication.md#private-audio-preview). The player stopped after the first path. The [subsequent fix](#resolver-selection) kept both installations and the version pin. The owner later [confirmed playback on both launches](#two-launch-check).

### Browse and Search checks

**2026-12-14 · Linux** — After correcting where Search opens, the [workspace checks](#repeat-the-checks) passed 288 tests on minimal and 293 each on default and all features, including ignored cases with four test threads. Formatting, strict Clippy for minimal and all features, and the minimal and desktop frozen release builds passed.

- The [input tests](../tests/input.rs) checked layout C at 120×35 and 80×24. With Browse focused, the shortcut and header opened the popup. Selecting the sidebar field kept a long Unicode draft inline. The editor kept its draft and location down to 60×15 and back. Enter sent the same query once from either location. Esc preserved the scrolled menu. Remapping or disabling the shortcut preserved mouse access.
- Both sizes of the [offline prototypes](previews/browse/index.html) passed alignment, expansion and selection checks without Account at six browser widths from 320 to 1440 pixels.
- The [terminal checks](../tools/check_input.py) passed with and without mouse capture. [Installation and tmux](../tools/check_review.py) passed. The [simulated login](../tools/check_login.py) verified the browser guidance in both release builds. Run the installer check separately since it can replace the desktop binary with the minimal one during testing.
- The synthetic `second_sign_in_restores_collection_and_tracks_without_reads_or_preload` test once remained on Playlists when it expected tracks. It passed in isolation, in all three suites and in a further default run with normal concurrency. The cause remains unconfirmed. Cache handling is unchanged.
- The host passed `./target/release/vibes login --authorized-audio --remember --check`. These checks used no live Google session. See the [subsequent owner test](#two-launch-check). The terminal font check remains open.

### Player log checks

**2026-12-14** — The [repeatable Linux checks](#repeat-the-checks) passed with logging enabled by default. With ignored cases included, 285 tests passed on minimal and 290 each on default and all features. Both strict Clippy runs, formatting and three frozen release builds passed. The desktop and all-feature executables matched. Cached audit checked 245 dependencies against 1,641 advisories. Offline deny passed with the existing three duplicate-version warnings. Machete found no unused direct dependencies.

- `cargo test --frozen --release --bin vibes terminal::tests::panic_restores_terminal` also passed. [Disposable terminals](../tools/check_panic.py) verified one sanitized panic record each for the UI and worker, no private payload and clean terminal restoration even when a shared directory blocked logging. The [storage tests](../src/diagnostics/log/tests.rs) covered the exact 1 MiB boundary, two backups, lock contention, links and permissions.
- [Input](../tools/check_input.py) verified a rejected live edit, error-only mode and disabling the log. [Login](../tools/check_login.py) verified fixed denial codes with synthetic secrets and isolated state on both builds. The [demo harness](../tools/baseline.py) verified hangup, termination and quiet normal exits. Both builds passed four-format silent playback and decoder recovery. Install, tmux, trace, simulated Spotify and offline catalog fixtures passed.
- In temporary homes, the [fish command](troubleshooting.md#unexpected-exits) read the expected file after a synthetic missing-file error with an unset, relative or absolute state root. Offline `doctor` and `login --check` created no log. A separate desktop demo check sent 360 resize events from 160×50 down to 1×1 and back while toggling Help and changing panes. Host signal delivery passed after a sandbox timeout. The intermittent exit remains unreproduced.
- [Measurements](performance.md#player-log-measurements) cover simulated playback and generated local audio. No real account actions, native audio, container reruns or macOS tests were part of this change.

### Earlier player checks

**2026-12-14 · Linux** — All three [workspace runs](#repeat-the-checks) passed, including the normally ignored host tests. The minimal build passed 279 tests, default and all features passed 284 each. Formatting, strict Clippy and the three frozen release builds passed. Default and all features produced identical player binaries. See the [timings and resource samples](performance.md#results).

- Both builds passed synthetic login and denial, terminal restoration, silent playback in four formats and process recovery. The desktop build also advanced with digital silence on the native device. Signal delivery timed out in the sandbox. The demo and trace checks passed on the host.
- The [input checks](../tools/check_input.py) passed at 80×24 and 120×35 with and without mouse capture, including sidebar pin restoration on relaunch at 120×35. The [private installation test](../tools/check_review.py) passed both tmux journeys, upgrade and removal. The separate Spotify simulation passed.
- The [catalog and Browse fixtures](personalized-home.md) passed with ytmusicapi 1.12.4 and simulated HTTP. The desktop login preflight passed. No live login or music service requests ran.
- Cargo audit checked 245 dependencies against 1,641 advisories and reported no vulnerabilities. Offline deny passed with duplicate versions of base64, syn and windows-sys. Machete found no unused direct dependencies.

The dated results below describe earlier builds unless marked otherwise.

## Interrupted audio

On 2026-12-13 the owner reported “Audio redirect refused” during playback. A loopback 302 reproduced the terminal error. At that checkpoint, redirect responses discarded the link and triggered one fresh lookup for the original track ID. The [current policy](#playback-reliability) permits one verified initial media redirect. The test checks that the redirect destination receives no connection, that a 307 during a resumed read appends no body bytes and that a second failure exhausts the budget. The provider may return another unusable link. No live redirect chain was inspected.

On 2026-12-13 the Linux host passed formatting, strict Clippy for both feature sets, 187 default and 182 minimal tests including ignored cases, the release build and the input, login and silent playback PTY checks. No live service, account or audio output was used.

The [HTTP fixtures](../src/youtube/direct/transfer/tests.rs) cut a ten-byte response after four bytes. The next request started at offset four with the original validator and the same pipe delivered the ten bytes exactly once. A second fixture crossed 10 MiB on one persistent connection and ended with the expected five bytes. Fault cases covered overlapping ranges, a changed validator, an ignored range, another disconnect, expired links and rate limits. The [mpv tests](../src/youtube/direct.rs) simulated link failure during generated WebM/Opus and fragmented MP4/AAC playback. Both fresh decoders reached the previous elapsed second and applied a pause sent during recovery. The existing long seek and rewind cases also passed.

With permission run `./target/release/vibes login --authorized-audio` in Rune. Play several tracks, including one long enough for more than one request. Check a pause and resume, a skip and a seek. If playback stops, note the elapsed time, the short error and whether the library remains visible. Keep links and account data private. Live server range behavior, the original trigger and audible continuity remain unverified.

## Stream seeking

On 2026-12-13 the Linux host passed formatting, strict Clippy for both feature sets, 179 default and 174 minimal tests including ignored cases, the release build and the input and silent playback PTY checks. The [input test](../tests/input.rs) dragged a paused track through several positions, committed once at 3:08 and rejected a stale update. Terminal mouse input passed at 80×24 and 120×35. Local playback still passed seeking and resizing down to 1×1.

The [stream test](../src/youtube/direct.rs) used four-minute WebM/Opus and fragmented MP4/AAC tones with the real mpv null output. The writer stalled during a jump to 3:10. Changing the destination to 2:34 and pausing before resuming the writer reached the new target paused. A jump to 3:32, a short rewind to 3:23, a rewind to 0:12 and a jump to 3:59 all reached their requested seconds. Each format needed one new pipe for 0:12. The test used no account or live media.

For the live check, run `./target/release/vibes login --authorized-audio`. Choose a long track with a known duration. Drag from the start to near the end, pause, click near the start and press Space. Verify sound resumes at the selected point. Check a second drag while the first jump loads. The [audio decision](decisions/0002-audio.md#phase-6--seeking-streamed-audio--2026-12-13) explains the time and bandwidth costs.

## Manual mix refresh

The 2026-12-13 Linux checks passed formatting, strict Clippy for both feature sets, 175 default and 170 minimal tests including ignored cases, and the release build. The mouse and keyboard PTY checks passed at 80×24 and 120×35. The sandbox prevented the login fixture from showing a loopback link. The fixture passed on the host. The catalog helper passed with simulated HTTP responses. No live account or media was used.

The [library tests](../src/youtube/library.rs) advance the clock 30 minutes and vary the selected song. All three sections reuse their latest manual pages. A queue continuation cannot replace Radio. The [session test](../src/youtube/session.rs) checks that reopening Radio starts no helper work, a duplicate refresh shares work, and empty or failed responses preserve the old page and playback. The [input checks](../tests/input.rs) cover the default and remapped shortcut, source song selection, Back and the button from 40×10 through 120×35.

For a live check, run `./target/release/vibes login --authorized-audio` with permission. Select a song, open each section and switch between them during playback. Revisit Radio from Playlists and confirm that it opens immediately. Select another song in a playlist, open Radio and click **↻**. Confirm that the new song appears in the station title and playback continues. Check that Esc cancels an in-flight refresh and sign-out discards the lists.

## Responsive playlists and playback

On 2026-12-13 the Linux host passed formatting, strict Clippy for both feature sets, 170 default and 165 minimal tests including ignored cases, debug and release builds, the input, login and silent mpv playback checks, and simulated catalog HTTP requests. See the [Cargo commands](#music-catalog-and-public-comments). No live service or account was used.

The [session tests](../src/youtube/session.rs) delayed a second playlist batch by one simulated second. With Enter pressed after 20 ms, the first song reached the fake player in under 100 ms of simulated time. This checks ordering and responsiveness while a request is pending. It does not measure time to audible playback. The tests also cover delayed continuation after natural completion, failure, filtering late rows, duplicate opens, cancellation and keeping incomplete lists off disk. The [stream tests](../src/youtube/direct/streams.rs) cover link expiry, handoff and failed preparation with synthetic input.

Five local runs of the pinned yt-dlp 2026.12.06 version probe took 154, 122, 123, 124 and 124 ms, with a median of 124 ms. The player now reuses a successful check for the same executable during a login. The [provider decision](decisions/0003-providers.md#phase-6--responsive-playlists-and-playback--2026-12-13) records how ytm-player handles windows and playback.

For an authorized live check in Rune, run `./target/release/vibes login --authorized-audio`. Open a long uncached playlist, play the first song while the rest load, filter and switch views, then skip ahead once and go back. Compare the first play, sequential advance, a distant jump and a repeat. Check that the selected row stays put and a cancelled catalog search never replaces the current window. Repeat with `--no-cache` to bypass saved playlists without deleting them. Initial channel verification, a cold playlist collection, the first audio lookup and buffering can still take time. Measure audible latency and request volume before drawing conclusions about provider performance.

## Returning to playlists and automatic radio

On 2026-12-13 the Linux host passed formatting, strict Clippy for both feature sets, 163 default and 158 minimal tests including ignored cases, debug and release builds, and the input, login and silent mpv playback checks. See the [Cargo commands](#music-catalog-and-public-comments). Release help lists `login --no-cache` and `cache clear`.

The [session tests](../src/youtube/session.rs) verify that reopening a saved playlist during the cooldown uses no playlist reads or preloads after channel verification. A simulated update preserves the selection and playing queue. The [refresh tests](../src/youtube/api/refresh.rs) cover reordered entries, removals, repeated songs, missing details and request limits. The [cache tests](../src/youtube/cache.rs) cover account switches, expiry, corrupt files, unsafe links, deletion and reopening while a helper still holds a duplicate directory descriptor. Running the two test configurations together exposed the last case. Both suites passed together after explicit lock release.

The [radio tests](../src/youtube/session/radio.rs) cover early and late results, duplicate suppression, repeat, stopping, changes to the queue and failures. The installed catalog client passed `~/.local/share/uv/tools/ytm-player/bin/python -B tools/check_catalog.py` with simulated HTTP replies. Two seeds made two initial requests and followed no extra pages.

No live account or streams were used. In Rune, run `./target/release/vibes login --authorized-audio`, open a long playlist, quit normally and sign in again within five minutes. Check the return speed and selection while updates arrive. With repeat off and the catalog helper installed, play the last two songs and listen for the transition into radio. Measure live request volume and the pause between tracks. Revision 17 still resolved each new stream on demand.

## Playlist startup and caching

On 2026-12-13 the Linux host passed formatting, strict Clippy, 149 default and 144 minimal tests including ignored cases, debug and release builds and the input and sign-in PTY checks. See the [commands below](#music-catalog-and-public-comments).

The [session tests](../src/youtube/session.rs) use a simulated clock and synthetic accounts to cover the first screen, fast navigation, cancelling slow requests, the 16-request limit, a completed or in-flight preload, opening a second batch, Back, quota errors and expiry. The [library tests](../src/youtube/library.rs) check catalog expiry without losing previously queued track IDs. The 80×24 test screen showed Playlists selected, the first playlist highlighted and remapped open and filter hints. Both consent flows displayed the initial read and preload notice. PTY input passed at 80×24 and 120×35 with and without mouse support.

No live account or media was used. In Rune, check a long playlist on the authorized account, return with Esc, reopen it and confirm the selection and perceived delay. Live latency and quota consumption remain unmeasured.

## WASD and playback controls

On 2026-12-13 the Linux host passed formatting, strict Clippy, 143 default and 138 minimal tests including ignored cases, and debug and release builds using the Cargo commands below. The [input tests](../tests/input.rs) cover pane navigation, blank and reassigned keys in Help, and cancelling a drag on resize or track change. The [comment tests](../src/youtube/session.rs) verify that an unassigned Write comment key still requires deliberate confirmation before posting to a simulated account.

```sh
python3 -B tools/check_input.py
python3 -B tools/check_playback.py
(cd assets/fonts && sha256sum --check SHA256SUMS)
```

Input passed at 80×24 and 120×35 with mouse reporting enabled and disabled. The silent mpv check dragged a paused local track to 24 seconds, then verified 19, 14 and 19 seconds after two rewinds and one forward seek. This covers a case where mpv reported 23.854 seconds for a requested 24, causing repeated rewinds to drift. All font checksums passed.

In the regular [bundled fonts](../assets/fonts/README.md), the vertical centers of the line and dot match in Vibes Mono and differ by 2.5 units per 1,000 in VibesMono Nerd Font. Terminal rendering still needs a visual check in Rune. No live sign-in, stream or public post was tested. The [stream seeking update](#stream-seeking) supersedes the earlier limit on seeking past the buffer.

## Music catalog and public comments

On 2026-12-13 the Linux development host passed 138 default and 133 minimal tests including ignored cases. The [input checks](../tests/input.rs) cover search submission and cancellation, local filtering, changing songs, and opening playlist destinations from catalog results. The [session checks](../src/youtube/session.rs) verify that composing a comment and pressing Enter only opens a review. Esc cancels and a separate confirmation sends one request to a fake account.

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --quiet --no-fail-fast -- --include-ignored
cargo test --locked --offline --workspace --quiet --no-fail-fast --no-default-features -- --include-ignored
cargo build --locked --offline
cargo build --locked --offline --release
python3 -B tools/check_input.py
python3 -B tools/check_login.py
env -i HOME=/nonexistent PATH=/usr/bin "$HOME/.local/share/uv/tools/ytm-player/bin/python" -I -B tools/check_catalog.py
```

Input PTYs passed at 80×24 and 120×35 with and without mouse support. Login PTYs exercised both consent flows with local fixtures. The [catalog check](../tools/check_catalog.py) ran with `ytmusicapi==1.12.4`, synthetic music results and simulated HTTP responses. The last command uses the optional environment already installed on this host. See [catalog setup](authentication.md#youtube-music-catalog) for the dedicated environment.

Live service results and public posting remain unverified. For an authorized check, follow the [sign-in instructions](authentication.md#public-comments), open Top Picks from Browse, search for a song outside the library, then try song-based Top Picks, Radio and Discovery. Check playback and switch songs in Comments to confirm that the thread follows playback. Open a thread, scroll through replies, choose Reply, check the channel and cancel with Esc. Submit publishes immediately.

## Themes and shortcuts

- Compared the [six palettes](previews/collection.png) with the supplied collection. All ten UI roles and all 22 terminal values per theme matched. Checked both formats on disk, including all 16 ANSI slots. Setup installed 12 files in the user config root. The owner requested removal of the earlier lowercase preset. The four saved Rune references now point to Vibes Rosé.
- [CLI tests](../tests/cli.rs) cover read-only checks, initial setup, repeated installation, keeping edits and refusing a redirected directory. [Player tests](../tests/input.rs) verify session preview and cancellation, the 80×24 signed-in picker with defaults and remapping, rendering without color, left-hand movement, `v` sorting and an unbound `t`. The [shortcut bar](previews/rose-app.png) and [Help](previews/rose-help.png) show the same keys.
- `cargo fmt --all -- --check` passed. Strict all-target Clippy passed with all features and with no default features. `cargo test --locked --offline --workspace -- --include-ignored` passed 130 tests with the default build and 125 with `--no-default-features`. Rebuilt debug and release binaries. Input PTY passed at both sizes with the mouse enabled and disabled. A release PTY run using the owner’s TOML verified the sort and theme hints, lowercase `t`, `v`, Shift+T, preview, Enter and confirmed quit.
- The collection also passed the private install and tmux journeys, simulated login, the standalone Spotify PTY and silent playback in all four formats before the last shortcut swap. The Linux checks used local fixtures. Native app rendering, live stream renewal and audible desktop playback remain open. Adding to a playlist changes only the session copy.

## Signed-in player

The [account loop](../src/youtube/session/player.rs) now drives the main player. The image matrix and measurements below describe the preceding Linux review. The integration rerun used the Linux development host only.

- After the continuous list and Rose changes, formatting and strict Clippy passed for minimal and all features. Offline tests including ignored cases passed with 119 minimal, 124 default and 124 with all features. The default development and release binaries were rebuilt.
- [Long list and layout tests](../tests/input.rs) exercised 121 rows, the end of the scrollbar, filtering, local lyrics, private notes and session mixes. Provider fixtures covered a later batch, reopening from cache, retry, cancellation and repeated continuation tokens. A PTY checked that `theme = "rose"` selected the warm base, panel and selection backgrounds and that the old `--theme terminal` restored ANSI rendering. Use `follow_terminal = true` in the current build. [Wide](previews/rose-signed.png) and [compact](previews/rose-signed-80.png) examples use synthetic data.
- [Simulated accounts and playback](../src/youtube/session.rs) checked explicit loading, playback mode selection, duplicate titles, missing IDs, queue navigation, failure and natural completion, consent and expiry. [Input tests](../tests/input.rs) checked the picker, scrolling, double-click, the volume wheel, preserving an edited queue, local filtering, sorting, history and resize.
- Login PTY, mouse on/off at 80×24 and 120×35 and silent playback with `--formats` passed. The previous run also covered a private install and tmux. The default executable is at `target/release/vibes`.
- `./target/release/vibes login --authorized-audio --check --json` passed on the host with network skipped. At this checkpoint the check covered local registration structure and executable paths only.

**Live check still open.** Use [the sign-in guide](authentication.md) with an authorized account. Open Playlists, filter for a familiar long playlist and choose a known song beyond row 50 using the wheel or keys. Check Rose in the actual terminal. Verify the destination or audible in-app output, the selected track, pause and resume, volume and the return to the playlist selection. Quit and verify that in-app audio stops.

## Linux images

**Phase 6.1 · 2026-12-14** — Rebuilt the current source with Rust 1.96.0 and vendored dependencies in Ubuntu 22.04. Both builds passed all five CLI checks on each of the five images below. Observed glibc versions and Debian and Ubuntu desktop libdbus package versions matched the table. Both binaries now require GLIBC_2.35. These checks cover container startup and offline commands. Native installation, audio and desktop integration still need separate tests.

| Phase 6.1 Ubuntu 22.04 artifact | Bytes | SHA-256 |
|---|---:|---|
| Minimal | 6,151,392 | `acf567abba27bd5f2fa7ac3b74f15deb322d2baf35b7447268eba664ab019318` |
| Desktop | 6,622,832 | `ee82ff8c23d92746be9ea7de98e50f7417f1d69de5a4fd5355f2f785340e125a` |

### Earlier Phase 6 builds

An executable built on CachyOS required GLIBC_2.39 and failed to launch on Ubuntu 22.04. Stock Ubuntu and Debian images also lacked `libdbus-1.so.3`, so even the demo failed before startup. Build on the target distribution or against the oldest supported glibc. Disabling D-Bus alone does not solve glibc compatibility.

I built both test executables on Ubuntu 22.04 amd64 with Rust 1.96.0 and a read-only source tree containing the locked, locally vendored crates. The build ran as an unprivileged user. The minimal build used `build-essential`, then the desktop build added `pkg-config` and `libdbus-1-dev`. The highest GLIBC version in both binaries was 2.34.

| Official image | Observed glibc | Minimal, no extra packages | Desktop, runtime package version |
|---|---:|---|---|
| [`debian:13-slim`](https://github.com/docker-library/official-images/blob/master/library/debian) | 2.41 | Pass | Pass · `libdbus-1-3` 1.16.6-0+deb13u1 |
| [`ubuntu:22.04`](https://github.com/docker-library/official-images/blob/master/library/ubuntu) · 22.04.5 | 2.35 | Pass | Pass · `libdbus-1-3` 1.12.20-2ubuntu4.3 |
| `ubuntu:24.04` · 24.04.5 | 2.39 | Pass | Pass · `libdbus-1-3` 1.14.10-4ubuntu4.2 |
| `ubuntu:26.04` · 26.04.1 | 2.43 | Pass | Pass · `libdbus-1-3` 1.16.2-2ubuntu4.1 |
| [`archlinux:base`](https://github.com/docker-library/official-images/blob/master/library/archlinux) | 2.44 | Pass | Pass · `dbus` 1.16.4-1 already installed |

[The image check](../tools/check_images.sh) mounts one executable read-only per disposable container. Each runs `doctor`, `setup`, `config init`, `config check` and a demo search as UID 65534. Minimal and Arch runs disable networking. Desktop Debian and Ubuntu runs use apt for the runtime dependency before dropping privileges. No host configuration or accounts are mounted. These checks cover CLI compatibility only.

| Ubuntu 22.04 test artifact | Bytes | SHA-256 |
|---|---:|---|
| Minimal | 5,163,008 | `beefbb036447567efa04615e09e7cecb501937cc3a6e54c18525a49ee912b372` |
| Desktop | 5,635,968 | `d47ebc484ea0968d3e5c01d5a8f631bf1555510a70f2bef910c02357ccf0031d` |

## Host checks

The table records the earlier Phase 6 build. For the current results see the [Phase 6.1 checkpoint](#phase-61-checkpoint).

CachyOS x86_64, kernel 7.3.7-2-cachyos, glibc 2.44, Ryzen 7 9800X3D, Rust 1.96.0, libdbus 1.16.6, mpv 0.42.0, FFmpeg 9.1 and tmux 3.8a. These [host measurements](performance.md#results) use different binaries from the Ubuntu builds.

| Area | Observed result |
|---|---|
| Build and tests | Formatting, strict Clippy for both feature sets and all release builds passed. 111 tests passed for minimal and 116 each for default and all features, including host tests. Default and all features produced identical player binaries. |
| Install and recovery | [Private Cargo install](../tools/check_review.py) into a temporary prefix. Confirmed explicit config creation, private permissions, overwrite refusal, invalid schema redaction and recovery. Reinstalling the desktop build over minimal and uninstalling preserved the original settings. |
| Keyboard and accessibility | With `NO_COLOR=1 --plain --no-mouse`, private tmux sessions at 80×24 and 120×35 completed search, paging, filter, album selection, marking, queue confirmation, queue order, lyrics and Back/Forward. A search draft survived resizing through 160×50, 120×35, 100×30, 80×24, 60×15 and 1×1. Both sessions exited cleanly. [Input checks](../tools/check_input.py) also passed with mouse capture enabled and disabled. |
| Sign-in | [Synthetic loopback](../tools/check_login.py) covered both desktop and manual link notices, remapping, denial, interruption and cleanup. Plain sign-in now uses ASCII borders. The [standalone Spotify check](../tools/check_spotify.py) also passed offline. No live account or external sign-in. |
| Faults and audio | [Silent playback](../tools/check_playback.py) passed on both builds with generated WAV, FLAC, Ogg and MP3. Covered bad paths, symlinks, playlist rejection, file removal, stopped or killed children, bounded restart, retry, pause during recovery, two sessions, lyrics, resize, background exit and parent death. Private D-Bus tests ran in desktop builds. |
| Security | [Threat review](threat-model.md#phase-6-review) covered hidden metadata, forged instructions, volume reports, configuration and closed pipes. Cargo audit found no vulnerabilities in 245 dependencies against 1,641 advisories. Offline deny passed with duplicate warnings for base64, syn and windows-sys. Machete reported no unused dependencies. |

## Repeat the checks

Use the checkout root and cached dependencies. Host tests require a private loopback listener, PTYs, procfs, tmux, a private D-Bus daemon and the [approved decoder](dependencies.md#phase-2-local-audio--2026-12-12). The format test uses FFmpeg. These commands leave the desktop build at `target/release/vibes`.

```sh
cargo fmt --all -- --check
cargo clippy --frozen --workspace --all-targets --all-features -- -D warnings
cargo clippy --frozen --workspace --all-targets --no-default-features -- -D warnings
cargo test --frozen --workspace --no-default-features -- --include-ignored
cargo test --frozen --workspace -- --include-ignored
cargo test --frozen --workspace --all-features -- --include-ignored
cargo build --frozen --release --no-default-features
python3 -B tools/check_login.py --manual-link --binary target/release/vibes
python3 -B tools/baseline.py --output target/phase6-minimal-demo.json
python3 -B tools/check_playback.py --formats --measure target/phase6-minimal-audio.json
cargo build --frozen --release --all-features
cargo build --frozen --release
cargo build --frozen --release --example spotify
cargo build --frozen
python3 -B tools/check_trace.py
python3 -B tools/check_input.py
python3 -B tools/check_login.py
python3 -B tools/check_spotify.py
python3 -B tools/check_review.py
python3 -B tools/baseline.py --output target/phase6-demo.json
python3 -B tools/check_playback.py --formats --measure target/phase6-audio.json
cargo audit
cargo deny --offline check
cargo machete
```

Use the [isolated catalog commands](personalized-home.md#reproducible-offline-check) with the pinned Python environment for both Browse and catalog fixtures. With the desktop release build, run `./target/release/vibes login --authorized-audio --remember --check` for the offline preflight. The optional `python3 -B tools/check_playback.py --device` opens the default output with digital silence.

For the optional image matrix, cache the five amd64 images above. On a clean Ubuntu 22.04 builder with the Rust toolchain, locked sources and dependencies available, save both artifacts separately.

```sh
mkdir -p target/phase6/out
cargo build --frozen --release --bin vibes --no-default-features
cp target/release/vibes target/phase6/out/minimal
# Install pkg-config and libdbus-1-dev on the builder before this step.
cargo build --frozen --release --bin vibes
cp target/release/vibes target/phase6/out/vibes
```

On the Docker host with the two artifacts, run `bash tools/check_images.sh target/phase6/out/minimal target/phase6/out/vibes`. The script never pulls images. Record the observed package versions again because tags and repositories change.

## Remaining evidence

1. On real Linux desktops, check audible playback, device changes, sleep and resume, media keys, portal handoff, background control, terminal recovery and SSH. Test the native package lifecycle on each target. Run separate macOS arm64 and Intel checks when the native audio path is ready.
2. Verify keyboard usability with assistive technology and inspect contrast with real user palettes. The plain-mode terminal and resize checks cover only part of accessibility.
3. Finish controlled cold launches, repeated five-minute measurements, large libraries and the soak in the [performance protocol](performance.md#experimental-design). Exercise recovery from storage failures when durable state exists.
4. Keep [live provider gates](feasibility.md#capability-gates) open. Validate only authorized services, including real disconnect, renewal and resume. Keep the [Spotify tester result](#spotify-terminal-player) separate from production release checks.

Continue Phase 6 with the owner. Phase 7 and publication require separate decisions.
