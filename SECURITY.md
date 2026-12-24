# Security and recovery

The [Phase 6 review](docs/threat-model.md#phase-6-review) documents tests for untrusted metadata, broken output pipes, malformed decoder reports and isolated settings. The minimal Linux build removes the desktop bus adapters. It keeps the same credential, playback and confirmation boundaries. Native packages and live service behavior still require independent review.

The default fixture demo runs without a player subprocess. `play` starts an isolated mpv. Both offline modes run without accounts, application network clients, telemetry or saved sessions by default. Only named local sessions listen for control requests. On startup vibes reads the [user settings file](docs/configuration.md) when present. It never searches the current project for settings. Use `--no-config` for a session with built-in settings or `--config PATH` for a trusted file of your choice. Keep credentials out of TOML.

The [reader](src/files.rs) walks directories using file descriptors and refuses symlinks and parent traversal. It reads only regular UTF-8 files up to 16 KiB. For automatic discovery the file and immediate directory must be owned by the current user and deny group and other write access. A file notification only requests a fresh validated read. Invalid edits leave the running configuration intact.

Only `vibes config init` writes a starter file. It requests mode 0700 for new directories, checks ownership and permissions of the final directory, writes a private 0600 temporary file and syncs it. A same-directory hard link publishes the file only if the destination is free. Filesystems without hard links may reject creation. Existing configuration is never replaced. Crash recovery and migration remain future work.

[Offline tests](tests/offline.rs) cover stale confirmation, literal input, settings rollback and control sequences. [CLI tests](tests/cli.rs) check redacted failures. The [terminal test](tools/baseline.py) verifies signal exits on the local host. The full threat model still applies. Read the [threat scenarios and negative tests](docs/threat-model.md) before introducing subprocesses, storage, IPC, login or AI.

## Private playlist metadata

After consent and a fresh channel check, the [playlist cache](docs/threat-model.md#phase-6--private-playlist-cache) stores one user's collection, opened song lists and public Browse groups in private local files. In authorized playback, [queue recovery and listening history](docs/authentication.md#streaming-library) are separate opt-ins using that same snapshot. They can contain song metadata from personal results. The files are readable to the OS user. Use `vibes login --no-cache` to bypass storage and `vibes cache clear` to remove local metadata without changing YouTube. Keep credentials out of the cache. Treat unsafe paths and invalid snapshots as cache misses. Test ownership, symlinks, expiry, account changes, revocation and interrupted writes using synthetic accounts. Review external revocation and deletion while the program is closed before distribution.

## Phase 3 · Offline setup

`setup` and `doctor` share the local player path check. They read validated settings and report the capabilities of this build. They must never launch a browser, probe a keyring, ask for a token or run a player. Only display public status, fixed guidance and validated control bindings. Reject unexpected input without echoing it. Live access requires a separate [provider review](docs/feasibility.md) and [authentication tests](docs/authentication.md).

## Boundaries and failure policy

| Boundary | Required behavior | Evidence before enabling |
|---|---|---|
| User intent → action | Only typed, capability-checked actions. Require human confirmation bound to exact account, revision and target set for bulk, destructive and remote changes | Replay stale, forged and hidden-target actions. Zero unauthorized changes |
| External text → terminal | Sanitize before layout and output, cap bytes and display cells, isolate untrusted directions | Inject control and clipboard sequences into titles, paste, errors, help and model text. No terminal side effects |
| Process → network | Verified TLS and host policy. Validate each redirect and resolved address. Deadlines, bounded reads and backoff. No telemetry or default network doctor | Simulate redirects, invalid certificates, timeouts, excess bytes and ambiguous writes |
| Account → UI and disk | [Explicit consent](docs/authentication.md), native vault, isolated account data and revocation. No plaintext fallback | Locked vault, switch account mid-request, logout, denial and expiry leave no accessible old data |
| Core → child | Verified executable, minimal environment, typed inputs, private channels, bounded output and teardown | Test substitution, child stall, crash, output flood and terminal cleanup |
| CLI → running session | Separate authenticated local protocol with version, frame and peer checks. Never expose raw mpv control | Foreign peer, malformed, oversized and stale requests rejected |
| App → storage | Owner-only paths, descriptor-relative operations where available, atomic writes, transactional migration | Symlink swap, traversal, disk full and interrupted migration preserve sole valid copy |
| Context → AI | Off by default. Allowlisted reads only, bounded generation, no executable output | Model and metadata injection cannot approve changes or transfer private data |

## Privacy

Redact at the adapter boundary using a field allowlist before formatting or serialization. Treat cookies, authentication headers, vault contents, query text, listening history, user paths, private metadata, signed URLs and raw exceptions as sensitive. Exclude them from logs, arguments, diagnostics, crash output, saved command history and AI context. Only an intended user view may display requested sanitized private data. A cloud prompt contains only explicitly approved content within policy. Verify with synthetic canaries, including percent-encoded and multibyte variants. Telemetry and persistent conversations are off.

The [player log](src/diagnostics/log.rs) is local and enabled by default after startup validation. [Settings](docs/configuration.md#player-log) can disable it. Only fixed component and event codes, severity, UTC time and build version are recorded. Panic records add a checked Rust source location and player dimensions. Timestamps and codes can reveal activity. The optional `timing` level records stream stages including starts, switches and seeks. It omits positions, session IDs and media identifiers. Keep files private. No automatic uploads or backtraces.

The writer uses fixed names, descriptor-relative traversal, owner-only directories and single-link regular files with mode `0600`. It checks backup destinations before rotation and takes a nonblocking lock on the directory. It never repairs permissions. [Storage tests](src/diagnostics/log/tests.rs), [panic tests](tools/check_panic.py) and [login tests](tools/check_login.py) cover unsafe paths, rotation and synthetic private values. See the [threat model](docs/threat-model.md#phase-61--private-player-log).

The [terminal hook](src/terminal.rs) attempts restoration before printing a fixed error. It omits the panic payload. Debug builds can write aggregate local event and draw times on exit when `VIBES_TIMINGS` names a new file. [Private creation](src/files.rs) refuses existing files, symlinks and parent traversal. The scoped subscriber receives two timing records after terminal cleanup. No keystrokes, paths, titles, session data or provider requests are recorded. Release and profiling builds ignore this option.

The [offline demo trace](src/diagnostics/trace.rs) is opt-in via `VIBES_TRACE` in debug builds. It keeps only the last 256 frame summaries in memory and writes at most 64 KiB to a new private file after normal terminal restoration. The fields describe size, pane visibility, focus, overlay kind and playback counters. No text, key values or media identifiers are included. The signed-in and local-file players do not enable this trace. See the [verification instructions](docs/engineering-audit.md#debug-demo-trace).

## Supply chain and response

Commit Cargo.lock when code exists. Pin CI actions to reviewed immutable revisions, use read-only permissions by default, isolate signing, never give untrusted changes release credentials. Review build scripts, native libraries and every unsafe boundary. Run cargo-audit and cargo-deny for all targets, investigate advisories and capture accepted exceptions with owner, scope and expiry. Generate checksums, dependency notices and provenance per artifact. Never auto-install or execute unverified tools.

For a suspected leak stop the affected adapter, disconnect, revoke the grant at the provider, rotate exposed keys and isolate affected storage. Preserve sanitized evidence. Keep the offline path available. For a corrupt database preserve the original privately, offer inspection or restore into a fresh path and verify before replacing. Do not retain revoked account material in recovery copies. A private disclosure channel and release contact must be set before publication. Never put secrets in issues or handoffs.

## Phase 2 · Local audio review

The [local playback threat review](docs/threat-model.md#phase-2--local-playback-boundary) covers the new opt-in mpv subprocess and private IPC before implementation. Use local files that you trust and have permission to play. Keep source paths out of child arguments, errors, logs and checkpoints. Reject unverifiable tools and unsupported media, keep controls usable after failure and stop playback on exit. No service access is authorized by this milestone.

The user selects trusted content explicitly. The invoking shell and local process list may expose filenames passed to `vibes play`. Only a pinned descriptor reference crosses the private [mpv IPC connection](https://mpv.io/manual/stable/#json-ipc). The executable and ancestors must be root-owned and protected against group and other writes. Inspection of package provenance and [upstream advisories](https://github.com/mpv-player/mpv/security/advisories) remains a packaging responsibility. The launcher checks the path and reported version each time. It does not sandbox decoder code, authenticate a package signature, or protect against changes to the underlying file by another writer.

## Phase 3 · Owner sign-in experiment

Review the [sign-in boundary](docs/threat-model.md#phase-3--youtube-sign-in-boundary) and [authentication guide](docs/authentication.md) before live testing. YouTube sign-in may use a temporary callback and contact Google after agreement. On launch with `--remember` or automatic return after an explicit opt-in, a matching saved agreement permits validation with Google before any sign-in screen. Use a private local terminal and a dedicated test project. Never send anyone your JSON, link, grant or terminal capture. Closing the session drops the access token. Selecting **Remember me** or using `login --remember` stores a refresh grant for up to seven days in the OS keyring. Use `vibes logout` to remove it locally. Revoking the grant is a separate, confirmed operation and may affect other clients in the same Google project.

Playlist names and entries are private. The consent screen discloses the initial collection read and the first batch of entries for a highlighted playlist. Bound speculative reads to the current account and cancel stale work. Only foreground reads permit a bounded retry for network failure. Keep these reads inside the login session and test with synthetic pages. Never send a title or a playlist ID to the player.

In `vibes login`, list filters and entry details use local data. Never send local filter terms to a provider, save them or log them. Treat channels and descriptions as private, untrusted text. Strip terminal commands before splitting lines and leave links inert. Failed reads leave the prior view available unless access expired. Test encoding and hostile response text using synthetic data.

Remembered sessions can renew during use after checking the agreement, scope and original channel. Ordinary sessions end at the first access deadline. On access expiry, cancel account work and discard its views and token before offering fresh sign-in. Reconfirm consent and verify the channel before restoring any saved playlists. An HTTP 401 triggers local cleanup when using the cache. Never replay a previous query or an uncertain revocation across sessions. Verify isolation with synthetic data before live account testing.

The [external player](docs/threat-model.md#phase-3--external-music-player) receives only a YouTube Music link when you request it. Your desktop and browser can record the link. Treat it as private. The browser uses its own account and may continue playing after login closes or expires. Linux media keys in the player view inspect local session metadata on demand. Use the browser if the selected session cannot be identified. No browser profile access, token handoff, automatic fallback to another service or stream extraction.

## Signed-in catalog and public comments

Review [catalog and comment risks](docs/threat-model.md#phase-6--catalog-and-comments) and [consent](docs/authentication.md#youtube-music-catalog) before live testing. The unofficial music helper requires express provider permission. Confirm only if you trust the entire local Python environment. It receives a search query or track ID as needed and contacts YouTube Music independently. The [automatic radio](docs/threat-model.md#phase-6--continuous-private-playback) option discloses up to five recent song IDs to this helper. A missing helper, cancellation or error leaves the current list available. Run [catalog checks](tools/check_catalog.py) in the optional environment with mocked HTTP.

[Signed-in Browse](docs/authentication.md#personalized-music-home) needs separate consent on every login. The provider can associate manual searches, Liked Songs requests, song seeds and opened collections with the Music account. The [threat model](docs/threat-model.md#phase-61--optional-signed-in-music-home) covers the power of a browser session, channel checks and isolation from public Browse. Only use synthetic session fixtures for automated tests. Keep all real session data out of reports, prompts and logs.

Visible lyric lookups share a song ID with the catalog helper after catalog or private audio consent. Lyrics stay in memory.

Default login requests a broader Google grant for comments after an explicit warning on the sign-in screen. Use `--read-only` for private notes. The broader grant enables public thread reads, channel identification and a reviewed public post. During in-app playback, background comment reads send the playing song ID under that account and use quota even with Info closed. The separate anonymous catalog may receive the playing and next song IDs for lyrics and the current ID for Related. Check the channel, track and text before choosing Submit. Remote comments can survive local sign-out and revocation. Never replay a post after an ambiguous response. Test grants and posts with synthetic accounts only unless a tester explicitly authorizes a live action.

## Private extensions

The [threat model](docs/threat-model.md#phase-3--private-playback-adapter) covers the optional authorized audio path separately from normal sign-in. Only use it with permission for this method and media. Credentials stay in the API client. A local resolver learns the current song link and, during playback, can prepare links across the active queue. It contacts the service independently. After the current song finishes buffering, the player can request up to 512 KiB per queued song through its credential-free media client. It prepares one intro at a time within a rolling 8 MiB budget. Short-lived stream links stay in session memory only. Its Python installation is part of the trust boundary. The decoder receives a bounded media pipe with video disabled. The opt-in [audio cache](docs/authentication.md#optional-audio-cache) stores complete audio-only transfers unencrypted in the private channel cache. Require storage permission and treat backups as sensitive. Denied or malformed results never trigger a browser or cookie fallback. Verify with synthetic input and the null audio output.

Ordinary playback keeps [local collections and lyrics](docs/threat-model.md#phase-4--session-data) in memory for the session. See [local library storage](#local-library) for the opt-in exception. [Linux desktop control](docs/threat-model.md#phase-5--local-control) is opt-in with `play --mpris`. Other applications on your trusted desktop session can observe timing, duration, volume and state and can change or stop local playback. Never publish paths, titles, account identifiers or URLs. Only the local session bus is eligible. No custom listener or Google and browser control. Verify rejected calls, isolation, lost bus and cleanup on a private bus before release.

`play --background` accepts a local queue only. It reads no terminal input, retains no login and exits after playback or termination. Use a shell job to keep the prompt free. The local process list and shell may still expose arguments. Check silent playback, end of queue, failed files, interrupt, hangup and process cleanup.

## Phase 5.5 · Spotify checks

The [independent experiment](docs/spotify.md) defaults to fictional data. The [threat model](docs/threat-model.md#phase-55--standalone-spotify-experiment) covers its optional live check. Use a private terminal and browser on the same machine. Supply only your public Web API client ID in the masked field. Keep client secrets, Soloist keys, login links and screenshots private. Consent is separate from entering an ID. The checker requests read access to playlists and playback state, sends a disclosed catalog query and displays diagnostic outcomes only. Quit to discard the local session. Remove the grant from [Spotify account settings](https://www.spotify.com/account/apps/) to disconnect. The browser and provider may retain records. Denial, expiration or network failure never falls back to another provider. Verify with synthetic responses and a local callback before a real account check.

## Phase 6.1 · Private Spotify playback test

The separate `spotify_stream` example defaults to Spotify Connect. Sign-in requires a browser. The terminal reads devices and playback state and sends playback controls only to the device you select. Check the name and volume before starting. Pause before exit because the device can keep playing. The optional `--browser-player` mode sends audio to a Web Playback SDK tab. Use a private browser, headphones or low volume, a personal Premium account and your own Web API app. Never share the sign-in link, developer tools, screenshots, logs or credentials. Only the SDK mode needs streaming, private profile and email permissions. The terminal reads private playlists and sends searches to Spotify. Playlist edits stay in memory. Starting a track needs playback control and may interrupt audio elsewhere on your account. The test fetches no profile details. Close both the tab and the terminal session when done. Local access ends within ten minutes of sign-in. Remove the app at [Spotify account settings](https://www.spotify.com/account/apps/) to revoke access. See the [threat model](docs/threat-model.md#phase-61--private-spotify-playback-test).

## Local library

Only explicit `play --library` sessions read and save the local collection and queue. The private file `$XDG_STATE_HOME/vibes/library/local.json` (default `~/.local/state/vibes/library/local.json` on Linux) contains plaintext local paths and position. History is separately opt-in. Clear history in Settings or close the player and remove this file to erase the local library. This does not remove media or affect a provider.

## YouTube Music player controls

The [Linux CLI](README.md#control-the-running-player) trusts processes under the same OS account. They can read current and upcoming song details, control playback and request title searches using existing catalog access. Search terms may appear in shell history. Use `./` for local filenames.

## YouTube playlist edits

Review the [playlist edit risks](docs/threat-model.md#confirmed-playlist-edits). Default login also enables confirmed additions and individual removals in owned playlists. Check the channel, playlist and selected entry before confirming. Playlist changes survive logout and may be visible to others. Use `login --read-only` to disable writes. On Linux `vibes add` can open a picker in a running player. Only the terminal confirmation can authorize a save. After an uncertain result check YouTube before trying again.
