# vibes · Phase 6.1 handoff

## Next session

**2026-12-24 · Feature freeze.** Work on `review/phase-6-1-spotify-tui`. Read [AGENTS.md](AGENTS.md), check `git status -sb` and preserve existing changes, including the agent instructions and untracked subtitle. Read [Brief 96](BRIEF.md), the [latest results](ROADMAP.md), [plan](plan.md) and relevant [decisions](docs/decisions/). Consult Mima explicitly with project `vibes`. Stay within verification, bug fixes and release readiness. Wait for owner approval before any new release or Phase 7.

**Published.** The [Linux x86-64 preview](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1) comes from `af1fc73`. The [Homebrew formula](Formula/vibes.rb) landed at `09a950e`. [Install checks and CI](docs/phase-6.md#linux-preview-1) passed. The archive and checksum remain in `target/dist/`. The local `~/.local/bin/vibes` link points to `target/release/vibes`. Keep it in place. [macOS](docs/platforms.md#macos-today--2026-12-24) passed offline checks only. Spotify remains separate.

**Leave running players alone.** Wait for an explicit restart or listening request. For hands-on review use `./target/release/vibes --youtube` with real in-app streaming. Reserve demos for automation. Leave sign-in, consent and account changes to the owner. Preserve credentials, settings, caches, helpers and permissions.

## Run the test

For offline playback checks on Linux, run `python3 -B tools/check_streaming.py`. Trust `target/phase61/streaming.json` only after success. The [first-run test](docs/acceptance.md#phase-61-verification) still needs trusted mpv and the approved resolver in its isolated environment.

During authorized listening, use [process counters](tools/sample_player.py) and the [timing configuration](examples/playback-timing.toml). Summarize existing records with `python3 -B tools/check_streaming.py --live-log`. Logs can span sessions. Keep raw records private.

## Open checks

- **Playback.** Verify queue and position after a disconnect and the final resume attempt after two mid-song HTTP 403 denials. Measure time to Playing separately from audible output.
- **Preloading and memory.** Time Lyrics, Comments, Related and next-track lyrics. Queue stays local. Measure vibes, mpv and resolver separately. The [30-minute test](docs/performance.md#session-memory-and-recovery) exceeded the 40 MiB core target.
- **Owner review.** Check light and dark Terminal theme, both Vibes Mono 1.02 editions, remembered meter (`e`), filters, breadcrumbs and [CLI controls](README.md#control-the-running-player). Keep Vibes Mode unbound. Verify remembered sign-in and playlist edits only with owner approval.
- **Unresolved.** Earlier unexpected exits and the [For You error](docs/troubleshooting.md#for-you-session-errors) remain unexplained. See [remaining checks](plan.md#remaining-checks).
