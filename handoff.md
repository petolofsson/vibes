# vibes · Phase 6.1 handoff

Stay in Phase 6.1 until the owner approves Phase 7. Preserve credentials, keyring, cache and personal settings. Leave browser consent and account actions to the owner.

## Next session

**Resolve the [yt-dlp version mismatch](docs/phase-6.md#sidebar-edge-checks) first.** On Linux, `/usr/bin/yt-dlp` reports 2026.12.12. The second installation has the required 2026.12.06, but the [resolver](src/youtube/direct.rs) selects the first protected path. The offline login check passed because it checks paths. The separate version test failed. Keep executable trust and version checks intact.

The [checkpoint](ROADMAP.md) covers private crash logging, inline Search in Browse, popup Search from the header or Ctrl+Space, and A/D stopping at the sidebar edges. The standard Linux tests and both tmux checks passed.

## Run the test

From the checkout in fish, rebuild and verify both [Linux prerequisites](docs/dependencies.md#linux-build-options--2026-12-12) offline. These checks skip Google and the keyring. Use [private audio](docs/authentication.md#private-audio-preview) only with permission.

```fish
cargo build --frozen --release
./target/release/vibes login --authorized-audio --remember --check
cargo test --frozen --bin vibes youtube::direct::tests::resolver_preflight -- --ignored --exact
```

Once both checks pass, the owner runs this twice in the same Linux desktop session with the same account and settings. Close the first session before the second. A new grant replaces the saved sign-in. Switching channels can replace the cached collection.

```fish
./target/release/vibes login --authorized-audio --remember
```

1. On the first launch, complete sign-in if prompted. A valid grant can skip consent. Avoid Submit in Comments because it publishes immediately. From Playlists, open a list and press Enter on a track. Try Space, Shift+D and Shift+E. Quit with Ctrl+C then Enter.
2. On relaunch, expect Playlists without a browser after Google validates the saved grant. If prompted again, pause before agreeing and note which prompt appeared. Otherwise start a track manually and listen through a natural transition.
3. Record time to Playlists, prompt behavior, audible results and any short redacted error. Keep URLs, identifiers and logs private. [Remembered sign-in](docs/authentication.md#remember-a-sign-in) lasts at most seven days. [Troubleshooting](docs/troubleshooting.md#remembered-sign-in) covers repeat prompts.

## Open checks

- **Unexpected exits** — The owner reports intermittent crashes. Use the rebuilt release on both launches. Check [local diagnostics](docs/troubleshooting.md#unexpected-exits) after the next exit. Note the action, error code and any panic location and dimensions. Synthetic panic tests passed. The original cause remains unknown.
- **Playback** — Listen for hiss during volume changes. One wheel notch from 80% should reach 83%. Check the dim blocks and `·` and `▪` partial markers in the terminal font. Verify silence at 0% and independent manual mute. If playback stops, note the elapsed time, retry result and any [redirect error](docs/phase-6.md#interrupted-audio).
- **Navigation** — From the list at 120×35, press `a` twice to stay in Browse, then `d` three times to stay in Info. Repeat with both sides pinned and check pins after restart. Verify ↻ and Alt+R refresh only the open Browse view. Check [Search](docs/navigation.md) inline in Browse and in the popup via Ctrl+Space or the header. Resize with a draft and check Esc and Enter.
- **Music** — The owner reported that the sidebar works. The command above uses public Browse. Test [signed-in Browse](docs/authentication.md#personalized-music-home) separately with permission. The [earlier file error](docs/troubleshooting.md#for-you-session-errors) remains unexplained. Ctrl+A edits a [session copy](docs/troubleshooting.md#missing-playlist-additions). Check whether the song is missing before exit.
- **Release** — Live keyring renewal, concurrent grant changes, native packaging, macOS and remaining [platform checks](docs/platforms.md) are open. See [progress and approvals](ROADMAP.md) and [contributor checks](CONTRIBUTING.md).
