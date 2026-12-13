# vibes · Phase 6.1 handoff

The next step is a two-launch YouTube Music test on the owner's Linux desktop. The latest changes have passed offline checks. Real Google renewal, uninterrupted audio over a long session and native macOS Keychain behavior still need verification. Stay in Phase 6.1 until the owner approves the next phase.

## Start the next session

```text
Read AGENTS.md and BRIEF.md in full, then handoff.md, the latest ROADMAP.md entries and relevant decisions. Check git status. Stay in Phase 6.1. Help me test remembered YouTube Music sign-in and playback on Linux. Check the build and offline prerequisites, then guide me through two launches. Leave browser consent and account actions to me. Keep credentials private and preserve my keyring and cache. Record verified results and any blockers in ROADMAP.md. Stop before Phase 7.
```

## Run the test

From the checkout, build with the locked dependencies. Add `--offline` if Cargo already has them. See [Linux prerequisites](docs/dependencies.md#linux-build-options--2026-12-12) and the [private audio setup](docs/authentication.md#private-audio-preview).

```sh
cargo build --locked --release
./target/release/vibes login --authorized-audio --remember --check
```

The offline check passed on the Linux host on 2026-12-13. If a sandbox reports `missing_dependency`, repeat the check in the host terminal before changing the installation. It skips Google and the keyring. Linux needs an unlocked Secret Service provider and the system `/usr/bin/secret-tool`. The catalog uses [ytmusicapi 1.12.4](docs/authentication.md#youtube-music-catalog). Use private audio only with permission for the tools and music.

**Owner runs this same command twice**, closing the first session before the second.

```sh
./target/release/vibes login --authorized-audio --remember
```

1. On a first grant, review the agreement and complete Google sign-in in the browser. Confirm Playlists opens. A valid existing grant can skip consent. Default sign-in includes public comments. Avoid Submit during testing because it publishes immediately.
2. Open a playlist and press Enter on a track. Try Space to pause and resume, Shift+D to seek, and Shift+E to skip. Check Browse → Home, Explore or Charts, then return using Playlists. Quit with Ctrl+C and Enter.
3. Relaunch with unchanged settings. Expect Playlists after Google validates the grant, without the agreement or browser. Check that the playlist reopens and audio continues through a track change. Record only the outcome, elapsed time and short error, if any. Keep links, channel details, tokens and raw logs private.

## What to check if it fails

- **Sign-in** — [Startup](src/youtube/session.rs) validates [one saved grant](src/youtube/vault.rs) per OS user. Renewal never extends the original seven days. The foreground session lasts up to one hour. Recheck flags, desktop capabilities and agreement changes before diagnosing a repeat prompt. See [troubleshooting](docs/troubleshooting.md#remembered-sign-in).
- **Metadata** — The [cache](src/youtube/cache.rs) requires a fresh channel check. Playlist snapshots last up to seven days. Public Browse sections last up to 24 hours within that snapshot. These are anonymous catalog results. Search results and playlist edits stay in the session. [Local logout, cache deletion and Google revocation](docs/authentication.md#remember-a-sign-in) are separate operations.
- **Audio** — If playback stops, note whether retry works, whether Playlists remains available and whether the error mentions a redirect. Review [recovery tests](docs/phase-6.md#interrupted-audio) before changing retry behavior.
- **Release work** — Verify Linux packaging of secret-tool, native macOS Keychain, concurrent grant changes and the remaining [platform checks](docs/platforms.md). Spotify remains a separate post-1.0 option. AI and artwork are deferred.

See the [documentation index](docs/README.md), [current evidence](ROADMAP.md) and [contributor checks](CONTRIBUTING.md). Earlier studies and benchmark counts describe the build tested at the time.
