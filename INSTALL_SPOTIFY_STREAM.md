# vibes · Spotify terminal player

Run `./vibes` to open the Spotify test. After sign-in, click **Enable audio** once in the browser. **Return to your terminal** for playlists, search, the queue and playback controls. The [Spotify Web Playback SDK](https://developer.spotify.com/personal/documentation/web-playback-sdk/tutorials/getting-started) plays the audio in a browser tab. Leave that tab open beside the terminal. You can keep the Spotify desktop app closed throughout.

## 1. Prepare

The terminal uses your current terminal palette automatically. The playback tab follows your browser's light or dark preference. Neither changes your saved theme.

- Use Linux x86_64 with glibc 2.34 or later, a terminal at least 80 columns by 24 rows and a current desktop browser with protected playback enabled. Use a trusted browser profile on the same computer.
- Use your own **Spotify Premium** account. In the [Developer Dashboard](https://developer.spotify.com/dashboard), open your personal app or create one for this private test. Select Web API and Web Playback SDK if asked.
- Save the redirect URI exactly as `http://127.0.0.1:8000/callback`. The port changes each run under [Spotify's loopback rules](https://developer.spotify.com/personal/documentation/web-api/concepts/redirect_uri). Keep the public **Client ID** handy. Keep your client secret private.
- Turn down the volume. Starting a song can interrupt Spotify playback elsewhere on your account.

## 2. Verify and run

This is an unsigned private build. Save the ZIP to Downloads. Compare the output below with the SHA-256 sent separately by the sender. Stop if it differs.

```sh
cd ~/Downloads
sha256sum vibes-spotify-tui-linux-x86_64.zip
```

Extract into a fresh directory. Check that every file says `OK` before starting.

```sh
unzip vibes-spotify-tui-linux-x86_64.zip
cd vibes-spotify-tui
sha256sum -c SHA256SUMS
```

```sh
chmod u+x ./vibes
./vibes
```

## 3. Sign in

1. Paste the 32-character **Client ID** into the terminal and press Enter. The field only shows a character count.
2. Review the permissions. The SDK requests streaming, private profile and email access. Private playlist access lets the terminal show your playlists. Playback control allows starting a track on the browser player. The test makes no profile lookup. Press Enter to agree or Esc to leave.
3. Open the private link shown in the terminal in your browser within two minutes. Sign in only on Spotify's site. Keep the resulting playback tab open. Never share the link, browser address or developer tools.
4. Click **Enable audio** in the tab and return to the same terminal. Look for **SPOTIFY** in the top bar and your playlists in the main panel. Leave this tab open. You can minimize it.

## 4. Try the terminal player

1. Press **Ctrl+Space** or click **Search** in the top bar. Type a familiar artist and press **Enter**. Searching should stay silent.
2. Use **←** and **→** to switch between the available categories. Open an album with **Enter**, move to a song with **↑** or **↓**, then press **Enter** to play. Confirm you hear the song on this computer and that the timeline advances.
3. Press **Space** to pause and resume. Highlight another track, press **Ctrl+Q** to play it next, then **z** to inspect the queue. Try **Shift+E** to advance. Resize the terminal while a track plays.
4. Pause, press **Ctrl+C** and confirm with **Enter**. Close the tab. The test ends after ten minutes and saves no sign-in. Spotify and your browser can retain account or history data. [Remove the app's access](https://www.spotify.com/account/apps/) after testing.

| Keys | Action |
| --- | --- |
| **?** / **Esc** | Show shortcuts / go back or cancel |
| **a** | Open Browse from the main list and choose Playlists |
| **↻** | Fetch the open playlist again |
| **Tab** / **Shift+Tab** | Move focus between panels |
| **/** | Filter the current list |
| **Ctrl+Q** / **Ctrl+N** | Play next / append to the queue |
| **Shift+Q** / **Shift+E** | Previous / next track |
| **Shift+A** / **Shift+D** | Seek back / forward |
| **−** / **+** / **m** | Lower volume / raise volume / mute |
| **Ctrl+A** then **Tab** to switch sources | Add the playing song or selection to a session copy of a playlist |

Playlist edits disappear on exit. Search shows up to ten results per category. Other lists load up to 200 entries. Some playlists may be inaccessible. Lyrics, radio, discovery and related tracks are unavailable in this build. The test uses Spotify only.

If a shortcut is intercepted by the terminal, click **Search** or press **a** from the main list and choose Search. If the tab cannot connect, check protected playback, Premium status and app permissions. If sign-in times out or the tab reloads, exit and start a fresh test. If Spotify reports a rate limit, try later.

## 5. Report privately

Send the build ID from `BUILD.txt`, Linux distribution, browser version and whether sign-in, the terminal player, album search, the queue, **audible playback**, pause, resume, track change and exit worked. If something failed, describe the step and the short message on screen. Leave out screenshots, logs, URLs, credentials and account or song details.
