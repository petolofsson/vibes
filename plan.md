# vibes · Phase 6.1 plan

The [brief](BRIEF.md) defines the requirements. The [roadmap](ROADMAP.md) records approvals and test results. This plan covers the next work within Phase 6.1.

## Completed

- The player uses a responsive terminal layout, grouped search, inline filters, immediate queue edits with Undo and a single playlist picker for the playing song or the selection. See the [design principles](docs/design-principles.md).
- The workspace isolates Spotify access in [vibes-spotify](crates/vibes-spotify/). GitHub checks the dependency boundary and builds private previews. The owner reviews contributions before merge.
- The tester reported that the [private Spotify TUI build worked](docs/phase-6.md#spotify-terminal-player). It uses the shared player and a browser tab for audio. The standard player still uses YouTube Music for streaming.

## Product backlog in priority order

This is a working order for implementation and review. Items within each group are ordered by user impact. Existing provider and release decisions still apply.

1. **Everyday controls · implemented** · [Filters, mouse selection, playbar controls and queue drag and drop](docs/keybindings.md#mouse) passed offline checks. Verify streaming repeat with a live account when authorized.
2. **Session recovery · implemented by source** · [Library mode](docs/local-library.md) and optional [YouTube queue saving](docs/authentication.md#streaming-library) restore playback paused. Remembered YouTube sessions attempt renewal during use. Live renewal, long playback and historical exit causes need verification.
3. **Library · implemented by source** · Likes, favourites, ratings and playlist creation, renaming, editing and deletion persist in library mode. Optional history feeds recent plays and statistics. YouTube Music supports read-only playlist refresh, Liked Songs with signed-in Browse and optional device history. Playlist uploads and history sync remain off.
4. **Finding and managing songs · implemented** · Right-click or F10 opens the song menu and Settings. Sort by title, artist, album and duration where supplied. Import local files explicitly with `play --library`.
5. **Playback options · implemented by source** · [Sleep timer, speed, normalization and quality](docs/local-library.md#playback-settings) adapt to the player. See separate measurements for [local files](docs/local-library.md#track-transitions) and [private streaming](docs/performance.md#private-audio-transitions). Gapless playback is unverified. Crossfade requires overlapping audio and remains deferred.
6. **Desktop and integrations · after playback review** · Notifications, control of a running player from the CLI, optional alternative lyrics, Last.fm and Discord. Activity sharing stays off by default.
7. **Later work** · Artwork and selectable Spotify after 1.0. Offline downloads depend on media rights and service authorization. AI and Playlist Studio come last.

## YouTube Music follow-up

1. **Reliability** · Offline recovery and expiry checks passed. Verify longer listening and real renewal when authorized. Preserve redacted diagnostics for unexpected exits.
2. **Streaming library** · Check queue restore, history controls, playlist reconciliation and signed-in Liked Songs with an authorized account before wider use.
3. **Playback refinement** · [Progressive buffering](docs/decisions/0002-audio.md) and next-song preloading passed synthetic WebM and MP4 playback with interrupted or delayed transfers. The [silent timing and memory checks](docs/performance.md#private-audio-transitions) cover decoder reuse and a half-hour recording. Check audible transitions and longer sessions with authorized media. Review gapless playback and crossfade against the playback and resource limits.

## Phase 6.1 provider work · Agree on shared search

1. Define one search request and result format in an issue using the [provider proposal](docs/provider-development.md#shared-contract-proposal). Cover songs, albums, artists, playlists, loaded counts and provider-specific IDs. Agree on the scope with the owner before extraction.
2. Write synthetic examples for both providers. Check empty and partial results, unsupported entries, cancellation, late replies and expired authorization. Searching must preserve the playing song and queue. Returning from an album must restore the category and selection.
3. Use those examples to review each adapter separately. Keep account access and playback with the selected provider. Run the workspace tests and dependency checks before asking the owner to merge.

## Remaining checks

- On the next Spotify build, record outcomes separately for album search, audible playback, pause and resume, queue advance and clean exit. Use the [tester guide](INSTALL_SPOTIFY_STREAM.md). Keep credentials and listening history private.
- Continue the [terminal and playback checks](handoff.md#open-checks), including narrow layouts, unexpected exits and the remaining native platforms.
- Keep Spotify distribution and production provider selection deferred until the [provider review](docs/feasibility.md#spotify-feasibility) and the agreed post-1.0 milestone. Phase 7 needs owner approval.
