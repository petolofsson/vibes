# vibes · Phase 6.1 plan

The [brief](BRIEF.md) defines the requirements. The [roadmap](ROADMAP.md) records approvals and test results. This plan covers the next work within Phase 6.1.

## Completed

- The player uses a responsive terminal layout, grouped search, inline filters, immediate queue edits with Undo and a single playlist picker for the playing song or the selection. See the [design principles](docs/design-principles.md).
- The workspace isolates Spotify access in [vibes-spotify](crates/vibes-spotify/). GitHub checks the dependency boundary and builds private previews. The owner reviews contributions before merge.
- The tester reported that the [private Spotify TUI build worked](docs/phase-6.md#spotify-terminal-player). It uses the shared player and a browser tab for audio. The standard player still uses YouTube Music for streaming.

## Next · Agree on shared search

1. Define one search request and result format in an issue using the [provider proposal](docs/provider-development.md#shared-contract-proposal). Cover songs, albums, artists, playlists, loaded counts and provider-specific IDs. Agree on the scope with the owner before extraction.
2. Write synthetic examples for both providers. Check empty and partial results, unsupported entries, cancellation, late replies and expired authorization. Searching must preserve the playing song and queue. Returning from an album must restore the category and selection.
3. Use those examples to review each adapter separately. Keep account access and playback with the selected provider. Run the workspace tests and dependency checks before asking the owner to merge.

## Remaining checks

- On the next Spotify build, record outcomes separately for album search, audible playback, pause and resume, queue advance and clean exit. Use the [tester guide](INSTALL_SPOTIFY_STREAM.md). Keep credentials and listening history private.
- Continue the [terminal and playback checks](handoff.md#open-checks), including narrow layouts, unexpected exits and the remaining native platforms.
- Keep Spotify distribution and production provider selection deferred until the [provider review](docs/feasibility.md#spotify-feasibility) and the agreed post-1.0 milestone. Phase 7 needs owner approval.
