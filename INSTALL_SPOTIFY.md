# vibes · Spotify first test

This is a read-only check for **Linux x86_64**. You’ll test playlists, search and playback status. Spotify plays the music. The checker cannot control playback or change your library.

Use a private terminal at least 80 columns wide and 24 rows tall and a browser on the same computer. Run `uname -sm` if you’re unsure about your system. This build requires `Linux x86_64`. You don’t need GitHub, Rust or administrator access.

## 1. Verify and unpack the ZIP

Save the ZIP in Downloads. This preview is unsigned. Compare the result below with the checksum you received from the sender through a trusted channel. Stop if they differ.

```sh
cd ~/Downloads
sha256sum vibes-spotify-linux-x86_64.zip
```

Extract the ZIP into a fresh folder. If you already used your file manager, open a terminal in the folder containing this guide and skip the next two commands.

```sh
unzip vibes-spotify-linux-x86_64.zip
cd vibes-spotify
```

## 2. Try the offline demo

In the folder containing this guide, check the executable first.

```sh
sha256sum --check SHA256SUMS
```

Continue only if you see `spotify: OK`.

```sh
chmod u+x ./spotify
./spotify --no-config
```

Expect **Offline simulation**. Press Enter twice to simulate playing a song, Space to pause and Ctrl+C to quit. The demo is silent and uses fictional music.

## 3. Configure your own Spotify app

1. Open the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) with your [Premium account](https://developer.spotify.com/personal/documentation/web-api/concepts/apps).
2. Open your Web API test app and edit **App details** under **Basic Information**. For a new app, choose **Create app**, enter a name and description, select Web API and review the terms.
3. Add this redirect URI exactly as shown and save it.

   ```text
   http://127.0.0.1:8000/callback
   ```

4. Copy the **Client ID** from the app overview. Keep it local. Never paste or send the client secret.

If Spotify rejects the redirect, check for `127.0.0.1` instead of `localhost` and remove any trailing slash. The actual port changes each run, as [Spotify permits for PKCE](https://developer.spotify.com/personal/documentation/web-api/concepts/redirect_uri).

## 4. Sign in

```sh
./spotify --no-config --check-live
```

1. Paste your 32-character Client ID into the masked prompt and press Enter.
2. Review `playlist-read-private` and `user-read-playback-state`. Press Enter on **Agree and continue** or Esc to cancel.
3. Keep the terminal open. Within two minutes, open the private link in a browser **on this computer**. If it expires, restart step 4.
4. Sign in on Spotify with the app owner account. Verify your app name and permissions before approving. Return to the **Signed in** screen.

## 5. Run the checks

Use ↑ and ↓ to select each row and Enter to run it.

| Check | What to try |
| --- | --- |
| Playlists | Read the first playlist and at most one entry. An empty or inaccessible list is useful feedback too. |
| Search for piano | Look for **Track match found** or a message saying there were no matches. |
| Playback state | Play a song in Spotify and run the check. Pause in Spotify and run it again. Look for **Playing** then **Paused**. |

If the playback check shows an inactive, private or restricted device, report that result. Press Ctrl+C to quit. Local access ends on exit or after ten minutes. To revoke access at Spotify, remove the test app from [connected apps](https://www.spotify.com/account/apps/).

## 6. Reply privately

Run `cat COMMIT` to find the build ID. Send only these results. Leave out screenshots, logs, links, credentials, Spotify IDs and music titles.

```text
Build and Linux version:
Offline demo and sign-in:
Playlists:
Search:
Playback while playing / while paused:
First unclear or failed step:
```
