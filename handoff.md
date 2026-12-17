# vibes · Phase 6.1 handoff

Paused on 2026-12-17 on `review/phase-6-1-spotify-tui`. Stay in Phase 6.1 until the owner approves Phase 7. See the [roadmap](ROADMAP.md) for verification and the [plan](plan.md) for scope.

## Next session

Start with the [playback check](#run-the-test) when authorized. Preserve personal settings, cache, keyring and both resolver installations. Leave browser consent and account actions to the owner.

- [Product groups 1–5](plan.md#product-backlog-in-priority-order) are implemented within source limits. The [local library](docs/local-library.md) and [streaming library](docs/authentication.md#streaming-library) have separate storage. History starts off in both.
- Private YouTube Music playback starts while the current song buffers in RAM. Once complete, vibes can preload about ten seconds of the next song. A clean end allows mpv reuse. [Silent Linux measurements](docs/performance.md#private-audio-transitions) cover startup, transitions and one half-hour track. Audible gaps and sustained memory use remain unverified.
- [Help A](docs/previews/keybindings/index.html#A) and responsive search fields are implemented. Both presets bind 38 of 61 actions. F10 opens the menu. Keep `v` for sort and range unbound. See the [controls review](docs/previews/keybindings/review.html) for remaining candidates.
- The tester reported success with the [private Spotify TUI](INSTALL_SPOTIFY_STREAM.md) on 2026-12-16. The ZIP is unchanged. Agree on [shared search fixtures](plan.md#phase-61-provider-work--agree-on-shared-search) before moving catalog reads. Sharing stays off by default.

## Run the test

With permission, the owner can run the following command twice in the same Linux desktop session. Close the first run before the second. A new remembered grant replaces the saved sign-in. Switching channels can replace the cached collection.

```sh
./target/release/vibes login --authorized-audio --remember
```

1. Private audio agreements from before next-song preloading require a new sign-in. Avoid Submit in Comments because it publishes immediately. Open a playlist and play a track. Listen through a natural transition, then quit with Ctrl+C and Enter.
2. With the same settings and a valid [remembered grant](docs/authentication.md#remember-a-sign-in), expect Playlists after validation. If prompted again, record which prompt appeared before agreeing. Otherwise check a longer session across the first hour, including several long tracks.
3. Record audible interruptions, elapsed time and retry results. For an unexpected exit, note whether just the track stopped or the player closed. Keep only the [redacted component, code and UTC time](docs/troubleshooting.md#reading-signed-in-player-errors). Keep identifiers, URLs and full logs private.

## Open checks

- **Playback and library** — Verify live renewal, repeat, paused queue restore, playlist refresh and separately authorized Liked Songs. Check volume changes for hiss, silence at zero and independent mute. Earlier exits and the [For You file error](docs/troubleshooting.md#for-you-session-errors) remain unexplained.
- **Interface** — Check grouped search depth and return from albums. In the owner’s terminal, inspect Comments and playbar corners at 66×41 and 52×41, and the 23 to 24 row transition at 64 columns. Preserve the approved [narrow layout](vibes-resizing.md#current-player).
- **Release** — Grant rotation, native packaging, macOS and [platform checks](docs/platforms.md) remain open. Keep the owner as sole writer pending [review protection](docs/github.md).
