# Diagnostics

## Unexpected exits

Restart with the updated executable. The [player log](configuration.md#player-log) starts with the first warning or error. It cannot recover earlier crashes. After an unexpected exit, run this in fish on Linux.

```fish
set -l state ~/.local/state
if string match -q '/*' -- "$XDG_STATE_HOME"
    set state "$XDG_STATE_HOME"
end
tail -n 30 "$state/vibes/vibes.log"
```

On macOS the path is `~/Library/Application Support/vibes/vibes.log`. Older entries move to `vibes.log.1` and then `vibes.log.2`, newest first. Each file holds at most 1 MiB.

Look for the UTC time of the exit. A Rust panic has `code=panic`, a source location and the last player size in columns × rows. `external` hides paths outside the project. `0x0` means no player frame was recorded. A hangup or termination signal can also explain an exit. A warning on its own does not establish a crash. For troubleshooting, note the relevant code, location, size and action just before the exit. Keep complete logs and account details private.

**No entry** — Check [logging settings](configuration.md#player-log) and whether you used `--no-config`. The app skips unsafe storage. The Vibes state directory must be private to your user and each log must be a regular file with one hard link and mode `0600`. A busy, full or unavailable disk can lose records. A forced kill, out-of-memory termination or native crash can bypass the panic handler entirely.

### Reading signed-in player errors

The [timing configuration](../examples/playback-timing.toml) enables local measurements for a diagnostic session. Pass `--config examples/playback-timing.toml` in place of `--no-config` from the repository root. The default `warn` setting omits timing events. A past run with logging disabled cannot be reconstructed.

On Linux, `python3 -B tools/check_streaming.py --live-log` summarizes the current log locally. It groups complete sequences by action and prepared versus ordinary opening. A recovered attempt appears under `refresh`. Its total includes the rejected attempt, with `before_refresh` and `refresh_to_link` showing time before the warning and time from that warning to the replacement link. The tool also counts diagnostic codes across the file. Earlier sessions can contribute to those counts. The command leaves the log untouched and excludes raw lines and timestamps. Do not combine overlapping player runs.

For a manual switch, `lookup_ready` measures time from selection to finding the saved recording or link. `previous_stopped` measures time from the same selection to stopping the previous decoder. The two operations overlap, so compare the values without adding them. The existing `lookup_and_stop` interval also includes any wait for a pending intro. Older logs only have the combined interval.

After a mid-song 403, `recover.link.playing` or `recover.link.paused` measures the first automatic attempt. If that link is also denied, `resume.link.playing` or `resume.link.paused` measures the final attempt separately. Each interval starts when Vibes schedules the retry, after any buffered audio drains. Its `wait_and_lookup` includes the retry delay. A failed or interrupted attempt contributes no successful duration. These measurements track player state and cannot establish when sound reached the speakers.

Compare the UTC timestamps on `TIMING component=stream` lines. A new `start`, `switch`, `advance` or `seek` begins a measurement. For a song change, `intro_ready` indicates a prepared intro, `cache_ready` a verified saved song and `link_ready` an ordinary stream lookup. A `skip_unavailable` marker records automatic advance after an unavailable start. This interval can include stopping a previous decoder. The next `decoder_ready` marks the stream and decoder becoming available. A positioned `playing` or `paused` ends the interval. These events measure player state. Speaker output can start later. Ignore interrupted sequences and overlapping sessions. No song IDs or session identifiers are logged. Keep the timestamps private.

Read the component and the code together. For example, `WARN component=stream_refresh code=link_moved` means the server redirected the request and Vibes is trying a fresh link. `ERROR component=stream code=link_moved` means playback failed on a redirect. Before audio starts, the player allows one verified move to the same recording and format on a Google media host. A second redirect, an unverifiable destination or a redirect during a continuation can trigger the fresh lookup.

For **Audio redirected**, **Audio link denied (403)** or **Audio link gone (410)**, Vibes tries a fresh link. If both links return 403 after playback has progressed, Vibes waits about two seconds and tries one last time automatically. If playback stopped, press Space to retry at the saved position. If the player skipped the unavailable song, select it in Queue. After a 403, Vibes prefers another available format or bitrate for that song for up to five minutes. A failed track leaves the queue in place. For **Audio link expired**, check the system clock. If failures persist, `vibes --youtube --browser-player` lets you open a selected song in the official YouTube Music player. The browser manages its own queue. Keep signed links, full logs and account details private.

| Component | Meaning |
|---|---|
| `stream_preload` (warning) | A background lookup or opening range failed. Queue preparation backs off for five minutes. A selection can still play, but may need a fresh lookup. |
| `stream_resume` (warning) | The player is requesting the remaining bytes from the same source. |
| `stream_refresh` (warning) | The player is preparing a fresh link. A second warning can appear during automatic mid-song recovery. |
| `stream` (error) | This playback attempt stopped. Try the track again or skip it. The player may still be open. |
| `youtube` or `terminal` (error) | For the terminal codes below, the signed-in or local player is exiting with status 1. |

**Playback codes**

| Code | What to check |
|---|---|
| `preload_timeout` | Preparing an opening range took more than 12 seconds. The current song can continue. |
| `connect_timeout`, `connect_failed`, `host_unavailable`, `network_changed` | Connection setup, host lookup or a change in the available network addresses. Check connectivity. |
| `read_timeout`, `connection_lost`, `early_eof` | Data stopped arriving during a transfer. Look for a resume or refresh attempt. |
| `availability_wait` (timing) | A foreground or background lookup returned a future start time. The player waits before requesting the audio. |
| `availability_delay` | The reported start was over 30 seconds away. Try later. |
| `denied_same_format`, `denied_both_formats` | The original and replacement requests both returned 403. The second request used the same format or a different one, respectively. These codes describe format IDs. They do not identify the codecs or reason for refusal. |
| `denied_after_resume` | The final automatic attempt also returned 403. Press Space to retry at the saved position. |
| `link_expired` | The server denied the request or reported the link gone, and the link's expiry time had passed according to the local clock. Check the system clock. |
| `link_denied`, `link_gone`, `link_moved` | A 403, 410 or redirect. These codes alone cannot establish expiry. They concern the audio link, separate from the saved sign-in. |
| `server_unavailable`, `rate_limited` | The server reported a temporary failure or a rate limit. Try again later. |
| `range_ignored`, `source_changed`, `invalid_range` | The response could not safely continue the previous audio bytes. |
| `resolver_unavailable`, `resolver_version`, `resolver_timeout`, `resolver_lookup`, `invalid_link` | Check the audio helper installation, version, lookup and link validation. A lookup failure alone cannot identify the upstream cause. |
| `buffer_alloc` | There was too little memory for the complete track. Free memory or skip the track. |
| `decoder_start`, `decoder_init`, `decode_failed`, `decoder_closed`, `decoder_stop`, `decoder_close`, `pipe_setup` | Check the local mpv installation, audio output and decoder connection. |

**Terminal and playback task codes**

| Code | Operation |
|---|---|
| `runtime_setup`, `signal_setup`, `terminal_setup` | Starting the runtime, installing signal handlers or opening the terminal. |
| `input_read`, `mouse_capture` | Reading an event or changing mouse reporting. A clean end of player input uses the separate warning `input_closed`. |
| `frame_draw`, `mouse_draw`, `graphics_write` | Drawing a normal frame, drawing pointer feedback or writing graphics. Note whether a resize or terminal closure preceded it. |
| `playback_task`, `playback_command` | Waiting for the playback task or communicating with it. Local playback uses the `audio` component for these failures. |
| `worker_panic` | A worker panicked. Look for the separate `runtime` panic entry. |

Earlier builds used `screen_clear` during expiry and also reported `terminal_error`, `resolution_failed`, `retry`, `retries_exhausted`, `refresh_failed` and `playback_failed`. Those entries cannot recover the specific cause. Warnings alone give no final outcome. The log has no session identifiers, so timing alone cannot tie a stream error to an exit.

## Linux startup errors

- **Missing `libdbus-1.so.3`** — Install the runtime package `libdbus-1-3` on Debian or Ubuntu or `dbus` on Arch. For a terminal-only build, run `cargo build --locked --release --no-default-features` in the checkout. This build shows a manual browser link and has no MPRIS support.
- **Missing `GLIBC_2.xx`** — Build from source on the target distribution. A newer system may produce an incompatible executable even with desktop support disabled. See the [image results](phase-6.md#linux-images).

## First checks

Run `vibes doctor` or add `--json`. This reports version, TTY status, the offline demo, whether the system mpv path passes ownership checks, and which services are unused. It leaves the audio device and network untouched. The demo is silent. If the demo cannot start, run it directly in an interactive terminal with both input and output attached. Use `--no-config` to recover defaults for this session. Use `NO_COLOR=1 vibes --plain --demo --no-config` for a basic demo without changing your music source. Exit with Ctrl+C then Enter. Press Esc at the quit prompt to stay in the player.

If selection or scrolling behaves differently in your terminal, try `vibes --no-mouse`. The mouse controls use terminal button reports. Local pseudo-terminal tests inject those reports directly. Actual emulator, multiplexer and SSH behavior still needs verification.

If shortcuts stay unchanged, verify the [selected file](configuration.md) with `vibes config check`, check for a leading `#` on the action and restart if automatic reload is unavailable. Check both actions named by any conflict. Use `vibes --config PATH config check` for a custom path and pass the same `--keymap` as the running app.

## Service availability

If your shell reports “command not found”, run `command -v vibes` and check the [installation method](../README.md#try-it) you used.

- **Homebrew** · Check `brew --prefix petolofsson/vibes/vibes` and ensure the `bin` directory under `brew --prefix` is on `PATH`.
- **Manual download** · Run `./vibes setup` from the extracted folder. Keep the folder in place and include `~/.local/bin` on `PATH`.
- **Source build** · Run `./target/release/vibes setup` from the repository after building.

[Setup](../README.md#install-the-command) reports whether this build is on `PATH`. A preserved entry means another file or link already occupies `~/.local/bin/vibes`. Inspect it before deciding whether to replace it. A link to a removed build works again when you rebuild at the same location.

`vibes setup` runs offline and [installs terminal themes](themes.md#install-terminal-themes). Use `vibes setup --check` to skip installation. It shows the first binding for each of Help, Filter, Pause and Quit. The mpv path check is local. The version and actual decoder are checked only when you play a file. If you have an invalid configuration, try `vibes --no-config setup --check`, then use `vibes config check` to diagnose your settings.

`vibes setup --check --json` and `vibes doctor --json` report the same list of limitations in `data.youtube_music`. Exit 0 means the check ran successfully. Read each `capability` and `reason` to determine what is blocked. CLI search returns `data.source` set to `demo`.

| Reason | What it means |
|---|---|
| `registration_unchecked` | Setup never looks for credentials. Follow [the sign-in guide](authentication.md), then run `vibes login --check`. |
| `catalog_unverified` | `vibes search night` uses the demo. In `vibes login`, `/` filters the focused list. Choose **Search** in Browse for [YouTube Music search](authentication.md#youtube-music-catalog). Check the optional environment, version and provider permission. The offline check cannot verify service availability. |
| `library_unverified` | Sign-in opens owned playlists. Liked Songs requires [signed-in Music Browse](authentication.md#streaming-library). Check the selected channel, enabled API and [quota](https://developers.google.com/youtube/v3/getting-started). If a connection fails or a response is unreadable, press Enter to retry or Esc to return. Wait before trying again if YouTube is busy. |
| `stream_authorization_missing` | Use the optional [artist shortcut](keybindings.md#custom-shortcuts) for details. Enter opens the [external player](#external-player) only with `vibes --youtube --browser-player`. The playlist API supplies no playable stream for mpv. [Direct audio requires a separate source](feasibility.md#capability-gates). Local files work independently. |
| `renewal_unverified` | Readiness still flags end-to-end renewal as unverified. Ordinary sessions last up to one hour. Remembered sessions attempt renewal during playback. If you see `renewal_unavailable`, check connectivity and the keyring. Reopen with the same `--remember` flags if the session expires. |

These [release checks](feasibility.md#phase-3-findings) remain open during the private preview.

### Remembered sign-in

- **Repeated consent** — Select **Remember me** before agreeing and return with `vibes`. For explicit `vibes login` or `vibes --youtube`, include `--remember`. Check the client, permission scope, playback mode, automatic radio, cache setting and desktop capabilities. A changed agreement or expired grant needs new consent. Google may reject a grant before the seven-day limit.
- **`keyring_unavailable`** — Unlock Secret Service and check for `/usr/bin/secret-tool` on Linux. On macOS check the login Keychain. Use `vibes login` with **Remember me** unchecked for a session in memory. The offline `--check` reports the selected mode and skips keyring access.
- **Network error during renewal** — Retry the same launch when connectivity returns. The saved grant survives a transient failure. See [account switching and logout](authentication.md#remember-a-sign-in) before changing local data.

### Missing playlist changes

Open the destination in **Playlists** and use ↻ to reload its songs. Filter by title with `/`. Confirmed edits in the signed-in player persist on YouTube. If a request was interrupted, check YouTube before trying again.

For [removal](navigation.md#remove-from-a-playlist), open a playlist you own, wait for loading to finish, select a song and press **F10**. Check that you signed in with editing enabled. Removing a song from the queue only changes playback.

### Sign-in browser

**Agree & sign in** requests a new window in your default browser on supported Linux desktops. Other browsers and packaged installations such as Flatpak can open through the desktop portal instead. Check for a background tab with Alt+Tab. If the browser shows a missing temporary file or never reaches Google, use the private link in Vibes. Minimal builds, SSH, headless sessions and macOS use the manual link. Open it on the computer running Vibes. The link works once and the sign-in attempt expires after two minutes. Choose **Retry** for a fresh attempt.

### For You session errors

Seeing **For You** means you accepted the login prompt and passed the local file checks. The first lookup verifies the Music channel. Earlier builds showed “Check your private Music session file and permissions” for several failures. Clearing the playlist cache or repeating Google consent cannot resolve them.

- **Music session file missing** — The Linux example assumes ytm-player already has a session at its standard location. `--music-home` needs an existing [ytmusicapi browser session](authentication.md#personalized-music-home). Vibes does not create one. Omit the option if you have no session.
- **Cannot open Music session safely** — Check that you own the file and its containing directory, only you can access the file, and others cannot write to the directory. Use a regular file without links or parent traversal.
- **Exceeds 16 KiB**, **Google client JSON supplied** or **needs a ytmusicapi browser session JSON** — Check the file type. A Google app registration or remembered login cannot serve as a Music browser session. Keep all files and their contents private.
- **Music channel mismatch or expired session** — The helper could not verify the same active channel in both sessions. Use public Browse if unsure.

Supplying `--music-home <FILE>` enables **For You**, personalized Related and automatic radio. A failed channel check stops that lookup. Check the bottom line for **Music channel verified** after refreshing a group or mix. Charts and Discovery can still show regional trends. For a stronger comparison, open a recognizable personal mix in For You and compare it with official Music on the same channel.

### Signed-in music

- If Radio asks for a song, select a playable row and then select **Radio** in Browse. The station opens as a list. A selection starts playback.
- If the catalog is unavailable, check your connection and [catalog installation](authentication.md#youtube-music-catalog). The service can change, rate-limit requests or omit a shelf in your region. No general YouTube fallback runs.
- If lyrics are missing, check the [catalog environment](authentication.md#youtube-music-catalog), reopen Lyrics or enable [local lyric import](keybindings.md) with the `local_lyrics` binding. Availability varies by song.
- Private notes mean you used `--read-only`. Sign in again without that flag and review [public comments](authentication.md#public-comments). If a thread is unavailable, try another song. To refresh, switch tabs and return. After an uncertain post, check YouTube before trying again.

## Desktop controls

If desktop controls are unavailable, start `vibes play` without `--mpris`. The optional service requires a local Linux graphical session with a private runtime directory and the user's Unix session bus. SSH is excluded. Select the correct Vibes instance if other players are running. Foreground playback remains available with the keyboard if registration fails. A background job that explicitly requests `--mpris` exits with code 4 on connection failure or loss. Use your shell's job controls to terminate a background job without desktop controls.

## External player

- **No sound** — In `vibes --youtube --browser-player` open an owned playlist, select a known song and press Enter. Check the YouTube Music tab. Select the intended browser account, press Play if needed and check tab mute and your audio output. Mixed playlists may include entries unavailable in Music. Try a different song if the service declines one.
- **A link appears** — Open the displayed private link manually. Automatic opening requires a local graphical Linux session, a standard user bus, a working XDG desktop portal with its backend and a default HTTPS handler. SSH, headless sessions and macOS use the link. Audio comes from the device running the browser. If opening was unconfirmed, check for an existing tab first.
- **Playback keys unavailable** — Some browsers omit the track URL. Two players reporting the same URL or a change of track also prevent safe control. Use YouTube Music directly. Previous and Next use its queue. To choose another playlist entry, press Esc, move to the row and press Space. Closing Vibes never closes a tab.

## Local playback

From the checkout run `cargo run --release -- play examples/first-light.ogg` for the [included sample](../examples/first-light.ogg). To check decoding without opening the audio device, add `--silent` after `play` and watch the clock. Check the active PipeWire or PulseAudio output and mute settings. Existing mpv windows have their own sessions and can stay open.

- Missing or unverified system path — use a maintained Linux package at `/usr/bin/mpv` with root-owned, non-writable-by-others ancestors. Check the [dependency guide](dependencies.md) and procfs availability. The player ignores PATH overrides and checks the version on launch. Stay with `vibes --demo` on unverified systems.
- File not found — check that the path exists relative to the directory you started in, or use an absolute path. Quote paths containing spaces. The earlier `song.flac` example was a placeholder. This error happens before the decoder opens the file.
- File access or format error — choose a readable regular WAV, FLAC, MP3 or Ogg file via a direct path. Avoid playlists, symlinks, parent traversal and network mounts. A recognized header alone cannot guarantee valid audio.
- Recovering — the child gets one restart for this playback attempt at the last confirmed second. Pause remains effective. If playback fails, press Space to retry or `⇧E` to skip, or use the displayed remapped keys. A new session starts fresh.

## Planned checks

Later versions will report detailed statuses, reason codes and remedies. No account IDs, paths, query strings, media names, tokens, raw errors or network probes by default. No automatic installs.

| Check | Local evidence | Recovery |
|---|---|---|
| Terminal | TTY, dimensions, encoding, basic color and input capabilities | Plain mode, compact layout, remappable shortcuts, no special fonts |
| mpv | Trusted package identity, version, required private IPC and audio support | Follow the [package matrix](platforms.md), use demo until verified |
| Resolver | yt-dlp, matching EJS and JS runtime only if relevant. Distinguish unused, missing and unsupported | No implicit extraction. Explain a disabled provider |
| Database | SQLite version, schema, ownership, writeability and bounded health check | Preserve original, offer read-only session or restore into a new path |
| Keyring | Keychain or Secret Service availability without reading secrets | Unlock explicitly or opt into session-only sign-in |
| Audio | Compiled outputs, separately report actual device status if accessible | Check host output, PipeWire or PulseAudio and Core Audio. SSH plays on the remote host |
| Network | Skipped unless opt-in and destination disclosed | Time-limited checks to approved hosts only, no private queries or credentials |

After an abnormal terminal exit use the shell's terminal reset facility if needed. If a session is stale, check ownership and liveness through diagnostics before removing anything. Do not paste raw logs or account details into reports.
