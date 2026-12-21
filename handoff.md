# vibes · Phase 6.1 handoff

## Next session

**2026-12-21 · Linux · `review/phase-6-1-spotify-tui`.** Read [AGENTS.md](AGENTS.md) and this handoff first. Check `git status -sb` and preserve the unrelated untracked subtitle. Review [Brief 80](BRIEF.md), [latest results](ROADMAP.md), [plan](plan.md) and relevant [decisions](docs/decisions/). Consult Brainy with project `cadence` for owner decisions.

**Focus on UI and release readiness.** Start with sign-in, empty playlists, no search results and a failed song. Make the next action and the way back clear at 80×24 and 40×10. Check keyboard, mouse, plain text and no color. Run `python3 -B tools/check_welcome.py` against the Linux release with trusted mpv and system yt-dlp. Continue through [T01–T08](docs/acceptance.md) and record release gaps. Defer Spotify tuning, provider extraction, crossfade and integrations. Phase 7 and publishing need separate approval.

**Leave running players alone.** The owner requested a restart on December 21. The updated release launched with `--youtube`. The owner deferred thorough listening. Wait for an explicit request before another restart or live test. For hands-on review use `./target/release/vibes --youtube` with real in-app streaming. Reserve demos for automated checks. Leave sign-in, browser consent and account actions to the owner. Preserve settings, caches, credentials and installed helpers. Replacing a remembered grant requires separate approval.

**Keep the approved controls.** Setup remembers the last source. Browse, the header and Ctrl+Space open one Search popup. Signed-in lists use Ctrl+A for the playlist picker. [Repeat and Shuffle](docs/decisions/0004-layout.md#phase-61--repeat-and-shuffle--2026-12-21) sit after volume, show their state on hover and hide together when space is tight. Verify terminal fonts and corners when reviewing resize behavior.

**Playback defaults.** Private YouTube audio needs a fresh agreement. The [audio cache](docs/authentication.md#optional-audio-cache) is off by default. With repeat off, radio follows a natural playlist end. The separate `./target/release/examples/spotify_stream --spotify` test chooses a Connect device. Append `--browser-player` for browser audio. The old Spotify ZIP remains browser-only.

## Run the test

Run `python3 -B tools/check_streaming.py` from the repository root on Linux. The [release suite](docs/performance.md#automated-playback-checks) uses generated audio, loopback, the reviewed local resolver, FFmpeg and mpv without credentials. Use `target/phase61/streaming.json` only after a successful exit. A failure leaves the previous report intact.

During authorized listening, use [process counters](tools/sample_player.py) and the [timing configuration](examples/playback-timing.toml) in place of `--no-config`. Run `python3 -B tools/check_streaming.py --live-log` to summarize existing [timing records](docs/troubleshooting.md#reading-signed-in-player-errors). The file can span sessions. Keep raw logs, samples, links and account data private.

## Open checks

- **Live playback.** Revisit the denied song and redirects, cold start, switches, immediate skips, seeks, radio and a real disconnect. Verify queue and position. Report time to Playing separately from audible output. The [11 live actions](docs/performance.md#live-playback-timings) predate resolver reuse. Verify Connect separately. Remembered renewal needs separate authorization.
- **Memory.** The [eight-hour run](docs/performance.md#eight-hour-playback-check), 905-second queue wrap and six-minute live sample predate the new resolver. Measure it separately from core and mpv. The [30-minute recording](docs/performance.md#session-memory-and-recovery) exceeded the 40 MiB core target. Assess offline playback and rewind before changing retention.
- **Other risks.** Earlier unexpected exits and the [For You error](docs/troubleshooting.md#for-you-session-errors) remain unexplained. See [remaining checks](plan.md#remaining-checks).
