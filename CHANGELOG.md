# Changelog

## Unreleased

### Player controls

- Set any whole percentage from 0 to 100 with `vibes volume`. On Linux, a second player in the same private runtime directory exits before sign-in. CLI commands still reach the running player.
- Press Shift+S or click **Share** to copy the current YouTube Music song link. Use **F10 → Share** for the selected song.
- Queue moves use Alt+W and Alt+S in the default layout. Vim keeps K and J.
- Vibes ignores right-clicks. Select a song and press F10 or click **Menu** in the header.
- Double-click a song in Related to play it immediately. Use **+ Queue** to add it for later.

### YouTube Music

- The supported minimum is 40 columns by 20 rows. Scroll through the sign-in and privacy sections with the keyboard or mouse wheel. The agreement and buttons stay visible.
- Vibes requests English interface labels and keeps the existing region. A verified [Music session](docs/authentication.md#personalized-music-home) supplied with `--music-home` personalizes Browse, Related and automatic radio for that launch.
- Confirm **Save** to return to browsing while [playlist additions](docs/navigation.md#add-to-a-playlist) finish in the background. The player reports failures.
- Playback recovery preserves the current queue entry and seek position after a mid-song HTTP 403. The player reuses prepared audio and pending lyrics when switching songs.

## [0.1.0-preview.1](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1) · 2026-12-24

The first public Linux x86-64 preview is available through [Homebrew or direct download](README.md#try-it). Try `vibes --demo` without an account. Playback requires system mpv 0.42+ at `/usr/bin/mpv`. The [YouTube Music preview](docs/authentication.md) requires your own Google Desktop client and yt-dlp. The Spotify experiment remains separate.

### 2026-12-24 · Terminal theme and Vibes Mono

- New installations follow your terminal’s colors. Return to **Terminal theme** from Settings, theme preview or `--theme terminal`. Existing named themes still work.
- The Linux player archive includes optional Vibes Mono 1.02 and VibesMono Nerd Font 1.02. Setup leaves installed fonts alone.

### 2026-12-24 · YouTube Music playlists

- Right-click a song in your own playlist or open **F10 → Remove from playlist**. Review the entry, then click **Remove** or press **Ctrl+D**. Playback and the queue stay intact.
- Remembered sign-ins with editing enabled need a fresh agreement for removal. Google permissions are unchanged.

### 2026-12-24 · List navigation

- Click the parent name in the header to go back. Click the current title to focus the list.
- Click a match to select it while typing in Filter. Double-click to play it without pressing Enter first.

### 2026-12-24 · Running player controls

- Control YouTube Music from a second Linux terminal with `now`, `play`, `pause`, `next`, `prev`, `volume`, `queue` and `add`. Try `vibes play "Teardrop"` to play a song by title. [Command guide](README.md#control-the-running-player).

### 2026-12-24 · Audio meter

- Press `e` to choose Spectrum, Echo, Tide or off. In-app YouTube Music and local playback remember the same choice between launches.

### 2026-12-24 · CLI installation

- Run `./target/release/vibes setup` to make the command available outside the build directory. Setup preserves existing entries and reports whether this build is on `PATH`.

### 2026-12-24 · YouTube sign-in

- Select **Remember me** before signing in to return with `vibes` for up to seven days. Use `vibes logout` to forget the saved sign-in.
- Agree and Retry request a new window in supported default browsers on Linux. Other browsers keep the desktop portal and manual link options.

### 2026-12-23 · Audio meter

- Press `e` during in-app playback to cycle through three animated playbar backgrounds. Spectrum shows rising columns, Echo scrolls past beats to the left and Tide blends rolling waves. A fourth press switches the meter off.

### 2026-12-23 · YouTube Music playlists

- Ctrl+A now saves songs to playlists you own after confirmation. The picker checks for duplicates and asks before adding another copy. Remembered sign-ins with editing enabled require a fresh agreement.
- Run `vibes add` on Linux to open the picker for the playing or paused song in the running in-app player.

### 2026-12-23 · Settings

- Click a setting or press Enter to cycle through its values without closing the panel. The selected row shows the new value. Reloading configuration also keeps Settings open.

### 2026-12-23 · Playback recovery

- If two audio links are denied mid-song, Vibes waits about two seconds and tries once more to resume where you left off. Pause, Stop and Skip still work during recovery.

### 2026-12-23 · Info tabs

- In-app YouTube playback prepares Lyrics, Related and enabled public comments for the playing song, plus Lyrics for the next song. Replies load when you open a thread.
- Review the updated data sharing agreement on your next in-app sign-in. Use `--read-only` to keep comments private.

### 2026-12-23 · Playlist filter

- Opening a playlist from Playlists clears the filter. Press Esc to see all playlists again with your choice highlighted.

### 2026-12-21 · Private YouTube playback

- Reuse the anonymous resolver and try combined formats when audio-only streams are unavailable. Video stays off.
- Wait for a stream’s reported start time before requesting audio. Skip and Stop cancel the wait.
- After an HTTP 403, prefer another available audio format or bitrate. If playback stops after a denied link, press Space to retry at the saved position.
- Skip up to four consecutive unavailable songs. Select a skipped song in Queue to retry. A rate limit stops playback even when switching to a preloaded song.
- Added an optional [audio cache](docs/authentication.md#optional-audio-cache). It starts off. Private playback needs a new agreement.

### 2026-12-21 · Signed-in menus

- Search now looks like the other Browse entries and opens the same popup as Search in the header and Ctrl+Space.
- Removed **[+ Playlist copy]** from signed-in lists. Ctrl+A still opens the session playlist picker.

### 2026-12-21 · Playback defaults

- YouTube Music automatically continues into radio after the last playlist song, even when the song ends before the full playlist loads. A failed radio lookup no longer disables radio for later playlists.
- Play YouTube Music inside Vibes after confirming permission. The separate Spotify playback test now asks you to choose a Spotify app or speaker. Add `--browser-player` to either launch command to use browser audio.

### 2026-12-21 · First launch

- Choose a music source on first launch. Reopen the last player automatically or switch with `vibes setup`. Use `vibes --demo` for the offline demo.
- Use `vibes --youtube` as a shortcut for `vibes login`. The separate Spotify test player accepts `--spotify`. Source selection leaves sign-in permissions and credentials alone.

### 2026-12-21 · Compact playbar

- Repeat and Shuffle now sit to the right of volume. Hover over either icon to see its state and shortcut. They hide together when space is tight. Ctrl+U and Ctrl+X still work.
- Keep more of the song title visible while loading, playing and pausing in smaller windows.
- Show `--:--` for an unknown duration in the short playbar. Keep long times readable beside the volume control.

### 2026-12-21 · Faster YouTube Music switches

- Check the local resolver version in the background after private playback consent. Reuse mpv on manual switches when it confirms the previous song has stopped.
- Prepare the next eligible song sooner. A skip can continue a matching download already in progress. Songs that need a fresh link can still take longer to start.
- Add optional [playback timing logs](docs/troubleshooting.md#reading-signed-in-player-errors) and [automated Linux playback checks](docs/performance.md#automated-playback-checks). The local summary includes time spent recovering from a rejected link.

### 2026-12-19 · YouTube Music playback reliability

- Renew matching remembered sign-ins during playback. Resume interrupted transfers with up to three retries and one fresh link.
- Allow one verified Google media redirect for the same audio before the first byte. A failed preload drops the rejected link. Some tracks can still be unavailable.
- Start looking up a selected song while the old decoder closes. Repeated clicks or Enter during startup keep the pending request.
- Keep playing buffered audio during connection loss and resume on a small refill. Once the song is fully buffered, preload about 15 seconds per queued song, next song first, within 8 MiB of RAM. This requires a new sign-in for remembered private playback sessions.

### 2026-12-17 · YouTube Music buffering and library

- Start authorized in-app audio as soon as the decoder is ready. Keep filling the current song buffer in RAM while playing or paused. Rewind without reconnecting.
- Reuse mpv after a song finishes and open the next audio request while the previous output drains.
- Refresh Your playlists or a single playlist. Keep the last complete list on interrupted sync.
- Open [Liked Songs](docs/authentication.md#streaming-library) through signed-in Music Browse. In authorized in-app playback, choose whether to save the queue or record history on this device.

### 2026-12-17 · Library and playback

- Opt into a [local library](docs/local-library.md) with `vibes play --library`. Reopen a queue paused at the saved second. Save playlists, likes, favourites and ratings. Enable listening history separately for recent plays and statistics.
- Right-click a song or press F10 to open its menu. Sort by available metadata or use `v` for title order.
- Set a sleep timer, adjust playback speed and normalize volume where supported. The authorized YouTube audio preview also has a data saver option.

### 2026-12-17 · Everyday controls

- The main list filter clears after you play or queue a song or add the selection to a playlist. The highlighted song stays selected.
- Ctrl-click individual songs or Shift-click a range. Drag a Queue row to reorder and press `u` to undo.
- The playbar shows Shuffle and Repeat when space permits. Repeat now works in the in-app streaming player.

### 2026-12-17 · Searchable shortcuts

- Both presets now leave range selection, theme preview, transliteration, mark scope, Related, Follow, Lyrics and artist or song details [unbound](docs/keybindings.md#custom-shortcuts). Press Tab from the list and use Left or Right to switch Info tabs. The mark scope button remains in the footer.
- Click **↻** to refetch just the open YouTube or Spotify playlist. Queued songs and session additions stay available.
- Removed `b`, `Shift+C`, `g h`, `g l`, `Alt+A`, `g p`, `Shift+R` and `Alt+R` from both presets. Use Shift+Tab or Tab to reach Browse or Info, the header or Browse for Playlists and Ctrl+A then Tab for the list selection. Existing custom bindings still work.
- Press `?` to browse [shortcuts by task](docs/keybindings.md). Press `/` to find an action or key. Help follows your active bindings and rearranges the groups as you resize the terminal.
- Catalog search, local filters and Help share a rounded, padded search bar. Short panes use one row. Narrow windows keep the end of the query visible.

### 2026-12-16 · Private Spotify terminal player

- The [Spotify streaming test](INSTALL_SPOTIFY_STREAM.md) now opens the shared Vibes player after sign-in. Search by category, open albums and playlists, and control playback and the queue from the terminal. The test follows the terminal palette by default.
- A browser tab runs the Spotify Web Playback SDK. The ten-minute test keeps playlist edits in memory. The read-only checker remains available separately.

### 2026-12-16 · Provider development

Extracted read-only Spotify checks into a workspace crate. Added owner review guidance, pull request checks and separate private Linux previews for the player and Spotify tester.

### 2026-12-16 · Add the playing song

- Press Ctrl+A to add the playing or paused song to a session playlist. Alt+A adds the highlighted or marked songs. Tab switches sources in the same picker. Enter accepts and Esc cancels. A track change leaves the original song ready to add.

### 2026-12-16 · Player diagnostics

- The [private log](docs/troubleshooting.md#reading-signed-in-player-errors) identifies the failed terminal operation and distinguishes audio resume attempts, link refreshes and final playback failures. Fixed codes keep links, account details and raw error text out of the log.

### 2026-12-16 · Fewer popups

- Queue edits take effect immediately. Press `u` or click Undo while the edit can still be reversed.
- Choose a playlist with one Enter, including for marked songs. Use `Alt+M` to limit an edit to marks that match the filter.
- Filter the focused pane and write private notes in place. Esc cancels. Publishing a public comment still requires Submit.
- Local lyric import is available through an optional `local_lyrics` binding. The `--lyrics` option for local playback is unchanged.
- See the [UI design principles](docs/design-principles.md) for examples and review checks.

### 2026-12-16 · Queue shortcuts

- In Left and Vim, Ctrl+Q now plays the selection after the current song and Ctrl+N adds it to the end of the queue.

### 2026-12-14 · Private playback

- Fixed [yt-dlp selection](docs/authentication.md#private-audio-preview) when a system update hides a compatible second installation. `vibes login --authorized-audio --check` now verifies the same pinned version as playback offline.

### 2026-12-14 · Player diagnostics

- Added a [private rotating log](docs/troubleshooting.md#unexpected-exits) for crashes, errors and warnings. Panic records include the source location and last player size. Use [logging settings](docs/configuration.md#player-log) to keep errors only or disable logging.

### 2026-12-14 · Volume

- Adjust volume in 30 steps from −60 to 0 dB with silence at 0%. The startup level now reads 80%, close to the previous loudness. Each meter tick covers three steps.
- Smooth volume changes during playback and group wheel bursts over volume. Restore the original ten-block meter with a dot and a small square for intermediate levels.

### 2026-12-14 · Navigation

- Aligned Search with the music destinations and grouped them under Browse and Mixes. Removed Account from the player menu. Manage access in [Google connections](https://myaccount.google.com/connections).
- Type directly in the Search field at the top of Browse. Ctrl+Space and Search in the header still open the popup. Both send the same query on Enter.
- Use one ↻ button in the main view header or `Alt+R` to refresh the open Browse section, collection or mix. Removed the sidebar Refresh rows.
- Use one top menu, Browse sidebar, main view, Info sidebar and playbar across sources and terminal sizes.
- Show `␣ play/pause` directly after `WASD nav` and label Enter as `select` in Browse, lists and Queue. Keep `g p` for Playlists in Help and off the playbar.
- Use `a` and `d` to move between panes. Focus stops at Browse and Info, including with Shift+Tab and Tab. Collapsed sidebars open for the visit and close when you leave. Click the inward arrow to pin either sidebar across launches and the outward arrow to hide it.
- Press Esc to dismiss a layer or return to the parent list. Backspace only edits text. The player no longer offers browser-style Back and Forward shortcuts.
- Remove any `back` and `forward` overrides under `[keys]`. Use `erase` to change the text deletion key.

### 2026-12-14 · Search and Filter

- Use `/` to filter in either keyboard layout. Lowercase `f` is free for custom shortcuts.
- Press Ctrl+Space to open Search in signed-in sessions with either keyboard layout. Override or disable `music_search` under `[keys]`.

### 2026-12-13 · Help and shortcuts

- Replace Classic with the default Left layout. Vim remains available. Older `classic` settings and flags select Left and retain explicit shortcut overrides.
- Group **Focus Queue or return**, **Add to end of queue** and **Play after current song** together in Help. Clarify history, selection, playback, playlist copies and comments.
- Use Ctrl+A for a playlist copy in every preset. This replaces Shift+A in Vim and retires the classic Ctrl+Q quit alias. Ctrl+C still asks to quit.
- Honor remaps in text fields, pending key sequences, sign-in prompts and compact hints. Keep printable text available while editing.

### 2026-12-13 · Playlist copies

- Label the signed-in button **[+ Playlist copy]** and explain in the picker that edits disappear on exit. The status line identifies the session copy even with long playlist names.

### 2026-12-13 · Signed-in Music Browse

- Extend the optional Music session to manual Browse reads, including searches, Top Picks, Radio, Discovery, Explore, Charts and nested collections. Check the supplied file after consent and show channel verification after a successful fresh load.

- Add [For You](docs/authentication.md#personalized-music-home) for private testing with an existing ytmusicapi session and provider permission. Review the risk of account suspension each time. Public Browse remains the default.

### 2026-12-13 · Returning to Vibes

- Add `--remember` to each login to reuse a saved sign-in and agreement for up to seven days. Successful validation opens Playlists directly. Use `vibes logout` to remove the saved sign-in locally.
- Keep Playlists and Search in the signed-in header. Use the edge arrows for Browse and Info.
- Expand Home, Explore and Charts to see available public YouTube Music sections. Reuse section results across launches for up to 24 hours or choose Refresh.

### 2026-12-13 · Sign-in

- Combined the permissions for the selected mode on one screen. Press `?` to read the details.
- Agree and Retry now open Google sign-in through the Linux desktop portal. A manual link appears if needed and disappears once used. The player opens directly in Playlists.

### 2026-12-13 · Info sidebar

- Wrapped the active lyric, highlighted its timestamp and made more room for upcoming lines.
- Expanded selected comments and added scrollable threads and replies. **Submit ›** publishes immediately. Esc cancels.
- Connected Related to song-specific YouTube Music recommendations with session caching and a queue action.
- Separated the playing track from the queue selection. Added artists, known durations, Play next and Remove to the expanded rows.

### 2026-12-13 · Engineering review

- Reserved Ctrl+D and custom Remove bindings for Queue.
- Kept the newest seek position when a late playback failure or end arrives. The signed-in player waits for permission prompts to close before advancing.
- Stopped hidden Lyrics and Comments lookups in Help. Fixed dialog corners over wide characters, shortcut hints in text fields, playlist preview labels and focus on unloaded playlists.
- Reduced repeat work in Queue Filter and protected the playing entry during shuffle restoration.
- Improved graphics cleanup on interrupted writes and panics. Added an opt-in debug trace for offline demos.

### 2026-12-13 · Panel rendering

- Fixed rounded sidebar fills disappearing when opening Search and other popups. Dialogs and Queue now share the panel styling, with space reserved for titles and controls.

### 2026-12-13 · Lyrics, comments and controls

- Login now requests public comment access after a warning. Use `--read-only` for private notes.
- Added timed and plain YouTube Music lyrics to the signed-in player with catalog or private audio consent. Local files remain available.
- Replaced the overlapping Alt glyph with `Alt+`, added a spacebar symbol and kept the details shortcut in Help. The volume meter now shows five-point wheel steps.

### 2026-12-13 · Streaming providers

- Narrowed the post-1.0 plan to Spotify as the only alternative to YouTube Music. Setup will offer one streaming provider at a time.

### 2026-12-13 · Signed-in library

- Reopen Top Picks, Radio and Discovery from memory for the signed-in session. Click Refresh to update a list without interrupting playback.
- Show one Playlists row in the sidebar. Keep the header picker available outside the main playlist list and preserve both configurable shortcuts.
- Open playlists after the first batch. Keep scrolling, filtering and playing while more songs arrive. Control playback during catalog searches and press Esc to cancel an opening request.
- Prepare queued links one at a time during authorized playback and reuse recent stream links in memory. Start the decoder while the selected song resolves.
- Reuse the channel's saved playlists after sign-in. Refresh changed lists in the background and fetch full details for new entries. Use `login --no-cache` to skip storage or `vibes cache clear` to delete local metadata.
- Advance the private audio queue after each song. Prepare related songs near the end when automatic radio is enabled and repeat is off.

- Open Playlists directly after sign-in. Back returns to the selected playlist and filter.
- Preload up to 50 entries after the selection settles. Reuse opened playlists within the same session and identical YouTube Music searches for five minutes.

### 2026-12-13 · Player controls and assets

- The private player can resume a dropped audio transfer while buffered music keeps playing. If the link expires it can reopen the same track once at the last confirmed second. A new seek, pause or stop takes priority.
- Use W/S for rows and A/D for panes in the left-hand and classic layouts. Shift+A and Shift+D now seek five seconds. Alt+A opens the destination playlist picker. The Vim layout keeps its movement and playlist keys.
- Click the progress bar or drag its centered dot to preview the time and release to seek.
- Fixed the dot snapping back on long jumps in the private audio preview. Forward jumps wait for more audio and rewinding past the buffer reopens the stream. Paused songs stay paused.
- Cleared the default shortcuts for Search, Top Picks, Radio, Discovery, Comments and Write comment. Help shows any shortcuts you assign.
- Moved bundled theme definitions and presets to `assets/themes/` alongside `assets/fonts/`.

### 2026-12-13 · YouTube Music and public comments preview

- Added signed-in **Search**, song-based or public **Top Picks**, **Radio** and **Discovery** with a separate permission check for the optional anonymous catalog client. Filters still search the focused list locally.
- Added `vibes login --comments` for public thread excerpts and posting with channel and song review. This flag still works with the new login default. Live provider verification is pending.

### 2026-12-12 · Signed-in player

- Sign-in now returns to the main Vibes player. Owned playlists open in the main view with a filterable picker, a continuous scrollbar and local history. The player fetches additional batches automatically and supports keyboard and wheel scrolling.
- Restored the sidebar, Lyrics, Comments and Related in signed-in sessions. Load a local lyric file, write a private session note or explore mixes from opened playlists.
- Transport uses `< ▶ >` or `< ⏸ >`. Pick `--theme rose` for the warm shaded player. The Ghostty and Alacritty presets share its red charcoal base.
- Enter plays a song through the chosen playback mode. Press `i` for details. The private Linux preview shares the normal queue, transport and volume controls.

### 2026-12-12 · Phase 6 Linux review

- Added a minimal Linux build without libdbus. Desktop integration remains the default.
- Fixed a CLI panic on closed output pipes and made plain sign-in borders ASCII.
- Filtered hidden terminal control strings in metadata and rejected invalid mpv volume reports.
- Added [temporary installation, keyboard and container checks](docs/phase-6.md) and [measurements for both builds](docs/performance.md#results).

### 2026-12-12 · Theme collection and controls

- Shift+T previews [Rosé, Absinthe, Azur, Doré, Ambre and Cassis](docs/themes.md). Rosé is the default. `vibes setup` installs the matching Rune/Ghostty and Alacritty presets. Use `setup --check` for diagnostics alone.
- Updated the [configuration guide](docs/configuration.md) for previous theme names. Terminal following is an optional UI setting.
- The [left-hand layout](docs/keybindings.md) uses Shift+Q/E for previous and next, `v` to sort and Ctrl+C to confirm quitting. Help and hints follow TOML changes. Vim movement is opt-in.
- Added one retry with a fresh audio location for eligible temporary failures. Live recovery still needs verification.

### 2026-12-12 · Spotify experiment

- Added a [standalone example](docs/spotify.md) with a fictional library, search, simulated queue and device switching.
- Added optional read-only checks for Spotify sign-in, playlist access, a fixed catalog search and playback state. Real audio stays in Spotify. Live verification is pending.

### 2026-12-12 · Player maintenance before Phase 6

- Restore terminal settings before reporting a panic. Added opt-in aggregate timings for debug builds and a profiling build with source lines.
- Separated command handling, local playback, navigation and rendering. Reuse catalog results and pointer storage and limit sidebar formatting to visible rows.
- Moved decoder startup off the event loop. Hardened empty selections, Unicode editing, small screens and closed playback channels. The demo benchmark reports progress and reaps its child on interruption.

### 2026-12-12 · Desktop integration

- Added terminal media key handling, optional Linux desktop controls with `play --mpris` and local shell jobs with `play --background`.
- Fixed Linux desktop compilation and isolated terminal checks from the size of the launching terminal.

### 2026-12-12 · Music experience

- Moved Playlists immediately left of Browse. Added filterable pickers for session playlists and signed-in collections, including page changes in the latter.
- Added Recommendations, Discovery, finite radio, optional local lyrics and transliteration, session comments and related tracks to the demo and local player. Moved artwork to after 1.0.

### 2026-12-12 · Private playback experiment

- Added an opt-in Linux audio path for authorized media with separate account and playback processes. The default login retains external playback. See [requirements and limits](docs/authentication.md#private-audio-preview).

### 2026-12-12 · YouTube Music handoff

- Browse owned playlists with the existing Google sign-in. Press Space on a song to open it in YouTube Music and Esc to return to the same selection. Enter still shows details.
- Added Linux desktop link opening and media controls for a single matching track. Other environments show a manual link. The browser handles playback and its own queue. Linux builds now require pkg-config and libdbus development files.

### 2026-12-12 · Music only

- Kept playback audio-only. Deferred general YouTube search and Liked videos and removed both from `vibes login`. YouTube Music catalog search, including live recordings, and liked songs remain planned. Setup now explains why playlist entries have no sound.
- Press `/` on a playlist or entry list to find the next matching title on that page. Search text stays on your device. Enter on an entry opens its details.

### 2026-12-12 · Player spacing and lyrics

- Click `>` on the lyrics or queue divider to expand the track list. Click `<` on the right frame to bring back the same pane. Shift+C works in both keymaps.
- Added a one-cell margin around the player at 80×24 and larger. Turn it off with `padding = false` under `[ui]`. See [spacing examples](docs/themes.md#window-padding).
- Deferred AI implementation until the rest of Vibes is complete. Updated the project brief and its portable copy to revision 4.

### 2026-12-12 · Terminal logo and Phase 3 library preview

- Simplified the [player](docs/previews/logo-120.png) header to a single light `vibes` label and removed the `BROWSE` heading above the sidebar. Press `?` to see the [logo](assets/vibes.png) in [Help](docs/previews/logo-help-120.png). Plain mode and long bindings hide the art.
- Scroll over `VOL` or `MUTED` to adjust the level by five percentage points. The player shows the level while muted.
- In `vibes login` press `g l` after sign-in for Liked videos or `g p` for owned playlists. Search, details and Back preserve the selected row.
- Retry connection failures or unreadable pages with Enter. On expiry, Vibes clears the session and offers a new sign-in. Previous searches stay closed.

### 2026-12-12 · Phase 3 video details

- Show the uploader channel beside each YouTube search result and playlist entry when available. Press Enter to inspect a description excerpt and Esc to return to the same row. Both actions work locally.
- Keep videos with missing channel information in the list. Artist and album credits depend on what the uploader included.

### 2026-12-12 · Phase 3 video search preview

- Added read-only YouTube video search to `vibes login`. Press `/` to type, Enter to submit and Enter on a result to inspect its title and channel. Esc restores your previous selection. The owner confirmed video search on one account. CLI search still uses the demo.

### 2026-12-12 · Phase 3 sign-in preview

- Added [YouTube desktop sign-in](docs/authentication.md) with an offline file check, a temporary local link, Google consent, session-only access, optional owned playlist pages and a separate revocation confirmation. The owner confirmed sign-in and the expected playlists on one account. Demo and local playback remain independent.
- Added read-only browsing of playlist entries and paging in both directions. Returning restores the selected playlist without another request. The owner confirmed the expected song order on one account. Paging and return navigation have synthetic coverage.

### 2026-12-12 · Phase 3 provider review

- Added `vibes setup` with current shortcut hints, local playback checks and separate explanations for unavailable YouTube Music features. `doctor --json` shares the same reasons. CLI search labels demo results.
- Deferred additional streaming services until [after the 1.0 release](ROADMAP.md#music-services-in-scope).

### 2026-12-12 · Phase 2 local playback

- Included [First Light](examples/first-light.ogg) so the playback example works from a fresh checkout. The player now shows the cause of file errors before the retry shortcuts, including in compact terminals.
- Added `vibes play FILE…` for local Linux audio through an isolated mpv, with pause, seeking, volume, mute, next, previous and one automatic restart. `--silent` uses a null audio output. The default demo still works without mpv.
- Added remappable play next, queue moves, removal, repeat and shuffle. Undo protects the current occurrence. Removing it pauses playback.
- Added generated-media tests for independent sessions, seeking, process loss, cleanup and the two-size keyboard journey.

### 2026-12-12 · Editable shortcuts

- Added `vibes config init` to create a [commented TOML file](docs/configuration.md) with every shortcut in either preset. Existing files are preserved.
- Saving updates bindings and onscreen labels, including open menus. Invalid edits keep the previous settings. Use `--no-config` for built-in defaults.

### 2026-12-12 · Phase 1 controls

- Softened the Midnight colors and added a rounded frame, thin dividers and a subtle row highlight.
- Limited pointer input to navigation, lists, menus, previous, play/pause, next and **[+ Playlist]**. Shortcut hints are keyboard-only. Use `--no-mouse` for native selection.
- Show `⌃` for Ctrl and `⎇` for Alt. Open Actions with `⌃A` or `a`, or add tracks to a session playlist with `⌃L`.
- Added `--keymap classic` with `w` / `s` navigation, `q` filter, Ctrl+Q quit and compact key labels. Vim remains the default. See [controls](docs/keybindings.md).
- Added [input tests](tests/input.rs), [terminal checks](tools/check_input.py), four renders and [updated measurements](docs/performance.md#results).

### 2026-12-12 · Phase 1 offline prototype

- Built A · Columns in Rust with a compact one-pane mode, four themes, configurable shortcuts and a command palette.
- Added deterministic catalog pages, history, marked-track previews, queue undo, a simulated player, timed fixture lyrics and offline CLI diagnostics.
- Added keyboard, CLI, property and snapshot tests plus a [first Linux baseline](docs/performance.md#results). Real audio and provider integration remain pending.

### 2026-12-12 · Phase 0 review

- Adopted **Vibes** as the app name and `vibes` in planned CLI examples. Preserved the original snapshot and added the [updated portable brief](vibes.html).
- Recorded A · Columns as the current choice. Added a [visual comparison](docs/previews/index.html) with six album mockups and one shared lyrics view.
- Documented the [reference playback path](docs/feasibility.md#reference-playback) and remaining authorization and credential constraints. No live integration or application code.

### 2026-12-11 · Phase 0

- Added research, design alternatives, proposed decisions, delivery constraints, security review and verification plans.
- Identified unresolved YouTube Music access and native packaging requirements.
- No implementation or release artifacts.
