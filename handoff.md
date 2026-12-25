# Vibes · Phase 6.1 handoff

## Next session

**2026-12-25 · Feature freeze.** Work on `review/phase-6-1-spotify-tui`. Read [AGENTS.md](AGENTS.md), check `git status -sb` and preserve existing work. Leave the unrelated untracked subtitle outside Git. Read [Brief 104](BRIEF.md), the [latest results](ROADMAP.md), [plan](plan.md) and relevant [decisions](docs/decisions/). Consult Mima explicitly with project `vibes`. Stay within verification, bug fixes and release readiness. Wait for owner approval before any new release or Phase 7.

**Published.** The [Linux x86-64 preview](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1) comes from `af1fc73`. The [Homebrew formula](Formula/vibes.rb) landed at `09a950e`. [Install checks and CI](docs/phase-6.md#linux-preview-1) passed. The archive and checksum remain in `target/dist/`. The local `~/.local/bin/vibes` link points to `target/release/vibes`. Keep it in place. [macOS](docs/platforms.md#macos-today--2026-12-24) passed offline checks only. Spotify remains separate.

**Leave running players alone.** Wait for an explicit restart or listening request. For hands-on review use `./target/release/vibes --youtube` with real in-app streaming. Reserve demos for automation. Leave sign-in, consent and account changes to the owner. Preserve credentials, settings, caches, helpers and permissions.

**Development build.** See [Unreleased](CHANGELOG.md#unreleased) for the controls and fixes since Preview 1. Shift+S shares the playing song. The default queue keys are Alt+W and Alt+S. Vim keeps K and J. Use F10 for song actions. Vibes ignores right-clicks.

## Run the test

For offline playback checks on Linux, run `python3 -B tools/check_streaming.py`. Trust `target/phase61/streaming.json` only after success. The [first-run test](docs/acceptance.md#phase-61-verification) passed with trusted host helpers. The rebuilt Linux player rejects duplicate launches and keeps exact volume percentages. Older builds may still be running without a lock. Wait for owner approval before any restart.

During authorized listening, use [process counters](tools/sample_player.py) and the [timing configuration](examples/playback-timing.toml). Summarize existing records with `python3 -B tools/check_streaming.py --live-log`. Logs can span sessions. Keep raw records private.

## Open checks

Start with recovery during the next authorized listening session, then measure preloading and memory. Keep the [acceptance plan](docs/acceptance.md#phase-61-verification) and [remaining checks](plan.md#remaining-checks) open until verified.

- **Playback.** Silent mpv passed single and double 403 recovery, pause and seek, and failure without skipping. Verify position, queue and audible output live after a disconnect or denial. [Timing summaries](docs/troubleshooting.md) distinguish the first retry (`recover`) from the final attempt (`resume`).
- **Preloading and memory.** Verify next-song lyrics and time the Info tabs. Compare Related and automatic radio [with and without `--music-home`](docs/authentication.md#personalized-music-home) only with provider permission and owner consent. [Offline p95](docs/performance.md#intro-promotion-and-recovery) was 72.4 MB without the resolver. Queue stays local. Compare [whole-player memory](docs/performance.md) with the proposed 100 MB streaming target. Break out Vibes, mpv and resolver costs. The [30-minute test](docs/performance.md#session-memory-and-recovery) exceeded the 40 MiB core target.
- **Share.** Check [Share](docs/navigation.md#share-a-song) by pasting into a local editor during the next owner review. Shift+S and the playbar target the playing song. F10 → Share targets the highlighted song. The terminal must allow OSC 52 clipboard writes.
- **Playlist saves.** At the next owner review, try [Add to a playlist](docs/navigation.md#add-to-a-playlist) with a large destination. Check that Save returns directly to browsing and any failure remains visible while navigating. Leave account edits to the owner.
- **Language.** Verify English Browse headings at the next authorized review. The rebuilt player requests English even with a Swedish browser session. Keep the existing region and original content.
- **Owner review.** Check both sign-in frames, spacing and permission scrolling at 40×20, [04 Security and Privacy](docs/authentication.md#security-and-privacy) via `?`, cyan focus and narrow retry in light and dark Terminal theme, both Vibes Mono 1.02 editions, remembered meter (`e`), [filtered selections after refresh](docs/navigation.md), breadcrumbs and [CLI controls](README.md#control-the-running-player). Keep Vibes Mode unbound. Verify remembered sign-in and playlist edits only with owner approval.
- **Unresolved.** Earlier unexpected exits and the [For You error](docs/troubleshooting.md#for-you-session-errors) remain unexplained. See [remaining checks](plan.md#remaining-checks).
