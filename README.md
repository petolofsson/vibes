[![Watch the Vibes trailer on YouTube. The player shows Dance Again by KITE, a playlist and a comment thread.](https://i.ytimg.com/vi/TSv_tZEnVyo/maxresdefault.jpg)](https://www.youtube.com/watch?v=TSv_tZEnVyo)

**[▶ Watch the Vibes trailer on YouTube](https://www.youtube.com/watch?v=TSv_tZEnVyo)**

<img align="right" width="104" src="assets/vibes.png" alt="Vibes logo with ten rose equalizer bars">

# Vibes

**A terminal music player for Linux.**

Sometimes you want to put on a record and get back to work. Sometimes a line catches your ear, you open the lyrics, and twenty minutes later you’re making a playlist.

Leave Vibes playing in a narrow pane. Pull it wider to follow the lyrics, read the comments or find another song by the same artist. Queue that song next and let this one finish.

[Get started](#try-it) · [YouTube Music](#try-the-signed-in-player) · [Local files](#play-local-files-on-linux) · [Commands](#control-the-running-player) · [Controls](docs/keybindings.md)

## A song comes to mind

With the YouTube Music preview open and catalog search enabled, type this in another terminal.

```sh
vibes play "Teardrop"
```

The first match plays, then your queue picks up where you left off. Want to keep the song? `vibes add` opens the playlist picker. Turn the volume down to 70% with `vibes volume 70`, or scroll over the volume bar in the player.

## Make it yours

**Terminal theme** uses the colors you already picked for your terminal. Open **F10 → Settings → Theme** and click or press Enter to cycle through [six built-in themes](docs/themes.md) and back to **Terminal theme**. Try `vibes --theme rose` for the look in the trailer. Both editions of [Vibes Mono 1.02](assets/fonts/README.md) are optional.

Press `e` during in-app playback to switch between Spectrum, Echo, Tide and off. The trailer also shows Vibes Mode, where letters scramble and colors shift with the beat. Vibes Mode is unbound by default.

## Try it

**Linux x86-64** · [Download the preview and checksum](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1) or install it with Homebrew. Both options include the player and optional Vibes Mono fonts. You need glibc 2.35+ and the system D-Bus library (`libdbus-1-3` on Debian or Ubuntu). [macOS playback](docs/platforms.md#macos-today--2026-12-24) is unavailable.

This guide covers the development build. Homebrew and the download still ship Preview 1. See [unreleased changes](CHANGELOG.md#unreleased) for the new controls and fixes. Allow at least 40 columns by 20 rows for the full sign-in and player interface.

For [local files](#play-local-files-on-linux) and in-app streaming, Vibes needs system mpv 0.42+ at `/usr/bin/mpv`. The [YouTube Music preview](#try-the-signed-in-player) also requires your own Google Desktop OAuth client, permission and yt-dlp. The public build ships without credentials. [Spotify](#try-the-separate-spotify-experiment) runs in a separate test build.

### Homebrew on Linux

```sh
brew tap petolofsson/vibes https://github.com/petolofsson/vibes.git
brew install petolofsson/vibes/vibes
vibes setup
```

### Manual download

Save `vibes-linux-x86_64.tar.gz` and `SHA256SUMS` from the [release](https://github.com/petolofsson/vibes/releases/tag/v0.1.0-preview.1) in the same folder. Run these commands there to verify the download before unpacking it.

```sh
sha256sum --check SHA256SUMS &&
mkdir -p "$HOME/.local/opt" &&
tar -xzf vibes-linux-x86_64.tar.gz -C "$HOME/.local/opt" &&
"$HOME/.local/opt/vibes-linux-x86_64/vibes" setup
```

Keep the extracted folder in place. [Setup](#install-the-command) links the executable into `~/.local/bin` when needed.

### Build from source

To build the silent demo, use Rust 1.96 and a C toolchain.

```sh
git clone https://github.com/petolofsson/vibes.git
cd vibes
cargo run --locked --release --no-default-features -- --demo
```

For the desktop build with media controls and automatic browser opening, install `pkg-config` and `libdbus-1-dev` on Debian or Ubuntu, or `pkgconf` and `dbus` on Arch. Then run the following.

```sh
cargo build --locked --release --bin vibes
./target/release/vibes setup
```

Both builds produce `target/release/vibes`. Check [Linux compatibility](docs/phase-6.md#linux-images) before copying it to another system. The desktop build needs the libdbus runtime even for the demo.

### Install the command

The setup command installs [matching terminal presets](docs/themes.md#install-terminal-themes) and opens the source chooser. Run it once after installation. If this build is already on `PATH`, setup uses it. Otherwise it links `~/.local/bin/vibes` to the executable you ran. Keep that executable in place. Rebuilding at the same path updates the command automatically.

Setup preserves existing files and links. If your shell cannot find a command linked by setup, put `~/.local/bin` first on `PATH`. In Fish, run `fish_add_path ~/.local/bin`. Verify with `vibes --version` from another directory. Use `vibes setup --check` to inspect the installation without changing it.

### Choose your music source

Run `vibes --demo` for a silent tour. Press `?` for shortcuts and `/` in Help to find a key.

Run `vibes` to return to the last source you used. Run `vibes setup` to choose another. Move with the arrows and press Enter, or click a row. Esc exits setup. The [source preference](docs/configuration.md#music-source) changes once the player opens. Use `--no-config` to skip it for one session.

| Command | What opens |
|---|---|
| `vibes --youtube` | YouTube sign-in, equivalent to `vibes login`. Play inside Vibes on Linux after confirming permission. |
| `vibes play --library <file>` | Import a local song on Linux. Use `vibes play --library` to reopen the paused queue. |
| `vibes --demo` | Silent offline demo with original tracks and a simulated clock. No account, audio device, mpv or API keys needed. |
| `vibes --spotify` | Spotify in the [separate test build](#try-the-separate-spotify-experiment). The standard build explains where to run it. |

### Control the running player

On Linux, only one full player can run in the same private `XDG_RUNTIME_DIR`. A second launch exits with “A player is already running.” This also covers local background playback. Explicit `--demo` and `play --silent` checks can run separately.

Use a second terminal under the same account and runtime directory for these commands. They control the in-app YouTube Music player. After an upgrade, quit any older players and launch the new build once.

| Command | What it does |
|---|---|
| `vibes now` | Show the song, artist, playback state and progress. |
| `vibes play` / `vibes pause` | Resume or pause. Repeating the command keeps that state. |
| `vibes next` / `vibes prev` | Skip forward or back one song. |
| `vibes volume 70` | Set the exact percentage from 0 to 100 and clear manual mute. Zero is silent. The wheel and keys move to the next step in either direction. |
| `vibes queue` | List upcoming songs in playback order. |
| `vibes play "Teardrop"` | Play the first available song from YouTube Music search, then continue the existing queue. |
| `vibes add` | Open the playlist picker for the playing or paused song. Choose a destination and confirm in the player. |

For a title search, review catalog access in **Search** first. Quote a title with spaces. Existing files, paths such as `vibes play ./song.flac` and local playback options stay local. Use `./` to make a local filename unambiguous. For scripts, try `vibes now --json`. The older `now-playing` spelling also works.

### Music and playlists

- Open **Playlists** in the main view from Browse or the header. Use `/` to filter. While typing, move with the arrows or click a match. Press Enter to open the selection.
- In the demo and local player, select **Top Picks**, **Radio** or **Discovery** in Browse. Results use the current catalog. Press Enter to play a song. Radio starts with the selected track and marks the mix for a queue action.
- Click **Comments** and then **+ Comment** to write a private note. Click **Related** for recommendations. Notes last until exit. To keep local playlists, use [library mode](#keep-a-local-library). Public comments are available in the signed-in player.
- From a source checkout, try `vibes play --lyrics examples/first-light.lrc examples/first-light.ogg`. The instrumental clip has timed cues. Click Lyrics, scroll with Up and Down and press Enter to seek. Assign the [optional transliteration shortcut](docs/keybindings.md#custom-shortcuts) to switch to a matching `--transliteration` sheet when supplied. Plain UTF-8 `.txt` lyrics also work.
- With `vibes play --album` followed by several local files, finishing the queue starts one short radio mix drawn from those files. Disable it in [configuration](docs/configuration.md). No catalog requests, downloads or indefinite repeat.

### Check what works

`vibes setup` installs the command and terminal presets offline and reports the local mpv check, your current shortcuts and unavailable YouTube Music features. For [read-only checks](docs/troubleshooting.md#service-availability), run `vibes setup --check --json`. The standalone `vibes search` command uses demo data.

If the player exits unexpectedly, [check the private crash and error log](docs/troubleshooting.md#unexpected-exits). It stays on this device. [Logging settings](docs/configuration.md#player-log) let you limit it to errors or switch it off.

### Try the separate Spotify experiment

For the [private Spotify test](INSTALL_SPOTIFY_STREAM.md), run `cargo run --locked --example spotify_stream -- --spotify`. Sign in with Premium, close the sign-in tab and choose a Spotify app or speaker. Control it from the terminal. Add `--browser-player` only for browser audio. The [older tester ZIP](docs/phase-6.md#spotify-terminal-player) only supports browser audio.

For an offline simulation or a read-only account check, use the [separate checker](docs/spotify.md#try-it-without-an-account). The standard Vibes executable has no Spotify dependency.

### Try the signed-in player

Vibes uses English and requests English headings from YouTube Music, even when your browser prefers another language. This leaves your region and account settings alone. Song and playlist titles, lyrics and comments appear as supplied.

This preview is for developers testing a Google Cloud project. Follow the [registration guide](docs/authentication.md) once. Each listener signs in with their own Google account. Run `vibes login --check` to check the private Google sign-in file offline. Review the permissions on the sign-in screen. Press **?** for details or **Enter** to agree. On a local Linux desktop, Vibes asks your default browser to open Google sign-in. If the browser stays closed, use the one-time link that appears. Finish within two minutes. Once Google approves access, Vibes opens your playlists in the main player. Esc cancels sign-in.

In-app playback [preloads Info](docs/authentication.md#youtube-music-catalog) even with the pane closed. Lyrics stay anonymous. Related and automatic radio use your Music account when you supply `--music-home <FILE>`. Loading public comments sends the playing song ID to YouTube under your account and uses API quota. Earlier remembered in-app sign-ins need a fresh agreement.

Login requests [public comment access](docs/authentication.md#public-comments) by default. Review the broader Google permission before accepting. Add `--read-only` for private session notes instead. **Submit › publishes immediately** under the displayed YouTube channel. Esc cancels a draft.

- `vibes --youtube` and `vibes login` play inside Vibes on Linux with mpv and yt-dlp. Use this [private preview](docs/authentication.md#private-audio-preview) only with permission for this access method and media. The existing `--authorized-audio` option still works.
- For browser playback only, use `vibes --youtube --browser-player`. The browser uses its own account and queue. Playback errors never open the browser automatically.

To [stay signed in](docs/authentication.md#remember-a-sign-in) for up to seven days, click **Remember me** or press **Space** before agreeing. After a successful YouTube sign-in, run `vibes` to return. When YouTube is the last source, Vibes validates the saved grant before showing sign-in. If it is valid and your permissions and settings match, you go straight to Playlists. Linux uses Secret Service through `/usr/bin/secret-tool`. The macOS Keychain path awaits native testing. Remembered sessions renew during use after a channel check. Previously remembered sign-ins using the default grant need a new agreement for playlist edits, including browser playback. Ordinary sessions last up to one hour. Run `vibes logout` to forget the saved grant locally.

For [signed-in Music Browse](docs/authentication.md#personalized-music-home), the private preview accepts `--music-home <FILE>` with your own existing ytmusicapi browser session. This requires provider permission and carries an unknown risk of account suspension. Supplying the file personalizes Browse, Related and automatic radio for that launch, including after a remembered sign-in. Related and radio can send song IDs in the background. Omit the option for public Browse. **For You** replaces Home after the file check. The status line confirms successful channel verification. The remembered Google sign-in alone keeps Browse public.

Sign-in opens **Playlists** with the lists owned by your channel. Return to this list with **Playlists** in the header or Browse. Click **↻** on **Your playlists** to reload the collection. Click **↻** inside a playlist to refetch its songs without changing playback. Highlight an uncached playlist for 450 ms and Vibes can preload the first 50 entries. Enter reuses that request. You can play and filter the first songs while the rest arrive in the same scrollable list. Esc cancels an opening request.

After a fresh channel check, Vibes restores your [saved playlists](docs/authentication.md#playlist-cache) and the songs in lists you opened. It checks for changes in the background. Playlist snapshots last up to seven days. Public Home, Explore and Charts sections can be reused across sessions for up to 24 hours. Use `vibes login --no-cache` to skip it or `vibes cache clear` to delete it locally. Credentials stay separate. [Audio caching](docs/authentication.md#optional-audio-cache) is off by default. Identical [music searches](docs/navigation.md#youtube-preview) reuse results for five minutes in the current session.

Open **F10 → Settings** in the authorized player to save the queue or record up to 200 plays on this device. Both options start off and expire with the playlist cache. Restored playback starts paused. **F10 → Liked Songs** requires signed-in Music Browse. See [streaming library](docs/authentication.md#streaming-library) for details.

In-app playback starts as soon as the decoder is ready. The rest of the song loads into memory in the background, even while paused. If the connection drops, playback can continue as far as the buffer allows. Once the current song is fully buffered, Vibes plays it from RAM and preloads about 15 seconds per queued song, next song first. Intros share an 8 MiB limit. A skip can reuse an intro even while it loads. Changing the queue discards the intros. Songs that need a fresh link can take longer to start. See [playback diagnostics](docs/troubleshooting.md#reading-signed-in-player-errors) to check where a delay occurs.

The private player reuses yt-dlp across songs. It can use the audio from a combined stream with video disabled. If a song is unavailable before playback, Vibes can skip up to four in a row. Select a skipped song in Queue to retry. If playback stops after a denied link, press Space to retry at the saved position. A rate limit stops playback. Wait before retrying.

With repeat off and the [catalog helper](docs/authentication.md#youtube-music-catalog) installed, Vibes prepares related songs as the queue runs low. Set `album_radio = false` under `[ui]` to stop at the last song.

1. Select a playlist and press **Enter** to see its songs in the main view. Scroll with the wheel or arrow keys, or click the scrollbar. Use `/` to filter the focused list locally.
2. Select a song and press **Enter** to play. The optional `artist` shortcut shows the uploader and description. Mixed playlists may include non-music entries.
3. For in-app playback, **Space** pauses or resumes, `⇧Q` and `⇧E` move through the queue, and each wheel notch over volume moves one of 30 steps (about 2 dB). At 0% the player is silent. Press `e` to cycle the playbar background through Spectrum, Echo, Tide and off. Click the progress line or drag the dot and release to jump. Long jumps can take a moment while audio loads. With external playback, Linux desktop controls require a matching browser player. Open the link manually if prompted.
4. Open Browse with the left arrow on the frame or press `a` from the main list. Expand **Home**, **Explore** or **Charts**. By default the sections come from the public YouTube Music catalog and can vary by region and date. Choose a section to see its results, then open a collection or select a song. Click **↻** at the right of the main view header to refresh the open section or collection.
5. Press **Ctrl+Space** or choose **Search** in Browse or the header to open the search popup. Press Enter to search YouTube Music, including live recordings. Esc cancels. **Top Picks** uses a song or the current Home feed. **Radio** needs a song. **Discovery** looks for trending songs or new releases. These three views reopen from memory until you sign out or the session expires. Click **↻** for new results. These [private catalog previews](docs/authentication.md#youtube-music-catalog) require provider permission and ytmusicapi 1.12.4. Choose a result to play.
6. Click the right edge arrow to hide or restore the last tab. For in-app playback, select **Queue** in Info or press `z`. **Lyrics** uses the [catalog helper](docs/authentication.md#youtube-music-catalog) for timed or plain lyrics with permission. You can also load a local `.lrc` or `.txt` file. **Related** gets recommendations for the current song with catalog permission. Double-click a song or press Enter to play it now. Choose **+ Queue** to add it to the end of the queue. In **Queue**, select another track to move it next or remove it. In **Comments**, press Enter to read a public thread and its replies unless you used `--read-only`.
7. Use **Esc** to return to the previous selection and Ctrl+C then Enter to end the session. In-app audio stops on exit. External playback can continue.

Press Ctrl+A to save the playing song to a YouTube Music playlist you own. Tab switches to the main list selection. Choose the playlist, check the channel and song, then confirm **Save**. Use `vibes --youtube --read-only` to disable edits.

On Linux, run `vibes add` in another terminal for the playing or paused song. It opens the [playlist picker](docs/navigation.md#add-to-a-playlist) in the running in-app player. Confirm there to save.

Use `vibes login` with **Remember me** unchecked for a one-time session. For an explicit login with saved access, add `--remember` and use the same playback and permission options. For remapped controls and more options see [keybindings](docs/keybindings.md#youtube-sign-in-and-playlist-browsing).

### Play local files on Linux

With a trusted system mpv 0.42+ at `/usr/bin/mpv`, give Vibes the path to a song on your computer. Replace `song.flac` with your filename.

```sh
vibes play "$HOME/Music/song.flac"
```

Playback starts immediately. You can pass several files at once. Quote each path that contains spaces. The list shows the files you supplied. The queue starts in that order. Press Space to pause or resume, `⇧A` or `⇧D` to seek five seconds, `⇧Q` or `⇧E` for previous or next, `+` or `-` for volume, and `m` to mute. Use `z` to edit the [queue](docs/keybindings.md#queue-editing), `c` to find the playing entry, and Ctrl+C then Enter to quit.

- Supply up to 400 regular WAV, FLAC, MP3 or Ogg audio files. Use direct paths without symlinks or `..`. Names are visible on screen, in your command line and potentially in shell history. Keep URLs, tokens and credentials out of these arguments.
- Each session starts its own mpv with private controls. Existing mpv sessions stay independent. The normal output uses PipeWire or PulseAudio. Add `play --silent` before the paths to decode without opening an audio device.
- This is a [Linux development build](docs/platforms.md) using procfs. Vibes reads only the files you supply. Ordinary playback leaves the collection and queue unsaved. The search and playlist examples below use the demo catalog. See [playback diagnostics](docs/troubleshooting.md#local-playback) for recovery.

### Keep a local library

Import files once and reopen the saved queue later with no filenames.

```sh
vibes play --library "$HOME/Music/song.flac"
vibes play --library
```

Both commands open **paused**. Press Space to play. Select a song and press **F10** for sorting, likes, favourites, ratings and playlists. Choose **Settings** for playback controls and optional listening history. History starts off. The [local library guide](docs/local-library.md) covers storage, recovery and playback options for each source.

### Linux desktop and background playback

For a local queue, add `--mpris` to let your desktop control playback. Apps on your session bus can see timing, volume and state and can stop the player. The interface omits titles, paths and account information. Use it only on a trusted local graphical desktop. [Private bus tests](docs/acceptance.md#phase-5-verification) passed. Hardware keys and desktop routing still need testing.

Choose one of these commands and substitute your own file.

```sh
vibes play --mpris "$HOME/Music/song.flac"
vibes play --background --mpris "$HOME/Music/song.flac" &
```

`--background` skips the terminal interface. The shell's `&` frees your prompt. Omit `--mpris` for playback without desktop controls. The job ends after the queue, on failure, or on Stop, Quit or a termination signal. There is no permanent service or reattachment. Background mode accepts local files only. It excludes demo fixtures, lyric sheets and sign-in. See [desktop troubleshooting](docs/troubleshooting.md#desktop-controls).

### Left-hand controls

- Move up and down with `w` and `s` or the arrows. Use `a` and `d` to move through Browse, the main list and Info. A collapsed sidebar opens while you’re in it and closes when you leave. Enter selects or plays the highlighted song. Space controls playback. Click the progress bar or drag the dot and release to seek. Press `?` for Help. `⌃` means Ctrl and `⇧` means Shift. Space appears as `␣` or the Nerd Font spacebar icon. Plain mode spells out Space.
- Filter the focused list with `/`. Click a match or use the arrows while you type. Playing, queueing or adding the selection to a playlist clears the main filter and keeps the match selected. Clear the query manually to return to the original row. Esc dismisses the active layer or returns to the parent list. Backspace deletes text.
- Press `v` to toggle title sorting.
- Click **Shuffle** or **Repeat** in the in-app player when space allows. Ctrl+X toggles shuffle and Ctrl+U cycles repeat off, all and one.
- Press `Shift+S` or click **Share** to [copy the playing or paused song’s YouTube Music link](docs/navigation.md#share-a-song). For another song, highlight it and choose **F10 → Share**.
- To [remove a song](docs/navigation.md#remove-from-a-playlist) from your own YouTube Music playlist, select it, press `F10` and choose **Remove from playlist**. Check the entry and click **Remove** or press `Ctrl+D`. Other copies and the queue stay intact.
- Press `Ctrl+A` to open the [playlist picker](docs/navigation.md#add-to-a-playlist). It starts with the playing song or, when idle, the main list selection. Press Tab to switch to the highlighted or marked songs when they differ. In YouTube Music, Enter opens a review before saving. Esc cancels. Ctrl-click songs to toggle marks. Shift-click to select a range or [assign a range shortcut](docs/keybindings.md#custom-shortcuts).
- Press `z` to focus Queue and press it again to return. From the song list, `⌃N` adds to the end and `⌃Q` adds right after the current song. Both act immediately. Reorder with `Alt+W` and `Alt+S` or drag a queue row onto another. Press `u` to undo while safe. When filtering marked songs, click the footer button to switch between all marks and matches only.
- From the list, press Tab to focus Info or Shift+Tab for Browse. Left and Right switch Info tabs. Esc returns to the list. Click an inward arrow to pin that sidebar open. Click its outward arrow to hide it. Both choices survive a restart.
- Press `⌃C` and Enter to quit or Esc to keep playing.

Run `vibes --keymap vim` for [right-hand Vim movement](docs/keybindings.md#vim-keymap).

**The minimum terminal size is 40 columns by 20 rows.** During sign-in, scroll the permissions with the arrow keys or mouse wheel. Press `?` for details and Esc to return. Smaller windows can still show the player.

Below 74 columns pinned Info moves under the list automatically. It returns to the right at 78 columns if the window has at least 24 rows. Below 24 rows both inline sidebars collapse. Press `d` to focus Info or `a` to open Browse to the left of the tracks. At 30–39 columns, Info uses shorter tabs. At 20–29 columns, the track list and playback controls fill the window. Widen to 30 columns to return to the previous pane. Outside Minimal the player leaves one blank cell on each side from 24 rows. Set `padding = false` in `[ui]` to use the full grid or [set the gap in your terminal](docs/themes.md#window-padding).

For ASCII controls add `--plain`. Set `NO_COLOR=1` for monochrome. See [settings](docs/configuration.md) and [diagnostics](docs/troubleshooting.md).

```sh
vibes --json doctor
vibes --json search night
vibes config check
```

### Change your shortcuts

Run this once to create a commented TOML file listing every action. The command prints the path and preserves any existing file.

```sh
vibes config init
```

Open the file in a text editor. On Linux the usual location is `~/.config/vibes/config.toml`. Under `[keys]`, remove the leading `#` from the actions you want to change and edit their values.

```toml
[keys]
help = ["Ctrl+E", "?"]
add_to_playlist = "Alt+Y"
```

Start `vibes`. Save further changes while it runs. The shortcut bar and Help update together, including during signed-in playback. Here both `⌃E` and `?` open Help. A conflict keeps your last working bindings active. See the [complete example](examples/shortcuts.toml) and [file locations and recovery](docs/configuration.md).

[Documentation index](docs/README.md) · [Next-session handoff](handoff.md)

[ROADMAP.md](ROADMAP.md) records decisions, evidence and next actions. [AGENTS.md](AGENTS.md) governs session handoff. [BRIEF.md](BRIEF.md) is the authoritative specification. [vibes.html](vibes.html) is the current portable brief. [Cadence.html](Cadence.html) preserves the original revision.

[Resize guide](vibes-resizing.md#current-player) · [Interactive preview](docs/previews/resizing/index.html#B) · [Earlier layout comparison](docs/previews/index.html)

## Design package

| Topic | Documents |
|---|---|
| Product and scope | [Requirements and names](docs/product.md) · [Workflow gaps](docs/reference-gaps.md) · [Risks](docs/risks.md) |
| Terminal experience | [Layouts](docs/wireframes.md) · [Navigation](docs/navigation.md) · [Keys](docs/keybindings.md) · [Themes](docs/themes.md) |
| Engineering | [Diagrams, modules and CLI](docs/architecture.md) · [Refactoring and checks](docs/refactoring.md) · [Configuration](docs/configuration.md) · [Deferred AI design](docs/assistant.md) |
| Trust | [Security](SECURITY.md) · [Threat model](docs/threat-model.md) · [Authentication](docs/authentication.md) · [Feasibility](docs/feasibility.md) |
| Delivery | [Platforms and packages](docs/platforms.md) · [Dependencies and licenses](docs/dependencies.md) · [Troubleshooting](docs/troubleshooting.md) |
| Verification | [UI design principles](docs/design-principles.md) · [Acceptance tests](docs/acceptance.md) · [Benchmarks](docs/performance.md) · [Contributing](CONTRIBUTING.md) · [Changes](CHANGELOG.md) |

Decision records cover [session ownership](docs/decisions/0001-session.md), [audio isolation](docs/decisions/0002-audio.md), [provider boundaries](docs/decisions/0003-providers.md) and [layout](docs/decisions/0004-layout.md).
