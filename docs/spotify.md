# Spotify experiments

## Phase 6.1 terminal player

For the [private playback test](../INSTALL_SPOTIFY_STREAM.md), run `cargo run --locked --example spotify_stream -- --spotify`. Sign in with Premium, close the sign-in tab and choose a [Connect device](https://developer.spotify.com/personal/documentation/web-api/reference/get-a-users-available-devices). The terminal sends [playback commands](https://developer.spotify.com/personal/documentation/web-api/reference/start-a-users-playback) to that device. If needed, append `--browser-player` and leave the playback tab open. The [December 16 tester result](phase-6.md#spotify-terminal-player) applies only to browser playback.

The terminal uses the shared layout, input and queue. Search loads up to ten results per category. Other lists load up to 200 entries. Edits apply to session copies of playlists. Click **↻** to fetch the open playlist again and keep your session additions. Lyrics, radio, discovery and related tracks are unavailable. The test ends after ten minutes. See the [security boundaries](../SECURITY.md#phase-61--private-spotify-playback-test).

## Phase 5.5 read-only checker

For the Linux preview see the [tester guide](spotify-tester.md). Contributors can [work on the Spotify crate independently](provider-development.md).

The [standalone example](../examples/spotify/main.rs) has two modes. The offline mode simulates a controller. The live mode tests read access while Spotify handles playback. Both work independently of the YouTube Music player.

## Try it without an account

From the repository root in an 80×24 or larger terminal, run

```sh
cargo run --locked --example spotify
```

The example uses fictional data and makes no network requests. Cargo may need to download build dependencies on a fresh machine. With a populated cache you can add `--offline` before `--example`.

- Press Enter twice to select a playlist and simulate playing its first track. Try Space to pause, `⇧E` for next and `⇧Q` for previous.
- Press `/`, type `piano` and press Enter. Search leaves the current queue alone until you choose a new track.
- Press Shift+Tab (or `a` in Left) and choose **Disconnected**. Select a track again to see the device picker. Choose Desktop or Soloist and press Enter on the track to start again. All devices are simulated. There is no sound.
- Use Esc to return or Ctrl+C to interrupt the example. The example reads [your keymap and theme](configuration.md) on startup. Append `-- --no-config` for the defaults.

## Live check for the tester

Use a private terminal and a browser on the same machine. The tester with Premium can own the [Personal Web API app](https://developer.spotify.com/personal/documentation/web-api/concepts/access-tiers). Someone already invited to an existing app can use its Client ID if its callback is configured. No Soloist installation, Google login or client secret is needed.

1. In the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard), create a personal Web API app or open an existing one. For a new app, use a name like **Library check** and describe it as a private read-only playlist, search and playback-state test. Review the [app registration instructions](https://developer.spotify.com/personal/documentation/web-api/concepts/apps) and terms.
2. Save `http://127.0.0.1:8000/callback` as a redirect URI. Use that exact IP and path. The local port changes each run, as allowed by Spotify's [PKCE loopback rules](https://developer.spotify.com/personal/documentation/web-api/concepts/redirect_uri).
3. From the repository root, run the command below. Paste only the **Client ID** into the masked field, then press Enter. Read the separate consent screen. Cancel to leave before any connection.

   ```sh
   cargo run --locked --example spotify -- --check-live
   ```

4. If you agree, press the displayed approval key. Open the temporary link in your browser within two minutes. Confirm the app name and permissions on Spotify's sign-in page. Return to the terminal after approving.
5. Use the arrows and Enter to run each check. Start a song in the Spotify app and check playback state. Pause in Spotify and run that check again. Results update on request only.
6. Close the example with Ctrl+C. Remove the app in [Spotify account settings](https://www.spotify.com/account/apps/) to revoke access. Quitting discards the local grant. The browser and Spotify may retain records.

| Check | What to expect |
|---|---|
| Playlists | Reads the [first playlist](https://developer.spotify.com/personal/documentation/web-api/reference/get-a-list-of-current-users-playlists) and at most [one entry](https://developer.spotify.com/personal/documentation/web-api/reference/get-playlists-items). Empty lists and inaccessible entries are separate outcomes. An editorial playlist may be inaccessible. |
| Search for piano | Sends the fixed [catalog query](https://developer.spotify.com/personal/documentation/web-api/reference/search) and checks for one track match. |
| Playback state | Reads [current player state](https://developer.spotify.com/personal/documentation/web-api/reference/get-information-about-the-users-current-playback). Expect Playing or Paused on an active device. Private, restricted and inactive devices have their own results. |

**Report only the outcome of each check**, including whether the status followed play and pause. Keep links, screenshots, ID, codes, keys and account details private. If access is denied, check the app owner or invited account. After expiration, run a new session. If rate limited, wait before retrying.

## Scope and evidence

[PKCE](https://developer.spotify.com/personal/documentation/web-api/concepts/authorization-code-pkce-flow) requests only `playlist-read-private` and `user-read-playback-state`. No grant is saved or refreshed. A session lasts at most ten minutes. The checker displays fixed status messages and sends no playback or playlist changes. See the [security review](threat-model.md#phase-55--standalone-spotify-experiment) and [provider constraints](feasibility.md#spotify-feasibility) before considering a real controller.

These developer checks use synthetic data, a temporary local listener and a private terminal. They never follow the sign-in redirect to Spotify.

```sh
cargo test --locked --offline -p vibes-spotify
cargo test --locked --offline --example spotify
cargo build --locked --offline --release --example spotify
python3 -B tools/check_spotify.py
```

The tester confirmed the earlier read-only checks. Use `cargo test --locked --offline --example spotify_stream` for the separate shared player tests. Automated tests use simulated responses and do not verify audible output.
