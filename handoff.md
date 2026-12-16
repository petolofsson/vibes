# vibes · Phase 6.1 handoff

Stay in Phase 6.1 until the owner approves Phase 7. Preserve credentials, keyring, cache and personal settings. Leave browser consent and account actions to the owner.

## Next session

Check [provider workspace PR #1](https://github.com/petolofsson/vibes/pull/1) and the [GitHub workflow](docs/github.md) before granting contributor access. Review protection requires a supported plan. The [Spotify tester](docs/spotify-tester.md) needs no repository access.

Start with the [resize lab at 41×30](docs/previews/resizing/index.html#B). From the repository root, run `xdg-open "file://$PWD/docs/previews/resizing/index.html#B"`. The terminal player still uses overlays.

- **Decided** — Minimal uses [B · Even split](vibes-resizing.md#selected-minimal-layout--b--phase-61) with [original B · Edge tabs](vibes-resizing.md#selected-minimal-frames--b--edge-tabs). Stack the list, Info and framed playbar. Keep the active lyric centered or the current comment passage visible. Reserve two terminal cells for ASCII `II`.
- **Sidebar behavior** — Collapse Browse first and restore Info first. Preserve independent widths and pins. A pin alone never opens the stack.
- **Review before terminal work** — Try focused Info at 64×24 and resize in both directions. Confirm the [Compact stack, divider ranges, stage widths and four-column return buffer](vibes-resizing.md#try-the-proposed-resize-model) with the owner.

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

- **Unexpected exits** — The Linux log review found two [terminal errors](docs/troubleshooting.md#reading-signed-in-player-errors) and separate stream failures. No panic or matching system crash record surfaced. The cause remains open. Next, distinguish input, drawing, setup and playback task failures with fixed codes and isolated tests.
- **Playback** — Listen for hiss during volume changes. One wheel notch from 80% should reach 83%. Check the dim blocks and `·` and `▪` partial markers in the terminal font. Verify silence at 0% and independent manual mute. If playback stops, note the elapsed time, retry result and any [redirect error](docs/phase-6.md#interrupted-audio).
- **Navigation** — From the list at 120×35, press `a` twice to stay in Browse, then `d` three times to stay in Info. Repeat with both sides pinned and check pins after restart. Verify ↻ and Alt+R refresh only the open Browse view. Check [Search](docs/navigation.md) inline in Browse and in the popup via Ctrl+Space or the header. Resize with a draft and check Esc and Enter.
- **Music** — The owner reported that the sidebar works. The command above uses public Browse. Test [signed-in Browse](docs/authentication.md#personalized-music-home) separately with permission. The [earlier file error](docs/troubleshooting.md#for-you-session-errors) remains unexplained. Ctrl+A edits a [session copy](docs/troubleshooting.md#missing-playlist-additions). Check whether the song is missing before exit.
- **Release** — Live grant expiry and rotation, concurrent grant changes, native packaging, macOS and remaining [platform checks](docs/platforms.md) are open. See [progress and approvals](ROADMAP.md) and [contributor checks](CONTRIBUTING.md).
