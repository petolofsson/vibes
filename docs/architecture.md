# Architecture

The [workspace and provider guide](provider-development.md) describes the independent Spotify crate, the player dependency boundary and the proposed shared contract.

**Approved foreground design** — One foreground Rust application owns the session. A pure state update handles typed actions. Ratatui draws a projection of that state. Tokio runs bounded effects. In Phase 2 a single supervised mpv child owns decoding for authorized media. No resident daemon. Phase 1 uses in-memory fixtures, a virtual clock and fake transport.

## Where to make a change

Start with the listener’s task in the [brief](../BRIEF.md). Keep a rule, its failure cases and its tests with the component that owns it. Share behavior when two paths need the same rule. Keep provider and dependency details inside their adapters. For upgrades, change one boundary at a time and verify the data and behavior that cross it.

- [Input](../src/app/input.rs) resolves configured keys to actions. [Views](../src/ui.rs) use those bindings for hints and the same rectangles for drawing and hit testing. Follow the [interaction checks](design-principles.md#review-a-change).
- [YouTube library](../src/youtube/library.rs) maps each playlist occurrence to a recording. Pending lyrics and recommendation reads can follow the same recording across lists. Keep the specific occurrence for edits and recheck the destination after a refresh.
- [Playback](../src/playback.rs) owns queue identity. [Direct playback](../src/youtube/direct.rs) decides when to recover. [Stream preparation](../src/youtube/direct/streams.rs) owns link lifetimes, pacing and bounded intros. [Transfer](../src/youtube/direct/transfer.rs) validates byte ranges and moves the prefix into the playback buffer. The downloader owns its response and the sole writer until completion or cancellation.
- Verify a failure locally before changing policy. Exercise cancellation, late results and recovery at the relevant adapter. Keep diagnostics free of credentials and media URLs. Record measurements and workload limits in the [performance log](performance.md) and consequential trade-offs in [decisions](decisions/).

## Phase 1 implementation

The [Cargo package](../Cargo.toml) has one executable and a library. [main.rs](../src/main.rs) delegates to [cli.rs](../src/cli.rs), which validates options and creates the current-thread Tokio runtime for local playback and the demo. [terminal.rs](../src/terminal.rs) owns the raw-mode guard, Crossterm event stream, signal handling and the visible playback and prefix deadlines. `actions.rs` supplies shortcuts, `config.rs` validates settings and [input resolution](../src/app/input.rs) handles prefixes, editor aliases and routing to the focused pane or top layer. [Modal input](../src/app/dialogs.rs) and [navigation](../src/app/navigation.rs) share the same state. The [renderer](../src/ui.rs) reads state without changing it. Each draw replaces the active hit areas and reuses their storage. [Pointer handling](../src/app/mouse.rs) resolves the frontmost target and uses the same focus, navigation and confirmation paths as keys. Opening a dialog discards targets underneath. The terminal requests button and wheel reports with SGR coordinates only when mouse input is enabled. It turns reporting off on exit and on a successful reload that disables the mouse.

The [player layout](../src/ui.rs) draws each visible region once per frame. Clicks and keys update the same `App`. Changing pages replaces the list data, and changing tabs replaces the Info content. Both preserve the current playback session. A compact sidebar covers the main view and takes over its input area. Dialogs sit above the player.

| Player region | Data and controls |
| --- | --- |
| [Top menu](../src/ui/top_menu.rs) | Source, breadcrumb path and available navigation actions |
| [Left sidebar](../src/ui/left_sidebar.rs) | One [Browse menu](../src/app/browse.rs) supplies commands, saved playlists, provider groups and sections for display, filtering and activation |
| [Main view](../src/ui/list.rs) | Current route, rows, cursor, marks and list actions |
| [Right sidebar](../src/ui/context.rs) | Shared tabs and frame for Lyrics, Comments, Related and Queue |
| [Playbar](../src/ui/playbar.rs) | Current track, timeline, transport, volume and one [shortcut row](../src/ui/controls.rs) derived from bindings and focus |

Demo, local playback and signed-in playback share [frame presentation](../src/terminal/frame.rs). Resize runs first. The signed-in reader targets and renderer use the same [pane visibility](../src/app/visibility.rs). Rendering replaces the hit map and supplies panel rectangles. The [terminal writer](../src/terminal/edges.rs) clips graphics against the dialog and commits placements only after a successful flush. The caller holds the terminal lock across the synchronous frame. Network waits stay outside it.

The optional [audio meter](../src/ui/meter.rs) uses a branch of the existing mpv audio filter before volume control. The [level reader](../src/audio/levels.rs) keeps up to 32 timestamped samples of bass, midrange and treble. Each playback update uses the most recent sample at or behind the playhead, discarding samples 200 ms old or older. The [player](../src/playback/effects.rs) keeps the last 32 observed samples in memory for the three backgrounds. Switching styles preserves the history and decoder state. Level changes use the existing frame path without a separate timer or provider refresh. Turning off the last effect removes the filter branch.

On direct graphics terminals the meter uses one reusable RGBA image beneath the playbar text. The 576×48 raster spans the whole expanded player. In the compact four-row frame, eight transparent pixel rows above and below align it with the middle of the border cells. While the meter is visible, the player edge tiles mask the exterior and leave the interior transparent. Compress with `miniz_oxide` and send chunks of up to 4096 base64 bytes. One unused player edge ID keeps the placement inside the existing panic cleanup range. All meter pixels come from local geometry and the palette. Text-only terminals project the same envelopes onto the available cells.

[Settings file access](../src/config/files.rs) chooses one source and generates the starter template from the action registry. The [watcher](../src/settings.rs) subscribes to the parent directory without recursion so an editor can replace the selected file. A single-slot channel coalesces changes with a 100 ms delay. One blocking worker reads and validates a candidate at a time. If a newer change is queued, its read takes precedence. Manual reload uses the same path. On success the terminal loop applies the complete settings, resets pending keyboard and pointer sequences and redraws with the current view and editor contents. On failure it shows an error and keeps the previous settings. No periodic file scan runs.

`navigation.rs` retains up to 64 parent views. It stores demo and temporary local playlist additions by track ID and merges them when opening or revisiting a playlist. Each view retains the immutable catalog result for its route. Filter and sort operate on the loaded rows, including additions. Paging updates the active view in place. `provider.rs` returns finite fixture data in pages of 50. Requests have a generation and ID. Fixture results are processed inline, with delayed and failed responses injected by tests. `playback.rs` models up to 10,000 queue entries with unique occurrence IDs. The demo clock runs only when no audio session exists. All session state is volatile.

Queue Filter maps empty queries directly to queue order. For a typed query the [editor](../src/app/dialogs.rs) stores matching positions keyed by normalized query and queue revision. Rendering borrows the visible labels. An order change invalidates the positions, including when a duplicate song is added.

The diagrams and target tree below include later components. [ADR 0001](decisions/0001-session.md) covers the approved session model. [ADR 0002](decisions/0002-audio.md) covers the approved local playback boundary.

## Player diagnostics

The [CLI](../src/cli.rs) enables [local diagnostics](../src/diagnostics/log.rs) after loading validated settings. The shared player frame publishes its dimensions atomically. The panic hook restores the terminal before reporting a fixed code and source location. Ordinary events use a nonblocking queue of 32 records. A single thread starts on the first report, rotates and appends privately, then sleeps without timers or an open log file. Only panic and exit paths wait for the writer, up to 250 ms per flush. Storage failures and excess traffic can drop records. Logging never retries a provider operation.

## Phase 3 sign-in preview

**Phase 6.1 startup** — With `login --remember` or a saved opt-in when the source chooser selects YouTube, [session startup](../src/youtube/session.rs) checks the [system keyring](../src/youtube/vault.rs) before presenting consent. A matching agreement and unexpired grant permit an exchange with Google. A watchdog starts renewal two minutes before expiry. Validate the channel before changing the token for subsequent requests, including each new sync batch. Renewal can rotate the refresh token while preserving the original seven-day deadline. A missing, expired or rejected grant leads to consent. A transient exchange failure preserves the grant. A new remembered login writes the separate automatic lookup preference after keyring storage succeeds. Session-only login skips storage. Both paths require fresh channel verification before restoring metadata.

[Browse state](../src/app/browse.rs) receives group and section labels from the host. The [catalog adapter](../src/youtube/catalog/browse.rs) resolves public Home, Explore and Charts sections. The playlist snapshot can retain those results for up to 24 hours. The main view’s ↻ button bypasses reuse for the open page. The host tracks each Browse page’s source. A section refresh fetches its group and matches the section by title and occurrence because the provider can reorder sections. Only a successful match replaces the snapshot and open list. A collection refresh uses the original target and reopening uses its latest successful result.

[Signed-in Browse](authentication.md#personalized-music-home) uses a separate, optional ytmusicapi browser session supplied explicitly for the current launch. Rust checks the chosen file locally, then passes it by pipe for each manual Browse query. Nested folders inherit the parent request’s access. Related and automatic radio refill use the same session. Lyrics and audio resolution stay anonymous. The [helper](../src/youtube/catalog.py) verifies the Music channel against the Data API channel before the lookup. Public and personal folder targets remain distinct even with identical IDs. Only public groups supply a serialized body for the disk cache.

The current [provider decision](decisions/0003-providers.md#phase-6--catalog-queries-and-comments--2026-12-13) requests the comments and playlist editing grant by default. The read-only option keeps notes private. The [comments reader](../src/youtube/session/comments.rs) uses the authorized account. The separate [lyric reader](../src/youtube/session/lyrics.rs) uses the anonymous music catalog helper with consent. The [Info preload plan](../src/youtube/session/info.rs) follows the active in-app queue. After one, two and three seconds of playback, lyrics, public comments and Related respectively become eligible. The next song’s lyrics become eligible at five seconds. Each reader shares one cancellable request between visible and background targets, with a 350 ms delay for song changes. Validate lyric sheets up to 64 KiB and 512 lines. Keep up to eight results each for lyrics, top-level comment pages and unopened recommendations in memory until sign-out. Only displayed recommendations consume session library slots.

The explicit [login command](../src/youtube.rs) reads the private Desktop app file separately from configuration. The [terminal prompt](../src/youtube/session.rs) shares the guard, palette and configured key registry at launch. Consent precedes the [one-time local listener](../src/youtube/callback.rs). The session runs the desktop launch and listener concurrently. An accepted desktop request gets four seconds for a browser visit before the UI offers a manual link. A redirect retires the link even if the desktop request is still pending. Only after the listener closes can the [Google adapter](../src/youtube/api.rs) exchange a code. The [signed-in session](../src/youtube/session/player.rs) runs the same App, renderer and hit map as the demo and local player. The [UI model](../src/app/music.rs) works with sanitized labels, availability flags and session-local indices. It emits explicit requests. The [account library](../src/youtube/library.rs) maps indices to provider identifiers. The loader keeps continuation tokens outside the UI. After consent and successful sign-in, the session loads the channel's owned playlists directly into the main list. The initial loading prompt can be cancelled. The unloaded view is available for retry, search or revocation and is replaced when Playlists loads. The loader requests up to 50 rows per batch and follows up to 256 distinct continuation tokens. The initial collection and persistent snapshots require complete lists. The [player loader](../src/youtube/session/loading.rs) publishes opened song lists progressively up to 10,000 rows. It reuses the first preload, cancels stale navigation and drives one continuation for the visible or playing list. A queue revision guards against extending a user-edited queue. A playback generation guards delayed resumption after natural completion. Cache up to 256 lists, 30,000 song entries and 16 MiB of retained text per session. A repeated token or a limit violation leaves the previous view intact. Closing or expiring the session drops the mapping. Esc restores the previous view, selection, filter and order locally.

The [preloader](../src/youtube/session/preload.rs) waits 450 ms on a stable, visible playlist selection in the main view or picker. At most one first batch is in flight. Moving away drops that future. Opening the same playlist takes over the request or consumes its completed batch, then follows continuations normally. Keep at most four unopened batches separately and start at most 16 speculative reads per sign-in. These reads have no retries. An error stops speculation and expired credentials end the session. Speculative rows never enter the queue or receive track IDs.

The [private cache](../src/youtube/cache.rs) requires a freshly verified channel and matching app registration. Open one owner-only, atomic snapshot with a seven-day lifetime. Retain the directory lock for the session. Share immutable rows between the cache, navigation and background writer. Serialize and sync files away from the terminal thread. The [refresh scheduler](../src/youtube/session/sync.rs) checks a restored collection after a five-minute cooldown and repeats every 30 minutes within the session request budget. It schedules changed lists and an ID audit of an opened list after a day. The [adapter](../src/youtube/api/refresh.rs) compares ordered entry IDs, fetches snippets for additions, and publishes completed lists. Reuse session IDs for surviving occurrences and keep removed rows addressable by the queue. An interrupted update leaves the last snapshot usable.

Reuse exact searches for five minutes. A single mixed YouTube Music query returns up to 100 supported results. Keep the provider order and collection identifiers in the session library. [Search tabs](../src/navigation.rs) filter and group the loaded rows locally. Opening a collection uses the existing Browse reader with the original session scope. A playlist found in search is a collection to open, separate from the owned playlists used as destinations. For Top Picks, Radio and Discovery, look up the latest successful manual result by section in the bounded session library before building a request. Automatic radio continuations have a separate origin. Refresh bypasses the lookup and uses the selected song in the source playlist or search, falling back to the original seed. Only a successful nonempty result replaces the current view. Prior page and row IDs remain valid for parent views and playback. The sign-in agreement covers manual catalog lookups. The player polls an opening catalog or playlist request alongside input and playback. Esc cancels the request. Neither the preloader nor cache hits launch the music helper or resolve media.

Foreground library reads run one batch at a time and drop the active future on cancellation. Reuse a connection within the same validated DNS set for at most 60 seconds. Limit the response to 16 KiB for OAuth, 64 KiB for playlist names and 512 KiB for entry batches that include descriptions. A transport failure on a foreground collection read can trigger one automatic retry. A failed connection or unreadable page allows a manual retry. Stop on quota or permission errors. The access token stays in the foreground session. Cancelling a library read keeps the previous view. Quit closes the private session. A deadline or HTTP 401 during browsing drops the session. The next complete consent frame replaces the player. Restart with a fresh link and recheck identity before showing saved data. A confirmed revocation that times out ends the session with an uncertain result and no retry. Metadata sync ends with the foreground session. No background service or browser automation runs. See [the review](threat-model.md#phase-3--youtube-sign-in-boundary).

The [filter editor](../src/app/dialogs.rs) matches the focused list locally. The read adapter accepts only owned playlists and entries for a selected playlist. It receives no query text. Details reads the selected title, uploader channel and up to 160 graphemes of the description from the current list. The [sanitizer](../src/lib.rs) removes terminal sequences before splitting the excerpt into display lines.

### External playback

On Linux, the default `linux-dbus` feature compiles the portal, external player controls and local MPRIS service together. The [minimal build](phase-6.md#linux-images) uses the manual link path and reports desktop controls unavailable. Both builds share the terminal media key handler, mpv supervisor and account boundaries.

The [player interface](../src/youtube/external.rs) receives a validated track ID and one command. It has no access to the Google session. The account loop suspends navigation while the external player view is open. Esc restores the main list. The view always labels the requested track as selected. Only the browser knows whether it is audible.

The [Linux adapter](../src/youtube/external/linux.rs) uses one blocking worker at a time. A local desktop [OpenURI request](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.OpenURI.html) waits for the portal's [Response signal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html). Missing service, SSH or other platforms fall back to a visible link. Each explicit media key scans up to 16 [MPRIS players](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html). Require a single [xesam:url](https://wiki.freedesktop.org/Specifications/mpris-spec/metadata/) for the requested Music track, check the operation's capability, then recheck the URL on the unique bus owner. Changing songs can disable controls. No title matching, polling or global media events.

Opening has a 15-second UI deadline and a media command has four seconds. Dismissal or expiry drops the receiver. The worker checks cancellation before sending and finishes any outstanding call. It cannot retract a request the desktop already received. The OS may keep the browser alive. No child is owned by Vibes. See the [security boundary](threat-model.md#phase-3--external-music-player).

### In-app playback in a signed-in session

In the [private audio preview](authentication.md#private-audio-preview), choosing a song fills the initial queue from playable rows in the selected list. A different list can replace it only while the queue revision still matches. User edits preserve order and duplicate occurrences. The session maps the selected row to a validated track ID, joins the previous worker and forwards playback intent to the [audio adapter](../src/youtube/direct.rs). A generation change invalidates late updates. [Playback](../src/playback.rs) distinguishes natural completion from the end of a superseded seek. A late end restarts the same occurrence at the requested position. A late failure preserves that position for a manual retry. While a [permission prompt](../src/youtube/session/prompts.rs) owns input, the stream retains one completion for the player loop to handle on return. The [radio scheduler](../src/youtube/session/radio.rs) can prepare up to 25 new songs when the queue has three or fewer tracks remaining after the current one. It checks the queue revision, repeat setting and consent. Only natural completion can resume from a pending final mix. After private playback consent the [stream scheduler](../src/youtube/direct/streams.rs) can resolve the next song while playing. A per-play signal allows sequential intro requests across the active queue only after the current transfer succeeds. Each completed intro releases its client. On selection, a fresh client checks DNS and resumes at the first missing byte while mpv plays the intro. Queue edits or quality changes discard preloads. A skip or natural advance can reuse a running lookup, a completed intro or a matching response already in flight. A manual skip allows up to 15 ms for validated headers. A natural advance checks once without waiting. The worker checks the signed URL against the fresh link before using any bytes. A natural end can pass on the idle decoder. A manual switch can reuse mpv after the old pipe closes and mpv acknowledges Stop while the new link resolves. The new worker checks mpv again while opening the stream and replaces an unresponsive child. Every song gets a fresh pipe. Retries, explicit Stop and session exit close the decoder. Preloading never starts one. The external player remains under browser control.

The [audio transfer](../src/youtube/direct/transfer.rs) requests up to 10 MiB at a time through one credential-free client per opened stream. For a committed track it reserves the declared encoded length, capped at 128 MiB, and reports progress in roughly five percent increments during startup. Short reads, stalls or temporary server failures share three delayed retries per attempt. A stale link or failed continuation can trigger a fresh lookup after dropping the partial buffer. Two consecutive denials without known expiry allow one final lookup only if the decoder has reported a positive playback position. A saved start position alone cannot enable it. All links share the transport and redirect limits.

The [worker](../src/youtube/direct.rs) concurrently fills one growing buffer and feeds its verified bytes to the decoder. A pause or full pipe leaves the transfer free to finish. A backward seek can feed a fresh pipe from the same buffer. On failure, drain available audio and withhold the decoder’s end event. Natural advance requires both transfer success and decoder completion. The session can separately skip a confirmed unavailable start within the existing queue. This path never synthesizes an end event or triggers radio. Pause, volume and position come from the latest command. Cancellation drops network work and the buffer. A terminal transfer error stops playback. A [per-login resolver](../src/youtube/direct/worker.rs) reuses the extractor between successful lookups. A [saved recording](../src/youtube/cache/audio.rs) can bypass resolution and use the same buffered decoder after a validated cache read. Google account expiry closes the session separately.

## Phase 5 local desktop

Each queue has one owner, with either a terminal or a [headless event loop](../src/terminal.rs). Both apply the same playback updates. [Media keys](../src/desktop/mod.rs) and opt-in [Linux MPRIS](../src/desktop/linux.rs) update the player on the same thread. Registration runs off the terminal thread. While MPRIS is connected, one blocking worker waits in Mio for socket readiness and coalesces notifications through a Tokio watch channel. Libdbus owns the socket. Dropping the connection wakes the worker so it can exit even on an idle bus.

The event loop waits for bus readiness, decoder updates and termination signals. The shell owns the background job. There is no desktop registration during login.

The Linux in-app YouTube Music player accepts [CLI requests](../src/control.rs) for status, playback, queue, title search and the playlist picker. The [session handler](../src/youtube/session/remote.rs) applies changes on the foreground loop and discards stale search results. The full player locks the private runtime subdirectory before opening the UI and keeps the lock through shutdown. Only the in-app session opens the command socket. Both peers verify the same UID. The [playlist handler](../src/youtube/session/playlist.rs) checks the fresh owned collection and destination, requests confirmation in the terminal and reconciles verified inserts with the cached playlist. See [ADR 0001](decisions/0001-session.md) and [control boundaries](threat-model.md#youtube-music-player-controls).

## Ownership and message flow

```mermaid
flowchart LR
    Keys[Keys and mouse] --> Registry[Action registry]
    CLI[CLI or future local control] --> Gate[Validate scope and intent]
    Registry --> Gate
    AI[Optional model proposal] --> Gate
    Gate --> Core[Update domain state]
    Core --> View[Project visible rows]
    View --> TUI[Ratatui diff]
    Core --> Effects[Bounded effect queues]
    Effects --> Catalog[Provider]
    Effects --> Audio[Playback supervisor]
    Effects --> DB[SQLite worker]
    Effects --> OS[Platform services]
    Catalog --> Inbox[Typed events]
    Audio --> Inbox
    DB --> Inbox
    OS --> Inbox
    Inbox --> Core
    Audio <-->|Private socket pair| MPV[mpv]
```

- **State owner** — One writer holds navigation stacks, pane focus, queue, transport state and capabilities. An update takes an action or event and returns changed state, dirty regions and typed effects. Inject time and IDs. Rendering cannot trigger network, disk, child or model work.
- **Dispatch** — Registry entries expose command metadata and validation. Input carries origin, scope, active account, target IDs and revision. Enforce capabilities and confirmations in the core even for a shortcut, CLI, media key or AI request. A model cannot create the user's approval event.
- **Navigation** — Each route stores its own selection and pagination anchors. A reply includes session generation, view ID, request ID and page token. Drop a mismatch before cache mutation. Cancel obsolete searches, coalesce resizes and deduplicate equivalent in-flight reads. Navigation never owns the audio task.
- **Async execution** — Start with a current-thread runtime and async terminal event stream. No blocking reads, process waits or database calls in the render loop. Compare with two worker threads. Keep SQLite on a dedicated bounded blocking worker once needed. Wake on input, completion, deadlines and visible progress only.
- **Storage** — One transaction per queue edit with monotonically increasing revision. Index account and entry IDs and playback order. Batch page reads and writes. Debounce position changes to at most one save per 5 seconds and checkpoint on pause or clean exit. Store only permitted opaque IDs, order, position and preferences. Exclude signed URLs, raw provider payloads, private titles and model text. Keep restricted sources in memory until retention is resolved.
- **Diagnostics** — Only typed redacted events leave each adapter. Report reason and remedy. Raw third-party errors never flow into logs or terminal output.

## Initial limits to test

| Resource | Proposed bound and pressure behavior |
|---|---|
| Input and completions | 128 intents and 128 completions. Backpressure producers, coalesce cursor bursts and progress by key. Dedicated cancellation signal. Never drop accepted writes or shutdown |
| Network | 4 active reads total, 2 per host, 1 write per account. Queue up to 16 reads, reject superseded work first. 3 s connect and 10 s total per read, at most 2 retries within 25 s with jitter and Retry-After. If the delay exceeds the deadline, expose retry time |
| Payloads | 2 MiB decoded per metadata page, 256 KiB lyrics, 4 MiB compressed artwork and 4 megapixels before scaling, one decode job. Reject overflow during streaming |
| Lists | 50 rows per page, 8 resident pages overall plus compact anchors, 64 route records, 1,000 marks, 100 undo deltas within 1 MiB. Window larger libraries from disk or a synthetic generator. Show explicit limits |
| Queue | 10,000 live entries stored by ID, paged details, one playing session and a rolling 8 MiB for up to 64 intros of at most 512 KiB each. Benchmark 100,000 library rows without constructing 100,000 queue entries |
| Control | At most 4 future IPC clients, 16 KiB per request, 64 KiB per reply, paginate. Limit child messages to 64 KiB. Drain noisy diagnostics into discard counters |
| Optional services | One interactive AI request, one replaceable artwork job, no queues for stale now-playing updates. See [AI limits](assistant.md) |

## Phase 2 implementation

The [local session](../src/local.rs) constructs the app and forwards confirmed transitions. The [supervisor](../src/audio.rs) owns a single mpv process per `play` session. Two Tokio watch channels carry the latest transport request and confirmed status. One separate shutdown signal cancels pending IPC. Session and child lifetimes are scoped to one worker and socket. Entry IDs, increasing load generations, seek revisions, reply IDs and mpv playlist IDs distinguish events. Only integer-second progress changes trigger regular redraws. The demo clock stays off.

- The [resolver](../src/audio/source.rs) opens one requested file at load time on a bounded blocking worker. It traverses directories without symlinks, checks file type and header, and pins the file through load. Only `/proc/<pid>/fd/<fd>` reaches the child. No prefetch, network resolution or persistent files.
- Executable validation and child creation use a blocking worker with a four-second startup deadline. One permit covers the whole job, including work still running after cancellation. The terminal task awaits events. mpv owns the audio device and callback.
- The [IPC adapter](../src/audio/ipc.rs) uses an unnamed socket pair with one outstanding command, 64 KiB input frames, 4 s deadlines, disabled terminal and script features and discarded standard output and error. The child receives a fixed demuxer format and stays paused through loading. One automatic restart uses the last confirmed position. A new user selection supersedes pending work. Shutdown requests quit and reaps, forcing termination after a 2 s grace period.
- The [queue](../src/playback.rs) caps entries at 10,000. One revision-checked snapshot retains active and canonical order for undo, at most 20,000 saved entries. This keeps undo bounded and restores duplicate occurrences exactly. Multiple undo deltas, disk checkpoints, suspended device recovery and remote entitlement renewal remain future work.

The state machine and target semantics below include those later capabilities.

## Playback and queue

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Paused: restore saved position
    Idle --> Resolving: play
    Paused --> Resolving: resume without backend
    Resolving --> Loading: authorized source
    Loading --> Playing: backend confirms
    Playing --> Paused: pause
    Paused --> Playing: resume loaded item
    Playing --> Resolving: next item
    Playing --> Recovering: stream expires or backend exits
    Loading --> Recovering: load fails
    Resolving --> Failed: unavailable
    Recovering --> Resolving: retry budget available
    Recovering --> Failed: exhausted
    Failed --> Resolving: retry or skip
    Playing --> Idle: queue ends
    Idle --> [*]: quit
```

The diagram shows main transitions. Stop or shutdown invalidates the playback generation from every state. Suspend checkpoints and pauses, resume revalidates the device and entitlement. A user pause during recovery always wins.

In private YouTube playback, a song that is unavailable before it starts can advance to the next queue entry up to four times in succession. A confirmed Playing event resets the count. Keep skipped entries for manual retry. A pause, Repeat One, a failed seek, a partial transfer, a decoder error or a rate limit prevents automatic skipping. A failed start cannot trigger radio. See [private audio recovery](authentication.md#private-audio-preview).

- Separate `TrackId` from `EntryId`. Keep canonical order and a shuffled permutation of entry IDs. Append adds at tail, Play next inserts after current in both orders. Shuffle preserves current and played prefix. Move changes the active order only while shuffled. Removing an ID removes it from both. Disabling shuffle restores canonical order with committed additions and deletions. Undo uses neighbor IDs and a revision check. A stale undo explains the conflict.
- Removing the current entry selects the next valid entry paused. Repeat-one applies to natural end only, repeat-all wraps. An explicit skip overrides repeat-one. Jump to current matches the exact occurrence. Never spin through an unavailable playlist. Offer skip, retry or stop.
- Resolve just in time for approved sources. Carry session, backend generation, entry and attempt IDs on commands and events. Observe pause, position, duration, volume, load and end events. Only a confirmed backend transition changes audible status. Ignore late end events for replaced files. Cancel a discarded prefetch on reorder or capability loss. Low-bandwidth mode disables it.
- On expiry discard the URL, refresh once and seek to the last confirmed position when supported. On child loss reap before one restart. Cap combined automatic recovery at two attempts per item and stop on revoked rights. Preserve the queue, expose retry and never carry retries into a new account.
- On shutdown stop intake, invalidate work, checkpoint, request mpv quit and close IPC. After a 2 s grace period terminate remaining owned children, reap and restore the terminal even on error. Use independent terminal guards for unwinding and signal-triggered teardown. Test abnormal parent exit separately.

## Proposed repository tree

Phase 0 contains the documentation, design previews and portable brief snapshots. Start with one Cargo package and modules. Split crates only for a demonstrated need.

```text
AGENTS.md  BRIEF.md  vibes.html  ROADMAP.md  README.md
SECURITY.md  CONTRIBUTING.md  CHANGELOG.md
docs/
  decisions/  previews/  architecture.md  acceptance.md  performance.md  ...
Cargo.toml  Cargo.lock  rust-toolchain.toml
src/
  main.rs  lib.rs  cli.rs  config.rs
  core/          actions, update, effects, capabilities
  navigation/    routes, anchors, input scopes
  ui/            layout, widgets, themes, terminal guard
  queue/         order, history, invariants
  provider/      fixtures, permitted catalog adapters
  playback/      fake, resolver, mpv supervisor
  storage/       migrations, accounts, caches
  platform/      directories, secrets, audio, media keys
  ai/            policy, schemas, candidate validation
  diagnostics/   redaction, doctor, metrics
tests/
  fixtures/  snapshots/  workflows/  faults/
benches/
packaging/
  brew/  macos/  deb/  arch/
.github/workflows/
```

## Script contract

`vibes` opens the TUI. `vibes --demo` is offline. Both use the same fixtures. `vibes play [--silent] FILE…` opens local playback. `vibes play --fixture [--silent] FILE` deliberately maps every demo track to one local recording to test navigation under real playback. Phase 1 supports `doctor`, `config init`, `config check`, `version` and `search QUERY` with a 50-row first page. `now-playing` is an alias for `now`. A missing player returns exit code 5. Phase 3 adds [offline setup](../src/setup.rs). It uses the same validated key map as the TUI and the same executable path check as `play`. `setup` and `doctor` share a list of YouTube Music limitations. The report never probes an account. CLI search labels its source as `demo`. The table shows the broader design targets.

| Availability | Commands and behavior |
|---|---|
| Local | `setup`, `config`, `cache`, `doctor`, `version`. Validate and preview before mutations |
| Provider | `login`, `logout`, `search`, `lyrics`. Require appropriate consent and capabilities. Offer private stdin for sensitive queries |
| Session | [Linux YouTube Music controls](../README.md#control-the-running-player) include `now`, `play`, `pause`, `next`, `prev`, `volume`, `queue` and `add`. |
| AI | `ask`, `generate playlist`. Opt-in only. A preview never implies remote save |

With `--json` emit a version 1 object with `ok`, `data` or stable `error.code` and optional pagination. Commands distinguish accepted from confirmed playback. Errors use the same schema with sanitized text. No color or interactive prompt in JSON mode. Exit 0 success, 1 internal error, 2 invalid input, 3 dependency or capability missing, 4 authorization or confirmation required, 5 no session, 6 transient failure, 7 stale revision, 130 interrupted. Never silently launch a background player.

A future detachable session must release UI buffers, view caches, artwork and UI timers. Keep only active playback, bounded queue and private control. Exit when no playback or clients remain after a bounded grace period. No launch agent.
