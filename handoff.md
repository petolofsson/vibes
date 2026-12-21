# vibes · Phase 6.1 handoff

## Next session

**2026-12-21 · Linux.** Stay on `review/phase-6-1-spotify-tui` in Phase 6.1. Check `git status -sb` and preserve the working tree, including the unrelated subtitle file. Read [Brief 75](BRIEF.md), [latest results](ROADMAP.md) and [plan](plan.md). Keep the design, controls and resource goals. Crossfade, visual changes, integrations and provider extraction remain deferred.

The owner completed the [live playback check](docs/performance.md#live-playback-timings). All 11 initial actions reached Playing. Two prepared switches took 7–8 ms. Two slower switches spent over a second waiting for link lookup and decoder shutdown. The first song recovered from a denied link in 2.87 seconds. The earlier unlogged error remains unidentified.

**Next, separate link lookup from decoder shutdown in the timing report.** These steps run concurrently. Measure each before deciding where to optimize. Keep the 600 ms spacing between background starts and the 15 ms allowance for in-flight headers. The owner wants automated measurements without manual song changes or stopwatch tests.

## Run the test

On the Linux host run the [release suite](docs/performance.md#automated-playback-checks) from the repository root. It needs cached dependencies, loopback, the reviewed local resolver, FFmpeg and mpv. It uses generated audio and no credentials. Check the exit status before using `target/phase61/streaming.json`. A failed run leaves the previous report intact.

```sh
python3 -B tools/check_streaming.py
```

Use `python3 -B tools/check_streaming.py --live-log` to summarize an existing [timing log](docs/troubleshooting.md#reading-signed-in-player-errors). The summary includes earlier sessions in the same file. Collect [live counters](tools/sample_player.py) only during authorized listening. Keep raw logs and live samples private.

Preserve settings, cache, credentials and installed helpers. Leave browser consent, sign-in and live account actions to the owner. Never replace a remembered grant without separate approval. The [timing config](examples/playback-timing.toml) can be selected in place of `--no-config` for authorized listening.

## Open checks

- **Memory.** The [eight-hour run](docs/performance.md#eight-hour-playback-check) passed on the earlier build. The updated release passed a 905-second queue wrap and peaked at 24.0 MiB core RSS during a separate six-minute live sample. A [30-minute recording](docs/performance.md#session-memory-and-recovery) exceeded the 40 MiB target even without intros. Review offline playback and rewind before changing the current song’s 128 MiB limit.
- **Live coverage.** First audible sound, actual connection loss and remembered renewal remain unverified. Renewal requires separate authorization.
- **Other risks.** Earlier unexpected exits and the [For You error](docs/troubleshooting.md#for-you-session-errors) remain unexplained. See [remaining checks](plan.md#remaining-checks) for library, interface, provider and platform work. Phase 7 needs owner approval.
