# Private Spotify check for Linux x86_64

This guide covers the read-only GitHub preview. For the shared terminal player with Spotify Connect or browser audio, see the [Spotify TUI guide](../INSTALL_SPOTIFY_STREAM.md).

Use this standalone preview in a private terminal at least 80 columns wide and 24 rows tall. You need a browser on the same machine. No Rust installation or GitHub account is required. This is an unsigned test build. Obtain the expected SHA-256 from the owner through a trusted channel.

## Before signing in

After unpacking the download, compare the checksum with the one the owner sent. Stop on any mismatch. Extract into a fresh directory.

```sh
sha256sum --check SHA256SUMS
tar -xzf spotify.tar.gz
cat COMMIT
./spotify --no-config
```

The first run uses fictional data. Press Enter twice to simulate playing a song, Space to pause, then Ctrl+C to exit. There is no sound.

## Optional read-only check

Use your own Premium account and Web API app in the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard). Save `http://127.0.0.1:8000/callback` as a redirect URI. Copy the Client ID and sign in with the app owner account. If using another developer’s app, ask them to invite your account and confirm the app name and Client ID privately. Never share a client secret, password, token, browser link or authorization code.

```sh
./spotify --no-config --check-live
```

1. Enter the Client ID at the masked prompt. Review the requested access. Esc cancels before sign-in.
2. If you agree, follow the temporary link on this computer within two minutes. Verify the app name and permissions on Spotify before approving.
3. In the terminal, run Playlists and Search for piano. The checker reads at most one playlist entry and one search match.
4. Play a song in Spotify and run Playback state. Pause in Spotify and run it again. The checker reads status on request and cannot control playback.
5. Press Ctrl+C to discard the local grant. It also expires within ten minutes. [Remove the app from Spotify](https://www.spotify.com/account/apps/) to revoke access.

## What to report privately

Send the build commit, Linux version, whether sign-in worked, the result of each check and whether the status changed after pausing. Mention any point where you got stuck. Omit raw logs, screenshots, links, IDs, account details and music titles.
