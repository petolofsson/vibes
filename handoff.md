# vibes · Phase 6.1 handoff

Stay in Phase 6.1 until the owner approves Phase 7. Preserve credentials, keyring, cache and personal settings. Leave browser consent and account actions to the owner.

## Next session

The owner reported on 2026-12-16 that the tester’s [Spotify TUI build worked](docs/phase-6.md#spotify-terminal-player). The latest private ZIP is `output/spotify-tui/vibes-spotify-tui-linux-x86_64.zip` with [instructions](INSTALL_SPOTIFY_STREAM.md). After browser activation, `./vibes` opens the shared player. Individual controls were not reported separately.

Next, follow the [Phase 6.1 plan](plan.md) to agree on a shared search request and fixtures for Spotify and YouTube Music before moving catalog reads. Keep the owner as the only writer until [review protection](docs/github.md) is verified.

Use the [UI design principles](docs/design-principles.md) for player changes. The checkout release includes the [playlist shortcuts](docs/decisions/0004-layout.md#phase-61--playing-song-and-list-selection--2026-12-16) and [fewer popups](docs/decisions/0004-layout.md#phase-61--fewer-popups--2026-12-16). Personal settings are unchanged.

Try `./target/release/vibes --demo`. Mark a range, filter to part of it and compare all marks with matching marks via Alt+M. Ctrl+A picks the playing song and Alt+A picks the main list selection. Filter destinations, switch with Tab, then Enter to add or Esc to cancel. Check the labels from Queue and at narrow widths. Ctrl+Q plays next and Ctrl+N appends.

The owner chose [grouped search](docs/previews/search/index.html#A) with counts. The checkout release build includes it. Offline checks passed. Next, have the owner try a familiar artist in an authorized session, open an album and return with Esc. Check result depth because a single mixed response may include fewer songs than a dedicated song query. Counts cover loaded results.

The owner confirmed the [narrow layout](vibes-resizing.md#current-player) works in their terminal. Leave the extra vertical space in tall windows as it is. The [resize lab](docs/previews/resizing/index.html#narrow) opens at 39×41.

Next, check the lower corners of Comments and the playbar at 66×41 and 52×41 in the owner’s terminal. At 64 columns, review the 23 to 24 row transition where restoring margins and the full playbar reduces each pane from seven to four rows. The [terminal error investigation](#open-checks) remains open.

The owner confirmed sign-in and playback on [both Linux launches](docs/phase-6.md#two-launch-check) on 2026-12-14 after the [yt-dlp fix](docs/phase-6.md#resolver-selection). Leave both installations in place. Use synthetic grants for concurrency tests.

## Run the test

For a future [private audio](docs/authentication.md#private-audio-preview) regression check, the owner runs this twice from the checkout in the same Linux desktop session with the same account and settings. Close the first session before the second. A new grant replaces the saved sign-in. Switching channels can replace the cached collection.

```fish
./target/release/vibes login --authorized-audio --remember
```

1. On the first launch, complete sign-in if prompted. A valid grant can skip consent. Avoid Submit in Comments because it publishes immediately. From Playlists, open a list and press Enter on a track. Try Space, Shift+D and Shift+E. Quit with Ctrl+C then Enter.
2. On relaunch, expect Playlists without a browser after Google validates the saved grant. If prompted again, pause before agreeing and note which prompt appeared. Otherwise start a track manually and listen through a natural transition.
3. Record time to Playlists, prompt behavior, audible results and any short redacted error. Keep URLs, identifiers and logs private. [Remembered sign-in](docs/authentication.md#remember-a-sign-in) lasts at most seven days. [Troubleshooting](docs/troubleshooting.md#remembered-sign-in) covers repeat prompts.

## Open checks

- **Unexpected exits** — The release build now records [specific terminal and stream codes](docs/troubleshooting.md#reading-signed-in-player-errors). The earlier exits and failed refreshes remain unexplained. On recurrence, check the component, code and UTC time. Distinguish a stopped track from a closed player and keep full logs private.
- **Playback** — Listen for hiss during volume changes. One wheel notch from 80% should reach 83%. Check the dim blocks and `·` and `▪` partial markers in the terminal font. Verify silence at 0% and independent manual mute. If playback stops, note the elapsed time, retry result and any [redirect error](docs/phase-6.md#interrupted-audio).
- **Navigation** — From the list at 120×35, press `a` twice to stay in Browse, then `d` three times to stay in Info. Repeat with both sides pinned and check pins after restart. Verify ↻ and Alt+R refresh only the open Browse view. Check [Search](docs/navigation.md) inline in Browse and in the popup via Ctrl+Space or the header. Resize with a draft and check Esc and Enter.
- **Music** — The owner reported that the sidebar works. The command above uses public Browse. Test [signed-in Browse](docs/authentication.md#personalized-music-home) separately with permission. The [earlier file error](docs/troubleshooting.md#for-you-session-errors) remains unexplained. Ctrl+A edits a [session copy](docs/troubleshooting.md#missing-playlist-additions). Check whether the song is missing before exit.
- **Release** — Live grant expiry and rotation, concurrent grant changes, native packaging, macOS and remaining [platform checks](docs/platforms.md) are open. See [progress and approvals](ROADMAP.md) and [contributor checks](CONTRIBUTING.md).
