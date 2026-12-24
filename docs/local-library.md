# Local library and playback settings

On Linux, use `--library` to keep a collection between sessions. For example, from the checkout run

```sh
vibes play --library examples/first-light.ogg
```

Press Space to start. Quit with Ctrl+C and Enter. Reopen with `vibes play --library`. The queue comes back **paused** at the saved entry and second, even when the song appears twice. The first import sets the queue. Later imports add new paths to the collection and keep your queue. An empty queue stays empty.

Use direct paths to up to 400 regular WAV, FLAC, MP3 or Ogg files. The music stays in place. If a file moves, the saved path remains in the collection. Skip it or restore the file there and retry. Library mode requires the interactive player and cannot be combined with the album, fixture or lyrics options.

## Find and organize songs

Right-click a song in the main list or highlight it and press **F10**. The header also shows **Menu** when space permits. Use the movement keys and Enter or click a choice. Esc cancels.

- Use **Sort by** for title, artist, album, duration or original order. `v` toggles title order. Sorting changes the view and leaves the queue alone. Missing values sort last.
- Use `/` to match filenames, artists and albums. The player reads up to 64 KiB per file in the background. Artist and album can come from ID3, FLAC or Vorbis comments, or a filename like `Artist - Album - Title.ogg`. Duration comes from WAV, FLAC or an ID3 length tag when available. Titles use filenames.
- Choose **Liked**, **Favourite** or **Rating** for the highlighted song. Ratings run from one to five. **No rating** clears the value. Open **Local library and playlists** to browse the resulting collections.
- Choose **Add to playlist** for the selection. Name the first playlist when prompted. Use **New playlist** to create more. Each of the 64 playlists can hold a song once. Names must be unique and up to 60 characters long.
- Highlight or open a playlist to rename or delete it. Open a song's menu inside a playlist to remove that song. Confirm removal or deletion with Enter on the named action. Cancel is selected first. Both operations keep your audio files.

## History and privacy

**Record history** starts off. Enable it under **Menu → Settings** to record confirmed playback starts. Repeated updates and pausing and resuming the same play count once. **Listening history** keeps the latest 500 starts with timestamps. **Listening statistics**, **Recently played** and **Most played** use that window. Select a row to play it. Switching history off keeps previous entries. **Clear listening history** clears entries and statistics after confirmation.

Only `play --library` uses this file. Ordinary playback, the demo and signed-in sessions leave it alone. [YouTube Music additions](navigation.md#add-to-a-playlist) are saved separately on YouTube. The local library sends no changes, history or ratings to a provider.

The private, unencrypted file is `$XDG_STATE_HOME/vibes/library/local.json` (normally `~/.local/state/vibes/library/local.json`). It contains absolute paths, playlists, likes, favourites, ratings, the history preference, any recorded starts and the queue position. The player saves imports, checks for changes every ten seconds and saves on exit. A crash can lose changes since the last save.

Only one library session can write at a time. If the file fails validation, close the player and keep a private backup before restoring a known good copy. The directory and file must be accessible only to your account. To start over, close vibes and remove just `local.json`. This leaves the music in place.

## Playback settings

Open **Menu → Settings**. Playback choices apply to this session. The timer pauses playback after 5, 15, 30, 45, 60 or 90 minutes. Choose **Off** to cancel.

| Source | Sleep timer | Speed and volume normalization | Quality |
|---|---|---|---|
| Local files | Yes | Yes | Fixed by file |
| Authorized YouTube audio in vibes | Yes | Yes | Best or Data saver on the next song |
| Spotify browser SDK preview | Yes | Browser controlled | Browser controlled |
| External YouTube Music player | External | External | External |

Speed ranges from 50% to 200%. Normalization uses mpv's dynamic audio normalizer and starts off. Data saver requests a lower-quality audio stream, preferring WebM and falling back to M4A. The actual formats depend on the source.

## Track transitions

The [private streaming measurements](performance.md#private-audio-transitions) use a separate network fixture. For local files, the Linux silent mpv test measured a median of 403 ms from the end event to the next playing event over five two-second WAV transitions. Those events cannot establish the audible gap. Gapless playback remains unverified. Crossfade needs overlapping audio and a mixer. The current player stops one track before starting the next. Evaluate memory, CPU, peak levels and decoder recovery before adding overlap.

To repeat the measurement with generated files and silent output, run

```sh
cargo test --offline --bin vibes local_resume_controls_and_transition_latency -- --ignored --nocapture
```
