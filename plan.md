# Vibes · Phase 6.1 plan

The [brief](BRIEF.md) defines the requirements. The [roadmap](ROADMAP.md) records approvals and test results. This plan covers the next work within Phase 6.1.

## Current milestone · UI and release readiness

**Feature freeze · 2026-12-25.** The owner approved [Share and the revised controls](docs/keybindings.md). Keep Vibes Mode unbound. Limit remaining work to verification, bug fixes and release readiness. Defer Spotify performance work, provider extraction, crossfade and new integrations.

**Linux preview · 2026-12-24.** [Preview 1](docs/phase-6.md#linux-preview-1) shipped for Linux x86-64 through GitHub Releases and Homebrew. Keep [macOS](docs/platforms.md#macos-today--2026-12-24) listed as offline only. A stable release and Phase 7 still need owner approval.

1. **Finish the first-run experience.** Check [Terminal theme](docs/themes.md) on light and dark terminals and return to it after previewing a built-in theme. Verify both optional font editions and keep Vibes Mode unbound. Review sign-in at 40×20, empty playlists, no search results and a failed song. Each screen should show a useful next action and a way back. Test with keyboard and mouse, plain text, no color and narrow windows. Keep account actions simulated.
2. **Check a complete listening session.** Follow [T01–T08](docs/acceptance.md) through search, album return, playback, queue edits, recovery and exit. Check help and controls against the active bindings. Record remaining accessibility and real desktop gaps.
3. **Review what can ship.** Track provider authorization, recovery and diagnostic checks in [T09–T12](docs/acceptance.md) and native package and playback evidence in [T13](docs/platforms.md#compatibility-ledger). Keep the private preview separate from public release claims. Review outstanding blockers with the owner before Phase 7.

## Playback follow-up

Leave running players alone until the owner requests a restart or listening test. The earlier live and sustained runs predate [resolver reuse and optional saved audio](docs/performance.md#resolver-reuse-and-saved-audio).

1. **Measure slow switches.** The [live sample](docs/performance.md#live-playback-timings) includes two switches that took over a second. Time link lookup and decoder shutdown separately while they overlap. Keep the total from selection to Playing and report first audible sound separately when measured. Use the [automated suite](docs/performance.md#automated-playback-checks) to check for regressions.
2. **Review long recordings.** The [30-minute fixture](docs/performance.md#session-memory-and-recovery) exceeded the 40 MiB core target with and without intro preparation. Assess the cost to offline playback and rewind before changing retention.
3. **Verify live recovery.** Check the queue and playback position after a real disconnect or mid-song HTTP 403. If a link is denied twice, check the final automatic resume attempt. Verify remembered renewal, expiry, revocation and channel changes only with separate authorization. A failed refresh must leave usable rows and the queue intact.
4. **Measure Info preloading.** Compare first and repeat opens of Lyrics, Comments and Related. Check next-track lyrics and confirm Queue stays local. Compare simultaneous memory use against the proposed [100 MB streaming target](docs/performance.md). Report CPU and memory separately for Vibes, mpv and the resolver.

## Completed

- [Private playback](docs/phase-6.md#playback-reliability) reuses the resolver, tries alternate formats, limits automatic skips and offers optional saved audio. Live verification remains open.
- Browse and the header share one [Search popup](docs/navigation.md). [Repeat and Shuffle](docs/decisions/0004-layout.md#phase-61--repeat-and-shuffle--2026-12-21) follow volume and show state and shortcuts on hover.
- [Playback defaults](docs/decisions/0003-providers.md) now offer in-app YouTube audio and a Connect device in the separate Spotify test. Browser audio requires `--browser-player`. Live Connect playback remains unverified.
- The [source chooser](src/ui/welcome.rs) shows launch shortcuts and remembers the last player. [Terminal checks](tools/check_welcome.py) cover first launch, cancellation, missing inputs and switching.
- The [Linux release checks](docs/phase-6.md#playback-reliability) covered early and prepared skips, seeking, interrupted transfers, rate limits and decoder cleanup. The optimized player reached Playing on all 11 initial live actions, including recovery from a denied link.
- The [eight-hour generated run](docs/performance.md#eight-hour-playback-check) passed on the earlier build. The optimized release completed 46 starts across a queue wrap in a separate 905-second test.
- The player uses a responsive terminal layout, grouped search, inline filters, immediate queue edits with Undo and a single playlist picker for the playing song or the selection. See the [design principles](docs/design-principles.md).
- The workspace isolates Spotify access in [vibes-spotify](crates/vibes-spotify/). GitHub checks the dependency boundary and skips private previews on the public repository. The owner reviews contributions before merge.
- The tester reported that the [private Spotify TUI build worked](docs/phase-6.md#spotify-terminal-player). It uses the shared player and a browser tab for audio. The standard player still uses YouTube Music for streaming.

## Product backlog in priority order

The current milestone takes priority over new features in this backlog.

1. **Everyday controls · implemented** · [Filters, mouse selection, playbar controls and queue drag and drop](docs/keybindings.md#mouse) passed offline checks. Verify streaming repeat with a live account when authorized.
2. **Session recovery · implemented by source** · [Library mode](docs/local-library.md) and optional [YouTube queue saving](docs/authentication.md#streaming-library) restore playback paused. Remembered YouTube sessions attempt renewal during use. Live renewal, extended live playback and historical exit causes need verification.
3. **Library · implemented by source** · Likes, favourites, ratings and playlist creation, renaming, editing and deletion persist in library mode. Optional history feeds recent plays and statistics. YouTube Music supports read-only playlist refresh, Liked Songs with signed-in Browse and optional device history. Confirmed additions and removals persist on YouTube Music. History sync stays off.
4. **Finding and managing songs · implemented** · F10 or the header Menu button opens the song menu and Settings. Shift+S copies the playing song’s [YouTube Music link](docs/navigation.md#share-a-song). Sort by title, artist, album and duration where supplied. Import local files explicitly with `play --library`.
5. **Playback options · implemented by source** · [Sleep timer, speed, normalization and quality](docs/local-library.md#playback-settings) adapt to the player. See separate measurements for [local files](docs/local-library.md#track-transitions) and [private streaming](docs/performance.md#private-audio-transitions). Gapless playback is unverified. Crossfade requires overlapping audio and remains deferred.
6. **Desktop and integrations · after playback review** · Notifications, optional alternative lyrics, Last.fm and Discord. Activity sharing stays off by default.
7. **Later work** · Artwork and selectable Spotify after 1.0. Offline downloads depend on media rights and service authorization. AI and Playlist Studio come last.

## CLI controls for a running player

These commands control the running in-app YouTube Music player on Linux. A second full launch in the same private runtime directory exits before sign-in.

| Command | Behavior |
| --- | --- |
| `vibes now` | Show the song, artist, playback state and progress. |
| `vibes play` and `vibes pause` | Resume or pause. Repeating either command leaves playback in the requested state. |
| `vibes next` and `vibes prev` | Move to the next or previous song. |
| `vibes volume 70` | Set the player volume to 70%. Accept every integer from 0 to 100. |
| `vibes queue` | List upcoming songs in playback order. |
| `vibes play "Teardrop"` | Search the active source and play the best song match. Preserve local file playback and keep file paths out of catalog searches. |
| `vibes add` | Open the playlist picker in the running Linux YouTube Music player for the playing or paused song. |

The [installed command](README.md#control-the-running-player) and player need the same private runtime directory. Confirm additions and individual removals in the player. See the [session design](docs/decisions/0001-session.md) and [edit boundaries](docs/threat-model.md#confirmed-playlist-edits).

## YouTube Music follow-up

1. **Reliability** · Offline recovery and expiry checks passed. Verify longer listening and real renewal when authorized. Preserve redacted diagnostics for unexpected exits.
2. **Streaming library** · Check queue restore, history controls, playlist reconciliation and signed-in Liked Songs with an authorized account before wider use.
3. **Playback refinement** · [Progressive buffering](docs/decisions/0002-audio.md) and queue preloading passed synthetic WebM and MP4 playback with interrupted or delayed transfers. Check audible transitions and longer sessions with authorized media. Revisit gapless playback and crossfade only after the reliability review.

## Phase 6.1 provider work · Agree on shared search

Deferred until after the UI and release review.

1. Define one search request and result format in an issue using the [provider proposal](docs/provider-development.md#shared-contract-proposal). Cover songs, albums, artists, playlists, loaded counts and provider-specific IDs. Agree on the scope with the owner before extraction.
2. Write synthetic examples for both providers. Check empty and partial results, unsupported entries, cancellation, late replies and expired authorization. Searching must preserve the playing song and queue. Returning from an album must restore the category and selection.
3. Use those examples to review each adapter separately. Keep account access and playback with the selected provider. Run the workspace tests and dependency checks before asking the owner to merge.

## Remaining checks

- On the next Spotify build, record outcomes separately for album search, audible playback, pause and resume, queue advance and clean exit. Use the [tester guide](INSTALL_SPOTIFY_STREAM.md). Keep credentials and listening history private.
- Verify repeat, paused queue restore, refresh and volume changes, including hiss, silence at zero and independent mute. See the [remaining memory and live checks](handoff.md#open-checks).
- The [rendered fixtures](tests/input.rs) cover deep album return and compact playback. In the owner’s terminal, inspect Comments and playbar corners at 66×41 and 52×41, then the 23 to 24 row transition at 64 columns. Preserve the [narrow layout](vibes-resizing.md#current-player) and [approved controls](docs/previews/keybindings/review.html).
- Check grant rotation, packaging, macOS and the remaining [native platforms](docs/platforms.md). Keep the owner as sole writer pending [review protection](docs/github.md).
- Keep Spotify distribution and production provider selection deferred until the [provider review](docs/feasibility.md#spotify-feasibility) and the agreed post-1.0 milestone. Phase 7 needs owner approval.
