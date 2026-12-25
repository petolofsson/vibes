# Vibes — Project brief

Revision 104 · Development

- [01 Start here](#start)
- [02 Platform support](#platforms)
- [03 Navigation & design](#navigation)
- [04 Playback & library](#playback)
- [05 Architecture & CLI](#architecture)
- [06 AI assistant](#ai)
- [07 Resource budgets](#performance)
- [08 Security & recovery](#security)
- [09 Roadmap](#roadmap)
- [10 Verification & handoff](#verification)

<a id="start"></a>

## 01 Start here


Build **Vibes**, an independent YouTube Music terminal client for macOS, Ubuntu, Debian and Arch Linux. Make it fast on modest hardware, predictable by keyboard and useful with AI completely disabled.

### First Codex session

Read this whole brief. Start in an empty repository. Study the public [ytm-player documentation](https://github.com/peternaame-boop/ytm-player) and its [keybindings](https://github.com/peternaame-boop/ytm-player/blob/master/docs/keybindings.md) for user workflows. Do not fork, import history, translate existing code or reuse source, assets or branding. Document third-party licenses.

**Do Phase 0 only.** Deliver the research and design package described in Roadmap. Stop for my choice of visual direction and architecture before implementing. Identify unsupported capabilities and open decisions. Never report planned features or performance targets as verified results.

### Returning Codex sessions

Read AGENTS.md, this brief, ROADMAP.md and the relevant decision records. Check the working tree and preserve existing changes. After approval, complete the next agreed milestone end to end. Run the checks, inspect rendered screens, fix regressions and update the roadmap. Record changed files, evidence, remaining risks and the next concrete task. Keep secrets out of the handoff.


<a id="platforms"></a>

## 02 Platform support


Treat all four systems as release targets. The matrix below is proposed coverage. Confirm exact minimum OS versions, CPU architectures and tool versions in Phase 0. Windows is outside the initial scope.

| Target | Installation path | Native checks |
|---|---|---|
| macOS | Homebrew formula and signed release archive | Apple Silicon and Intel builds, Keychain, Core Audio, Now Playing |
| Ubuntu | Installable .deb and apt dependencies | Supported LTS releases, clean install, upgrade and removal |
| Debian | .deb built against a compatible baseline | Current stable, minimum glibc, older packaged dependencies |
| Arch Linux | Reviewed PKGBUILD and pacman package | Clean chroot build, rolling updates, runtime dependencies |

- Start Linux testing on x86_64. Evaluate ARM64 on Debian and Ubuntu separately. Verify native playback on real hosts before claiming support. Containers cover package and CLI checks only.
- On Linux use XDG paths, Secret Service where available, MPRIS over the session bus and mpv audio through PipeWire or PulseAudio. Keep basic playback independent of desktop services. Handle missing keyrings with an explicit session-only option.
- On macOS use native support and cache directories. Discover dependencies on both Homebrew architectures without assuming a fixed prefix. Verify signing and notarization requirements.
- Test ordinary terminals, SSH and tmux. Provide text-only rendering and standard keys without patched fonts. Explain where audio plays over SSH.
- Ship a dependency guide and a redacted `vibes doctor` report. Check mpv, yt-dlp, required JavaScript runtime if applicable, database, terminal, keyring and audio availability. Network probes require opt-in. Never silently install tools.
- Publish a compatibility table with tested versions, architecture, build, install, login, playback and media key status. Mark untested cases explicitly. Get approval before external publication.


<a id="navigation"></a>

## 03 Navigation & design


**Acceptance journey.** Filter the library for an album, open it, queue two songs, inspect lyrics and return to the exact library row with the original filter and scroll position. Playback continues throughout. Repeat at 80×24 using only conventional keys.

### Layout

Use one component for each of the five player regions. The top menu, left sidebar (Browse), main view, right sidebar (Info) and playbar each render from the current application state. Clicks and keyboard actions update the data, focus and selection in these components. Resizing changes the available space and sidebar visibility. Keep one implementation of each region across providers, pages and terminal sizes.

Keep a compact header with clickable breadcrumbs, a rounded frame and fine dividers. Clicking the parent returns to it. Clicking the current title focuses the main list. Start with the main list in focus. Highlight one row in the active pane. Use a bold title and a single background band for selection in the built-in themes. Keep a text cursor in plain, monochrome and terminal palette modes. Give the current song its own play or pause icon, including when it is selected. Keep the current lyric distinct from keyboard focus. Show YOUTUBE in red in the header. Reserve green for SPOTIFY when that integration returns. Keep Playlists and Search visible in the signed-in header. Use edge arrows for Browse and Info. Use color alone for active header controls in color terminals. Put Queue alongside Lyrics, Comments and Related in Info when Vibes manages playback. Give all tabs the same collapse control. Restore the last tab and queue selection when reopening Info. In follow mode, keep up to three past lyric lines above the active lyric. Wrap the active lyric and highlight it and its timestamp in gold in Rosé and the marked color in Terminal theme. Expand the selected comment and open its scrollable thread on demand. With catalog permission, group song-specific recommendations by matching artist and similar songs. In Related, double-click or press Enter to play a song immediately. Use + Queue to append it without interrupting playback. Show known durations and keep the playing queue entry distinct from the selection.

Open Browse when focus moves left from the main list and Info when it moves right. Stop at the outer edge of either sidebar. An extra step leaves focus, selection and the return pane unchanged. Close a temporary sidebar when focus leaves it. Only an arrow click changes a pin. Clicking the inward arrow during a temporary visit pins that pane in place. Center a clickable arrow on each edge. In the stacked layout place the Info arrow on the tab row. Use `>` on the left and `<` on the right to open and pin each sidebar independently. Reverse the arrow to collapse it. Remember pins between sessions. Restore each pane’s selection and scroll position when returning to it.

Support every workflow from 40 columns by 20 rows. Keep actions reachable with wrapping and keyboard or mouse paging. Preserve smaller layouts wherever practical. At 120×35 allow Info alongside results. When both sidebars are open, collapse Browse on the left first as the window narrows. Keep Info on the right beside the list while it fits. When the window widens, restore Info before Browse according to the saved pins. Use Full from 114 columns, Reduced from 74, Compact from 60 and Minimal from 20. When growing, add four columns before returning to Compact, Reduced or Full. Below 24 rows or in Compact and Minimal, collapse both pinned sidebars. During a visit, show Browse temporarily to the left of the list. Keep the tracks and playbar visible. Stack focused Info below the list. At 30–39 columns use short Info tabs and simplified playback. At 20–29 columns show track titles and essential playback controls. Hide Browse and Info, then restore the previous pane focus at 30 columns. Preserve the selection when the listening view drops below 20×10. Allow dragging the Browse divider to 16–32 columns and Info to 39–47. Reserve at least 30 columns for the list when space permits. At 30–48 columns a Browse visit uses 16 columns and leaves 11–29 for the list. Hide track durations at those widths to make room for titles. Remember widths for the session and reset a side on a double-click on its divider away from the arrow. Use the minimal layout for focused listening. Keep Browse collapsed on entry. In Compact and Minimal at 30 columns or wider, move pinned Info below the list automatically without moving focus. Hide it while visiting Browse. Show unpinned Info only while focused. Losing height alone does not open Info below the list. When Info is visible, stack the main list above Info and keep the compact playbar below both. Align the three rounded frames and set the tabs into the top border of Info. Keep padding inside Info and the playbar while space permits. Split the available rows roughly evenly. Center the active lyric in Info during follow mode. In Comments preserve the selected comment and reading position as text wraps. At 80×24 give Info priority when both sides are pinned. The signed-in player can still show Browse beside the list when Info is closed. Preserve pins when resizing. At smaller sizes prioritize the active action, playback and a safe exit. Outside Minimal, leave a one-cell margin on all four sides from 24 rows and let users turn it off for terminal padding.

Keep the in-app playbar visible in its own rounded frame. Keep each sidebar and the playbar filled up to its rounded outline. Keep the outer corners clear. Use text borders and cell shading where fractional fills are unavailable. Give the timeline and controls the same horizontal padding. Leave the controls and volume unboxed. Show elapsed time and remaining time at opposite ends of the progress line. Align Previous with elapsed time on the left. On the right, leave three cells between the volume percentage and the Repeat and Shuffle buttons. Highlight active icons without extra dots. Show the current mode and shortcut on hover. When space runs short, hide both buttons together and keep their shortcuts and state. Keep green Play and red Pause in the same position. Center the song title with the artist or channel when available. Use ten evenly spaced volume blocks. Dim inactive blocks and show them as outlines in monochrome. Each wheel notch or volume keypress moves one step. Group duplicate wheel reports over volume and respond immediately to direction changes. Smooth changes between audible levels. Show three steps per tick and the exact selected percentage. Accept every integer percentage from the CLI and interpolate gain in dB between keyboard steps. Space steps 1 through 30 evenly from −60 dB to 0 dB. Force zero gain at step 0. Keep manual mute independent of the selected level. At 80×24 and larger, leave a blank row above the timeline, another between the timeline and controls and one below the controls. Take the space from the scrollable list. Keep contextual shortcut hints separate. Place the configured play/pause shortcut immediately after navigation in the in-app player. Keep the label unchanged while playing or paused. Show select for Enter in Browse, the main list and Queue. Keep the Playlists shortcut in Help and omit it from the playbar. Switching between playing and paused must leave the track text, its truncation point, the controls, the volume and neighboring shortcut hints in place.

During in-app playback, cycle the full playbar background through Spectrum, Echo, Tide and off. Use the existing rows for the meter and keep the song, timeline and controls readable. Keep the volume controls and percentage in place where shown. Follow the [approved effects design](ROADMAP.md#phase-61--audio-meter-and-feature-freeze--2026-12-23). Start with the audio meter off on first use. Remember the last selection, including off, across in-app players. Keep the separate full-screen effect session-only. Fade its colors and letter changes in and out on toggle. Drive the motion with rhythmic changes in the song. Use only the existing decoder, preserve audio output and stop animation on pause. Keep the ordinary view when levels are unavailable.

Default to Terminal theme. Offer it first in the picker and Settings cycle, followed by Vibes Rosé, Vibes Absinthe, Vibes Azur, Vibes Doré, Vibes Ambre and Vibes Cassis. Install matching user presets for Rune, Ghostty and Alacritty during setup. Preserve existing files and active terminal settings. Honor existing named themes and legacy terminal following. Keep Vibes Mode unbound by default. Distinguish focused pane, selected row and playing track with shape or text as well as color. Use restrained separators, semantic TOML themes, high contrast, NO_COLOR, basic colors and Unicode width handling. Make artwork, Nerd Fonts, animations and mouse input optional. Provide loading, empty, retry and offline states.

Use shared theme colors for hover and press feedback on existing mouse targets, including sign-in. Use the same bounds for drawing, hit testing and feedback. Include button padding, match paired button sizes and keep row separators outside the target. Preserve geometry and a separate keyboard focus marker in every state. Keep keyboard focus, selection and playback independent of hover. Pointer movement redraws only when the target or its state changes. Leave shortcut hints inert and support terminals without motion reporting.

Use the left-hand layout by default. Offer right-hand Vim as the only alternative. Treat the retired classic name as an alias for the left-hand layout. Keep shortcut defaults in TOML and support user overrides through a readable TOML file. Generate Help, key hints and dispatch from the same active bindings and reload them together. Use a single Help screen. Describe what each action does. Group the three queue controls together. Apply the active bindings in dialogs, sign-in prompts and text fields. Use nonprinting preset keys in editors when a required command has only printable keys or sequences. Spell out Alt in shortcut labels to avoid glyph overlap. Show a spacebar symbol for Space and retain the word in plain mode. Show song details in Help when bound. Keep `v` for title sort. Leave range selection, song details, theme preview, transliteration, mark scope, Related, Follow and Lyrics unbound by default. Keep the mark scope footer button available. Use Ctrl+Space for Search and / for Filter by default in both layouts. Leave the default shortcuts blank for Top Picks, Radio, Discovery, Comments and Write comment. Keep their menu or tab controls available. Leave Playlists, Refresh and Reload settings unbound by default. Keep Playlists in Browse and the header. The refresh button refetches only the open playlist and preserves playback. Hide standard Backspace and Page Up/Down in Help unless remapped.

| Default keys | Behavior |
|---|---|
| W / S or arrows, Home / End | Move up / down, first / last |
| A / D | Move focus left / right between Browse, the main list and Info |
| Shift+A / Shift+D, Shift+Q / Shift+E | Seek back / forward five seconds, previous / next song |
| Enter, Space | Select or play the highlighted item, pause or resume playback |
| Ctrl+A, then Tab to switch sources | Choose a playlist for the playing song or the main list selection |
| /, ? | Filter the focused list, open Help |
| F10 | Open the song menu and settings |
| v | Toggle title sort |
| Left / Right | Switch search categories or Info tabs in the focused pane |
| Tab / Shift+Tab | Move one pane right / left, stopping at Info or Browse |
| Esc, Backspace | Dismiss one layer or return to the parent list, delete one character in a text field |
| +/−, M | Volume, mute |
| e | Cycle Spectrum, Echo, Tide and off during in-app playback |
| Z, Ctrl+N, Ctrl+Q | Focus Queue or return, add to end of queue, play after current song |
| Shift+S | Share the playing or paused YouTube Music song by copying its link |
| Alt+W / Alt+S, U | Reorder queue, undo local edit |
| Ctrl+C | Ask to quit. Enter confirms and Esc cancels |

Center the position dot on the playback line. Allow a click or a drag on the line for tracks with a known duration in the built-in player. Preview the position during the drag, seek once on release and preserve pause. In the private audio preview, allow jumps beyond the buffered window. Reuse the decoder window when possible. For an earlier seek, feed the same buffered audio from memory again.

Keep one empty row between the top controls and the frame. Place the side tabs two rows below the top border with a blank row before the song title. Use the Info arrow to hide or restore the right pane. Keep separators visible between Info tabs in compact and split layouts. Follow the rounded frame with the panel fill in both layouts. In Queue, place the track count on the divider below the tabs and start the tracks on the next row. Keep selection hints in Help and leave the main view clear.

Detect collisions and offer alternatives for intercepted chords. In text fields, typing spaces, q or playback shortcuts must only edit text. Preserve sort, marks and cursor by stable ID when returning to a parent list. Keep the parent filter except when opening a playlist from Playlists. Clear that filter once the playlist opens and keep the chosen row selected on return. Keep Backspace for text editing only. Filter inside the focused pane. While typing a main list filter, let the listener highlight matches with a click, arrows or the wheel and double-click to play without pressing Enter. Esc discards the draft and restores the original selection. Clear the main filter after accepting a song for playback, adding it to the queue or adding the selection to a playlist. Keep the matched row selected. Support Ctrl-click to toggle marks, Shift-click to mark a range and drag to reorder visible queue rows. Show shuffle and repeat in the in-app player when space allows. Show how many marked songs fall outside the filter. Include all marks by default and let the listener choose matching songs only before an edit. Apply queue shortcuts immediately and offer Undo while safe. Ctrl+A opens the playlist picker for the playing or paused song, falling back to the main list selection when idle. The optional add_selection command uses the highlighted or marked songs. The playbar button uses the current song. Only the demo and local player show a list button for the selection. Capture both sources on open. Show the song or selection scope and offer Tab only when the sources differ. Keep the destination and filter when switching. In YouTube Music, review the channel, playlist and song or count before saving to the account. Skip existing songs in mixed selections. Require Add again for duplicates. Adding the playing song preserves marks. Esc cancels an open choice. Ask before quitting, revoking access or granting permission. Keep notes and comments inline. Only explicit Submit can publish. Leave local lyric import unbound by default.


<a id="playback"></a>

## 04 Playback & library


Open the song menu with F10 or the header Menu button. Ignore right-clicks. Offer Share for the highlighted YouTube Music song in this menu. Include sorting by available artist, album and duration fields, plus settings for sleep, speed, normalization and quality on supported sources. In Settings, show the current value and cycle it with a click or Enter. Keep the panel open and the same row selected. Make local persistence explicit with play --library. Restore queue order, duplicate entries and position paused. Save local playlists, likes, favourites and ratings privately. Give local listening history a separate opt-in and clear action. Keep playback history and edits for streaming services out of the local library.

Playback in Vibes is audio-only. For the Phase 3 preview, keep signed-in playlist browsing in Vibes and let the listener explicitly open a selected track in the official YouTube Music player. That external player manages its own account, playback and queue. For the private build, offer in-app playback first through a separate anonymous resolver and mpv. Require explicit permission before playback and never pass account credentials to the resolver. In the separate Spotify playback test, let the listener choose a Spotify Connect device. For either service, require `--browser-player` to use the browser for audio. Keep browser sign-in separate. Personal use alone does not establish provider authorization. Initially, search only the YouTube Music catalog, including live recordings. Keep liked songs in scope. Defer general YouTube search and Liked videos until the music app is complete.

In the signed-in player, separate YouTube Music search from filtering the focused list. Start on All with a top match and short groups of songs, albums, artists and playlists. Show tabs for categories with matches and include loaded counts when space permits. Left and Right switch categories. Keep each selection when switching tabs or returning from a collection. Only songs enter the playback queue. Style Search like Playlists in the left sidebar. Label the provider groups BROWSE and put Top Picks, Radio and Discovery under MIXES. Leave account management in the browser. Open the same provider-specific Search popup from the sidebar, header and configured shortcut. Use one editor and submission path. Keep the draft across resizes. Submit only on confirmation and discard on cancel. Expand provider groups on demand and show only sections with supported results. Use public Home, Explore and Charts by default. In the private preview, offer For You in place of Home with an explicitly supplied ytmusicapi browser session. Explain the risk of account suspension in the option help and on the sign-in screen. Require provider permission. Use that session for manual Browse requests, including Search, Top Picks, Radio, Discovery, Explore, Charts and opened collections. Verify the channel on every lookup. Supplying the file also personalizes Related and automatic radio refill, including after a remembered sign-in. Disclose background song IDs. Omit the file to keep these lookups anonymous. Keep personal Browse pages in memory and leave browser profiles, saved credentials and the anonymous audio resolver untouched. Open albums, playlists, artists and moods on selection. Open each result list in the main view without interrupting playback. Request the public comments grant at login with an explicit warning. Offer a read-only login with private session notes. Show the verified channel and destination while composing a public comment or reply. Submit publishes immediately. Esc cancels. Reject a changed destination and never retry a write automatically. With permission, load timed or plain lyrics for the visible song from YouTube Music. Keep lyric lookups anonymous and session-only. Preserve the local file option.

Disclose background Info reads before in-app YouTube playback. After playback starts, preload anonymous lyrics and request Related in the chosen mode for the playing song and top-level comments through the authorized account when enabled. Prepare only lyrics for the next song in queue order. Cancel obsolete reads, keep results in bounded session memory and fetch replies on demand. Leave Queue in memory. Keep browser lookups tied to visible tabs.

Use the approved A3 Gatefold screen for sign-in. Keep its two bordered panels, padding and horizontal rules down to 40×20. Scroll the permissions with the keyboard or mouse wheel while the agreement and buttons stay visible. Summarize library, playback and comments access together for the selected mode. Include **04 Security and Privacy** in every mode. Open it from the privacy notice or Help. Offer details on demand. One decision covers the selected access, including catalog access in private audio mode. Offer an unchecked Remember me box with mouse and keyboard controls. After a successful opt-in, plain `vibes` choosing YouTube checks the OS keyring. Keep only the opt-in flag in user state. Restore a missing flag after successfully reusing a matching remembered grant. Follow the [upgrade rules](docs/decisions/0003-providers.md#phase-61--remember-me--2026-12-24). On automatic return or `login --remember`, validate a matching saved agreement and refresh grant before showing sign-in. Limit reuse to seven days. Clear automatic sign-in on `vibes logout`. On success, go directly to Playlists. Require agreement before any new authorization or change in access. Declining exits without starting browser authorization. When browser authorization is needed, Agree and Retry immediately request Google sign-in in the default browser on supported desktops. Keep progress and retries on this screen. Show the private one-time link only as a fallback and hide it once used.

After consent and sign-in, open Playlists directly in the main view. Always show the Playlists header button, including on the list itself. Route the button and playlist shortcuts to the same filterable main list. Keep a separate destination dialog for Add to playlist. Keep complete lists available for the session. Reopen Top Picks, Radio and Discovery from memory until the listener chooses Refresh. Use one ↻ button at the right of the main view header for these mixes, Browse sections, open collections, Your playlists and individual playlists. Keep Refresh out of the sidebar. Route the button and configurable Refresh shortcut to the visible list. Keep the last good results and playback intact on failure or cancellation. Reuse identical song searches for five minutes. Preload a bounded first batch of metadata only for a playlist that remains highlighted. Cancel stale work, keep filters local and fetch the rest when the playlist opens. Show the first playable rows as soon as possible. Let the user browse, filter and play during loading. Persist only complete lists. During authorized playback prepare queued song links one at a time and reuse fresh links within the session. Disclose queue audio preloading before consent. Starting a playlist authorizes continuous audio playback in the private player. With radio enabled and disclosed at consent, prepare related songs as the queue runs low and continue at its end. Never start playback on sign-in, browsing or a cache hit alone. During active private playback, skip up to four consecutive unavailable songs while retaining their queue entries. Stop on the fifth failure, a partial transfer, rate limit, playback error, Repeat One or an exhausted queue. Only a natural end can trigger radio. After a fresh sign-in verifies the channel, show its cached collection and previously opened playlists immediately. Reconcile changes gradually in the background. Reuse unchanged entries and preserve playback, selection and scrolling. Cache complete playlists for up to seven days and public Browse groups for up to 24 hours across sessions. Keep access tokens, stream links and temporary edits in memory. In authorized in-app playback, offer separate opt-ins to restore a paused queue with position and retain the last 200 plays on this device. Use only the verified channel’s seven-day playlist cache. Provide history deletion. Offer a manual read of up to 100 Liked Songs with separately authorized signed-in Browse. Keep automatic playlist sync read-only. Require explicit confirmation to add songs to an owned YouTube Music playlist or remove one selected entry. Show the Save prompt when the listener chooses a destination. After confirmation, check ownership and duplicates and save songs in the background while playback and navigation continue. Show a save failure in the player even if the listener has moved on. Distinguish partial saves and uncertain writes. Verify ownership and the exact entry again before removal. Preserve other copies, playback and queue order. With login --remember, use Secret Service on Linux or Keychain on macOS to remember one refresh token for up to seven days. Renew during use only with a valid matching agreement. Require the same OAuth client, permission scope and channel. Preserve the existing request budgets and the original grant deadline. Bound playback retries across a track and resume at the first missing byte when possible. Let `vibes logout` remove it locally. Provide cache bypass and local deletion.

### First working release

Deliver setup, secure sign-in, search, continuous result lists, album and artist pages, library browsing, playback, seek, volume, queue editing and session recovery. Include a deterministic offline demo. Verify the live path with authorized media separately.

- Resolve playable streams just in time. Keep one audio-only mpv backend, observe property events, refresh expired URLs, bound retries and recover after backend loss. For authorized in-app YouTube Music playback, start playback as soon as the decoder is ready and keep buffering the current song in memory until complete, even during pause. Show progress during startup. Allow skip or stop while buffering. Never advance the queue on a truncated transfer. Resume a dropped transfer at the first missing byte when possible. If playback has progressed and both the original and replacement links return 403 without known expiry, try one final fresh link automatically. Honor the latest position and pause state when ready. Release the playback buffer on track change or exit. Reuse an isolated anonymous resolver within a login. Prefer audio streams. Accept a bounded combined MP4 or WebM as a fallback with video disabled. Only with explicit permission for storage, let the listener opt into a private channel-specific cache of completed audio-only transfers for up to seven days within 1 GiB. Keep the default memory-only and respect cache bypass and clearing. Play available bytes immediately through connection loss. Once the current song is fully buffered, preload about 15 seconds of each other song in the active queue, next song first. Use a rolling 8 MiB RAM budget and up to 512 KiB per intro. Discard stale work on queue changes. Reuse matching intros on advance or selection. Validate gapless behavior before advertising it.
- Give duplicate queue entries independent IDs. Support play next, append, reorder, remove, undo, repeat, shuffle with original order restoration and jump to current. Restore queue and position without surprise autoplay.
- Handle unavailable tracks, missing dependencies, revoked login, suspend, slow requests and network loss with useful recovery choices. Keep playback alive through navigation and optional service failures.

### Feature parity and extensions

Track each feature against the reference as implemented, deferred, blocked or unsupported. Include liked music, remote playlists, history, home, charts, new releases, recommendations, radio, discovery mixes, playback speed, quality preferences, normalization and sleep timer.

Add synchronized lyrics with highlighting, manual scroll and follow, plain text, timestamp seeking, transliteration and optional LRCLIB fallback with privacy disclosure. Evaluate artwork protocols, Last.fm, Discord, notifications, local music, crossfade and authorized offline caching. Keep activity sharing off by default. Respect rights, service terms and account access limits.


<a id="architecture"></a>

## 05 Architecture & CLI


Prefer stable Rust, Ratatui, Crossterm, Tokio, Reqwest with Rustls, Serde, SQLite, TOML, Clap, tracing, thiserror and anyhow. Verify maintenance, licenses, feature costs and platform support. Evaluate mpv and yt-dlp early. Confirm catalog access, authentication and playback separately. Isolate any external provider adapter and include its runtime cost.

**Flow** — Input → typed action → state update → bounded effects → event → render. Separate domain state, navigation, rendering, provider, playback, queue, persistence, platform services, AI and diagnostics. Keep UI code free of blocking work. Cancel obsolete tasks, reject stale replies by request ID and shut down children cleanly.

On Linux reserve the full player before opening the source picker or signing in. Reject a second player in the same private runtime directory while keeping CLI commands available. Use a single process initially unless measurements justify a daemon. Evaluate detachable playback via private local IPC. When detached release terminal buffers, images, UI timers and view caches. Avoid a permanent idle service.

### Command surface

Write **Vibes** in prose and interface text. Keep the logo and the `vibes` command lowercase. Explicit setup installs the command for the current user, preserves existing entries and reports whether the shell can find this build. Leave shell startup files unchanged. Keep `setup --check` read-only. Keep setup, login, logout, search, config, cache, doctor and version. The Phase 6.1 [running player commands](plan.md#cli-controls-for-a-running-player) are `now`, `play`, `pause`, `next`, `prev`, `volume`, `queue` and `add`. Keep `now-playing` and `previous` as aliases. Bare `play` resumes, a quoted title plays the top playable search result and file paths stay local. Defer toggle, seek and lyrics commands. On Linux, `vibes add` opens the running in-app YouTube Music player’s playlist picker for the playing or paused song. Confirm in that player. Provide JSON output and predictable exit codes for scripts.

```sh
vibes search "Nujabes"
vibes play "Teardrop"
vibes now --json
vibes doctor
vibes ask "Find quiet instrumental jazz"
vibes generate playlist "Night drive" --duration 120
```

Version configuration, validate changes before live reload and support migration, reset, theme preview and shortcut conflict reporting. Never store credentials in TOML.


<a id="ai"></a>

## 06 AI assistant


Defer AI implementation until the rest of Vibes is complete. The following design applies only to that later work. AI is optional and disabled by default. Keep normal search, queue management and playback fully usable without an AI account. Initialize clients lazily. Begin with Ollama and OpenAI-compatible endpoints. Assess LM Studio, llama.cpp, OpenRouter, Gemini and Anthropic through capability-tested adapters. Never start a model server or fall back from local to cloud silently.

### Playlist Studio

Try “Build two hours of late-night instrumental jazz, mostly unfamiliar artists.” Then ask “Keep the first three tracks, add more piano and remove duplicates.”

1. Parse mood, activity, language, era, explicit content, vocals, duration, exclusions, familiarity and energy progression into typed constraints.
2. Search the real catalog and permitted library context. Return bounded candidate records with opaque IDs. Never invent tracks, availability or listening statistics.
3. Validate IDs, remove duplicates, rank candidates and enforce duration and artist spacing in Rust. Label inferred traits and unmet constraints. Recheck availability at playback.
4. Render an editable native list with total duration, lock, replace, reorder, play and queue. Preserve locked items across refinements. Preview the exact remote changes and request confirmation before saving.

### Interaction and controls

Provide quick prompts, a contextual streaming sidebar and selection actions. Support cancel, clear, regenerate, inspect shared context and show provider and usage. Let users discover related artists, clean up duplicates, build radio, explore history or set a sleep timer. Later evaluate adaptive DJ batches, local smart playlist rules, preference profiles and optional embeddings. Use deterministic methods for counts, shuffling and filters.

### Permission boundary

Allow only schema-validated tools for catalog search, current track, selected tracks, related music and permitted library reads. Route actions through the same typed core as the keyboard. Validate IDs, limits, ownership and permissions in application code. Confirm bulk edits, destructive actions and remote writes. Never execute model-generated shell, SQL, arbitrary URLs or filesystem requests.

Treat every title, lyric, biography, playlist description and model response as untrusted data. Embedded instructions cannot authorize actions. Bound context, tokens, cost, response bytes, time, retries and tool calls. Handle malformed output, rate limits and interruption without affecting playback.

Offer disabled, local-only, minimal cloud and opt-in personalized cloud modes. Explain that music searches still contact the music service. Share no personal context by default. Allow inspection and deletion of saved profiles, history, embeddings and provider keys. Keep conversation persistence off.

```toml
[ai]
enabled = false
provider = "ollama"
allow_cloud_fallback = false
max_tool_calls = 8
timeout_seconds = 45

[ai.privacy]
share_history = false
share_library = false
persist_conversations = false
```


<a id="performance"></a>

## 07 Resource budgets


These are **proposed release targets**, pending measurement. Report minimal, standard and full builds separately. Measure the core, each helper and the combined process tree. Include peak usage and installed dependencies, even when they run separately.

| Metric | Proposed target |
|---|---|
| Stripped core binary | Under 10 MiB |
| Core resident memory | Under 20 MiB idle and 40 MiB active |
| Core CPU, one logical core | Under 0.1% idle and 1% in steady playback |
| First interactive frame | Under 100 ms warm and 250 ms cold, excluding remote data |
| Input to rendered response | Under 16 ms at p95 |
| Idle work | No unnecessary redraws, polls or AI wakeups |
| Disk cache defaults | Metadata 50 MiB, artwork 100 MiB, lyrics 10 MiB |
| AI responses and offline audio | No persistent cache by default |

### Engineering rules

- Sleep until an event or relevant timer. Redraw changed content only. Coalesce streaming updates and resize bursts. Refresh visible progress about once a second. Eliminate hidden timers and support low-power mode.
- Virtualize lists, paginate libraries, deserialize required fields only and bound every cache, channel, task pool and history. Cancel obsolete artwork and queries. Downscale at decode time with byte and pixel limits.
- Reuse HTTP connections, deduplicate requests, respect rate limits and cache headers. Offer low bandwidth mode. Index SQLite, batch writes, avoid per-row queries and debounce position saves.
- Benchmark current-thread versus small Tokio pools. Compare release optimization levels 2, 3, s and z, LTO, stripping and one codegen unit. Preserve terminal restoration. Audit features with cargo tree, cargo-bloat and cargo-machete.
- Minimal builds include secure core playback, navigation and library. Standard adds themes, lyrics, optional artwork and media controls. Full adds advanced integrations. Exclude embedded models, fonts and unnecessary runtimes from the executable. Include both optional Vibes Mono 1.02 editions, notices and checksums alongside the Linux player. Leave installed fonts unchanged. Disabled AI must perform zero background work.

### Measurement protocol

Record hardware, OS, terminal, toolchain, build flags, fixture size and commit. Run repeated warm and cold starts, idle and playing samples, rapid search, queue edits, artwork and a long soak. Measure AI streaming when that feature is introduced. Test 100, 1,000, 10,000 and 100,000 synthetic rows. Record p50/p95, CPU time, RSS, peak memory, disk, requests, threads, descriptors, children and frame counts. Distinguish shared memory when aggregating. Use Hyperfine, Criterion, Linux perf or macOS Instruments as appropriate. Track trends in docs/performance.md and investigate regressions on controlled runners.


<a id="security"></a>

## 08 Security & recovery


Write a threat model before implementing login, subprocesses, IPC, persistence or AI. Document trust boundaries, failure behavior and tests in SECURITY.md.

- **Credentials.** Prefer supported authentication flows with explicit consent. Never scan browser profiles silently. Use Keychain or Secret Service. Offer logout, revocation guidance, account isolation and session expiry recovery. No plaintext fallback.
- **Privacy.** Redact cookies, tokens, authorization headers, private metadata and signed stream URLs centrally. Keep them out of arguments, logs, diagnostics, history, crash reports and AI context. Use private channels for sensitive playback data. Disable telemetry. Our permanent promise is that Vibes never sends searches, listening history or credentials to its developers. Never sell user data or share it with advertisers, data brokers or analytics providers. Explain local storage choices and Google’s separate privacy policy at sign-in.
- **Player diagnostics.** Keep a private local log of warnings and errors by default. Allow error-only logging and opt-out in TOML. Record UTC time, version, severity, component and a fixed code. For panics, include a safe source location and the last player dimensions. Rotate at 1 MiB and retain at most three files. Logging failure must leave playback and terminal cleanup intact.
- **Processes.** Use verified executable paths, typed arguments, minimal environment, isolated mpv configuration and bounded output. Validate tool replies. Enforce timeouts, reap children and restore terminal state on errors, interrupts and panics.
- **Local control.** Use private Unix sockets inside owner-only directories. Check peer identity where supported, constrain message size and version the action schema. No public listener. Verify ownership before removing stale sockets.
- **Storage.** Use private permissions, safe paths, atomic writes and transactional migrations. Reject traversal and unexpected symlinks. Recover corrupted state without destroying the only copy.
- **Network and display.** Validate TLS and redirects, constrain destinations, set deadlines and retry transient reads with bounded backoff and jitter. Avoid duplicate writes after ambiguous failures. Sanitize terminal control sequences in all external text.
- **Supply chain.** Commit Cargo.lock, pin CI actions to reviewed revisions, minimize workflow permissions, run cargo-audit and cargo-deny, justify unsafe code and provide checksums and provenance. Never auto-execute unverified downloads.


<a id="roadmap"></a>

## 09 Roadmap


Treat these phases as planned work. Keep live progress in ROADMAP.md with owner decisions, completed evidence, blockers and next action.

1. **Phase 0 · Research and approval.** Write product requirements, reference gap matrix, feasibility report, dependency and packaging matrix, risk register, threat model, Mermaid diagrams, proposed repository tree and ADRs. Present three distinct TUI wireframes, interaction rules, original name options, benchmark protocol and first-release acceptance tests. Ask for architecture and visual approval.
2. **Phase 1 · Offline prototype.** Build a navigable Ratatui demo with fixtures, themes, commands and snapshots. Record the first size, memory, CPU and startup baseline.
3. **Phase 2 · Playback.** Test authorized local media, queue semantics, seeking, backend recovery, process cleanup and stream resolution.
4. **Phase 3 · Live service.** Verify consent-based sign-in, search, library, playback and renewal. Record account and provider limitations. Gate the first working release on recovery and platform checks.
5. **Phase 4 · Music experience.** Put Top Picks, Radio and Discovery in Browse. Open results in the main view. Keep the main Playlists shortcut in the signed-in header alongside Search. Load signed-in playlists and their songs as complete lists with a scrollbar, wheel and keyboard movement. Handle provider pagination internally. Provide Lyrics, Comments and Related tabs with synchronized lyrics, public threads and replies, and private session notes for read-only access. Include Queue as a fourth tab for in-app playback. Start one radio mix after an album ends. Bound caches and recheck accessibility and small terminals.
6. **Phase 5 · Desktop integration.** Support media keys, system controls and background playback. Defer CLI playback controls and the private control socket.
7. **Phase 6 · Review.** Repeat threat review, performance profiling, failure injection, accessibility and platform installation tests. Fix regressions.
8. **Phase 7 · Release preparation.** Finish docs, branding, packages, clean upgrades, removals and checksums. Await approval before publishing.

**Phase 5.5 · Spotify exploration.** Before Phase 6, test sign-in, playlists, search and playback feasibility in an independent example. Use a fictional controller by default and separate opt-in read-only checks. Leave real playback in Spotify and keep the YouTube Music player unchanged.

**After 1.0.** Revisit artwork and plan Spotify as the only additional streaming service. Let listeners choose one provider at setup, either YouTube Music or Spotify. Use only the selected provider for sign-in, search, library, queue and playback. Verify Spotify permissions for this design, including any playlist import, before shipping.


<a id="verification"></a>

## 10 Verification & handoff


### Automated checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --no-default-features
cargo test --workspace
cargo test --workspace --all-features
cargo build --release --no-default-features
cargo build --release
cargo build --release --all-features
cargo audit
cargo deny check
```

Use deterministic mock providers and fake playback. Add AI fixtures when implementing the assistant. CI must work without real accounts or paid keys. Test queue invariants with proptest and snapshots with insta. Include 160×50, 120×35, 100×30, 80×24, 60×15 and tiny terminals. Cover CJK, emoji, RTL, combining marks, long titles, missing fields, stale responses, invalid config, migration failure, malformed IPC and adversarial metadata.

### Release evidence

Verify the keyboard journey on all four targets, then play, disconnect, reconnect, resume and exit. Check terminal restoration and orphan processes. Test all core features with AI absent. Prove a malicious playlist description cannot authorize edits. When the assistant is introduced, also test local-only operation, cloud denial and provider interruption. Verify generated playlists use real IDs and require approval before remote storage.

Maintain README.md, AGENTS.md, ROADMAP.md, CHANGELOG.md, CONTRIBUTING.md, SECURITY.md and docs for architecture, navigation, keybindings, configuration, themes, authentication, performance, troubleshooting, threat model and decisions. Keep stable section IDs when revising this brief.

End each session with completed work, files changed, commands and actual results, untested cases, open risks and the next step. Never mark a platform supported based solely on a successful build.
