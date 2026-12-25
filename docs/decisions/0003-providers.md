# ADR 0003 · Provider and storage boundaries

**Phase 6.1 · Private YouTube playback · 2026-12-21**

The owner requested the playback improvements discussed in the comparison with YTM Player. Reuse the anonymous yt-dlp extractor within a login. Pass IDs through the pipe, never account credentials. Accept combined streams only as a fallback with video off. Keep the availability wait, one fresh link, bounded transfer retries and rate-limit stops. Skip up to four consecutive unavailable starts in the existing queue. Preserve entries for retry. A failed or truncated transfer cannot trigger radio.

The reference indexes explicit downloads. In Vibes a separate storage opt-in permits reuse of complete foreground audio-only transfers. Bind storage to the verified channel, quality and private playback agreement. Keep storage off by default and honor `--no-cache`. Renew private playback consent with revision `v5` or `v5-saved` when audio storage is enabled. Browser playback stays on `v2`. See [retention and deletion](../authentication.md#optional-audio-cache). These rules supersede the earlier blanket stop on failed starts and memory-only requirement for explicitly saved audio. Public distribution remains gated.

**Phase 6.1 · Browser playback by request · 2026-12-21**

The owner requested browser playback as a last resort for both services. This supersedes the earlier browser defaults for private builds. Offer the authorized Linux player for YouTube, including setup and saved-source launches. Require the existing agreement. The standalone Spotify playback test uses [Connect devices](https://developer.spotify.com/personal/documentation/web-api/reference/get-a-users-available-devices) and [device-specific controls](https://developer.spotify.com/personal/documentation/web-api/reference/start-a-users-playback) with separate permission. Keep the read-only experiment independent. A missing helper, device or failed command must never open a web player. Use `--browser-player` explicitly. Browser authorization and release gates remain unchanged.

**Phase 3 · Option B for playlists and C for playback for the owner preview · 2026-12-12**

Use [Google desktop OAuth](../authentication.md) and the YouTube Data API. Start with one login and an optional read of owned playlist names. Keep grant material in memory and request no write permissions. The system browser handles consent and separately opens music links at the listener’s request. The owner prefers to avoid controlling browser versions or importing cookies. Opening a playlist requests its entries in the same session. The owner confirmed the expected playlists and song order on one account. Wider library access and media authorization remain open. A provider agreement requires separate review. Future public builds should own the registration and remove the developer file setup from user onboarding.

The [owner's music-only decision](../../BRIEF.md#playback) supersedes the earlier video preview. Playback stays audio-only. Initial catalog search is limited to YouTube Music and includes live recordings. Never fall back to general YouTube search on an error or empty result. Defer general YouTube search and Liked videos until the music app is complete. Keep liked songs in scope pending a music-specific source.

Limit data requests to owned playlists and their entries. Preserve the supplied order, including mixed playlists. Show the uploader and a description excerpt if available. Avoid inferring songs, artists or albums from that text. Find operates on titles in memory. On expiry allow a fresh interactive sign-in with new consent and an empty view. Leave unattended renewal and persistent credentials out of this preview.

The review covers YouTube Music. The [owner decision](../../ROADMAP.md#music-services-in-scope) defers Spotify integration until after 1.0. Approval to investigate grants no access to accounts or media.

A catalog result does not confer playback, sharing or persistence rights. Make catalog reads, account authorization, library reads, stream resolution, lyric display, external sharing and writes separate capabilities, scoped to provider, account and resource. Fail closed on missing evidence. Use fake adapters in Phase 1 and authorized audio in Phase 2.

Prefer direct documented HTTPS endpoints over a permanent helper. Reject implicit extraction, copied browser credentials and background fallback. A future adapter must pass a separate terms, secret handling, supply-chain and combined resource review.

The owner approved an interim handoff to the official YouTube Music player on 2026-12-12. Preserve the registered read-only client. The adapter handles pagination internally and presents one continuous list. Only a selected entry can supply a validated track ID. The desktop receives a fixed music page URL. Keep browser sign-in independent and use desktop media controls only for an unambiguous match. No browser extensions, automation or direct streams. Closing Vibes leaves the external player alone. Review this boundary again before release.

Use native secret storage with an explicit ephemeral option and SQLite for permitted nonsecret state. Flat files are simpler for configuration but lack multi-record transactions and rich pagination. Keep credential material out of both. The cost is migration, account isolation and expiry testing. Remote persistence stays off until its lifecycle is proven. Reconsider per [capability gate](../feasibility.md).

### Private adapter · 2026-12-12

The owner requested an independent resolver for private listening. [Revision 8](../../BRIEF.md#playback) keeps the external default. An explicit option and permission confirmation isolate the private experiment. Keep account tokens in the API client, send only a selected track link to a short-lived anonymous resolver and pipe bounded audio into mpv. No browser cookies or implicit fallback. No permission inferred from noncommercial use. The [live and distribution gates](../feasibility.md#capability-gates) remain open.

### Phase 5.5 · Spotify exploration · 2026-12-12

The owner moved a [standalone experiment](../spotify.md) before Phase 6. Keep shipping integration after 1.0. Use a Cargo example with a fictional terminal controller and separate opt-in read-only checks. Spotify owns device selection and real audio. The [provider review](../feasibility.md#spotify-feasibility) leaves combined services, required branding and cover display, secret delivery to Soloist and unauthenticated control unresolved. No automatic download, local control socket, token sharing, cross-service transfer or permission to publish.

### Phase 6 · Catalog queries and comments · 2026-12-13

The owner requested working song search, Top Picks, Radio, Discovery and comments. Keep local filters separate. The [private catalog experiment](../authentication.md#youtube-music-catalog) uses the anonymous ytmusicapi client only with express permission. Do not import browser state or forward OAuth credentials. Recommendations use public shelves or a selected track. There is no personalized account feed or implicit autoplay. Validate live service availability and permission separately before release.

**Revision 30** — The owner chose the [public comments grant](../authentication.md#public-comments) for normal login. This supersedes the earlier read-only default. Show the scope warning before authorization and request only `youtube.force-ssl`. Keep `--read-only` for `youtube.readonly` and private session notes. Check the returned scope exactly. Limit writes to individually reviewed posts and leave playlist changes local. No permission for live test posts or public distribution follows from implementation.

Visible Lyrics uses the anonymous catalog helper after private audio consent or catalog consent. Send only the current song ID, discard stale replies and keep up to eight results in session memory. Prefer timed lines, accept plain text and leave local files available without authorizing the helper.

### Phase 6 · Open Playlists on sign-in · 2026-12-13

The owner requested direct access to playlists and faster browsing. The [consent notice](../../src/youtube/session.rs) now covers loading the collection on sign-in and preloading a first batch for the highlighted playlist. This replaces the extra confirmation on Home. Reuse complete lists for the session and recent catalog results for five minutes. The [preload limits](../architecture.md#phase-3-sign-in-preview) bound quota and memory use. The later private cache decision below supersedes session-only playlist storage. Credentials, playback state, search and edits remain session-only.

### Phase 6 · Private cache and continuous playback · 2026-12-13

The owner requested quick returns to Playlists, gradual updates and related songs after the queue ends. This private preview permits one replaceable metadata snapshot after disclosure and a fresh channel lookup. [Storage and deletion](../authentication.md#playlist-cache) cover account switches, local removal and expiry. The [YouTube API data policies](https://developers.google.com/youtube/terms/developer-policies) require lifecycle review before distribution, including revocation outside the app and inactive installations. Expired snapshots are discarded at access. No background service runs while the app is closed.

Use a single atomic JSON file for the bounded snapshot. Reading all saved metadata at once and rewriting it on checkpoint trades some I/O for a simple replace and clear operation. Serialization and file operations run off the UI thread. The 24 MiB file limit allows a temporary replacement within the 50 MiB metadata budget. Keep SQLite as the intended storage for indexed queries and durable multi-record state. Measure peak memory and write amplification on large libraries before expanding storage.

[Playlist metadata](https://developers.google.com/youtube/v3/docs/playlists) provides count and ETag hints. The [entry list API](https://developers.google.com/youtube/v3/docs/playlistItems/list) accepts page tokens or specific item IDs and has no changes-since filter. Use a five-minute collection cooldown and avoid rescanning unchanged lists on every login. Compare ordered occurrence IDs in changed lists and request missing snippets in groups of up to 50. Check for same-size changes on open after a day. An ID scan still costs API calls. Stop on quota errors and publish only complete results.

The local ytm-player comparison covered `ui/pages/library.py`, `services/cache.py`, `services/stream.py`, `app/_playback.py`, `services/ytmusic.py` and `services/queue.py` under `src/ytm_player`. It loads more rows in the background, reuses stream lookups and also has an audio file cache. Keep Vibes storage limited to playlist metadata. Adopt its early radio lookup, recent queue seeds and duplicate suppression. Use the existing anonymous helper under the private preview consent. Only natural completion advances to a prepared song. Failure or Stop cannot trigger resumption. Revision 17 resolved each stream when its song became current.

### Phase 6 · Responsive playlists and playback · 2026-12-13

Revision 18 adopts two more behaviors from the local ytm-player checkout. Its `src/ytm_player/ui/pages/library.py:176–279,337–362` displays a first batch of up to 300 and appends the remaining songs in a worker. Its `app/_playback.py:164–211,740–907` prepares upcoming audio and can reuse downloaded tracks. Its `services/stream.py:310–354,485–690` reuses a resolver instance, shares lookups and checks expiry.

Show the first available batch of up to 50 entries from the signed-in API. Keep the player interactive and extend only a matching, unedited queue. Abandon stale navigation, keep partial lists in session memory and retry failed continuations only on explicit reopen. The initial collection on a cache miss and an unopened Add destination still need a complete read.

Keep the resolver isolated. Recheck the protected executable on each fresh lookup and reuse version verification for the same installation during one login. After private preview consent and actual playback, prepare at most one next link. Share work on skip or advance, bound the memory cache and discard it at sign-out. No credentials enter the resolver. No audio files or signed links go to disk. A cold selection still pays for process startup, service response and buffering.

### Phase 6 · Manual mix refresh · 2026-12-13

Revision 20 limits the earlier five-minute catalog rule to song searches. Switching sections changes the selected song, which previously caused repeated helper calls. Reuse the newest successful manual list for each section within one signed-in session. Keep the existing list, row and text limits. The playlist snapshot excludes these results.

Refresh is explicit and cancellable. Reuse the original seed unless the listener entered from a playlist or search with an available song selected. Switching mixes never triggers a new fetch of an already loaded section. Automatic queue continuation keeps its own request and result path.

### Phase 6 · Interrupted audio · 2026-12-13

Revision 22 follows a review of the local ytm-player checkout at `bcde51a`. Paths here start at `src/ytm_player/`. Its library uses browser authentication (`services/auth.py` and `services/ytmusic.py`). Streaming defaults to anonymous resolution, with optional cookies (`services/stream.py:46–89,247–275`). Its player hands the URL to libmpv, configures persistent requests of up to 10 MiB and matches the signed IP family (`services/player.py:143–166,296–331,718–753`). On a stream failure it checks ownership, clears cached links and retries the current song once (`app/_ownership.py:176–217` and `app/_playback.py:402–457`).

In Vibes the former “Audio stream interrupted” message covered read errors, a short response, timeout and pipe failures. Google session expiry has its own exit path in `src/youtube/session.rs`. Keep the existing Google consent for playlists and optional comments and anonymous resolution for the private audio preview. Changing sign-in would leave the reader's first-error behavior intact.

Use bounded requests and connection reuse in the [Rust reader](../../src/youtube/direct/transfer.rs). Retain the file-only decoder and existing memory limits. Continue the same stream once at the first missing byte. For a moved or expired link or failed continuation, ignore any redirect destination, evict the affected song's link, close the previous decoder and allow one fresh resolution. A new stream always starts at byte zero and uses the existing forward seek to restore the position. This can take time and repeat data transfer. Another user selection cancels recovery. Keep the queue stopped on terminal failure. See the [verification record](../phase-6.md#interrupted-audio).

### Phase 6 · One streaming provider at setup · 2026-12-13

[Revision 23](../../BRIEF.md#roadmap) keeps YouTube Music as the sole streaming service through 1.0. Spotify is the only planned alternative. Once available, setup should let the listener choose one provider. Only that provider may start a session, access its cache, load the library, search, fill the queue or control streaming playback. Keep local audio and the offline demo independent.

The [standalone Spotify experiment](../spotify.md) stays separate. The proposed setup still needs [provider review](../feasibility.md#spotify-feasibility) before release. Evaluate playlist import separately from playback. The reference player's `services/spotify_import.py` searches YouTube Music for matches and creates a playlist there. It does not play Spotify audio.

### Phase 6.1 · Related and public replies · 2026-12-13

With catalog permission, the visible Related tab requests anonymous recommendations for the active song. Ignore the seed track, cache successful lists for this session and match queued recordings by provider ID. Never replace the listener’s current playlist or manual mixes.

[Revision 33](../../BRIEF.md#playback) supersedes the separate public posting confirmation. The owner chose one explicit **Submit ›** action for comments and replies. Verify the posting channel before opening the draft and bind it to the song and optional top-level comment. Reject changed destinations. Attempt a submission only once. Keep `--read-only` notes private. Use fixtures to test writes. A live test would publish under the listener’s channel and requires separate permission.

### Phase 6.1 · Public sections and remembered sign-in · 2026-12-13

YouTube Music supplies Home, Explore and Charts through the anonymous catalog helper. Use returned sections containing supported songs or collections. Avoid invented personalized rows or sharing the Google grant with the helper. Cache public groups for up to 24 hours in the existing channel-bound seven-day snapshot. Keep open folders session-local.

Only explicit `login --remember` requests offline access. Check the saved grant in Secret Service or Keychain before rendering sign-in. Bind the prior agreement to the client, scope, enabled features and notice revision. Resume directly into Playlists only after Google accepts the grant. Limit reuse to seven days even if rotated. Keep the one-hour foreground boundary. Treat local logout, metadata deletion and provider revocation as separate operations. See [the setup guide](../authentication.md#remember-a-sign-in).

## Phase 6.1 · Optional For You · 2026-12-13

The owner selected ytm-player's signed-in Music Home approach with a risk warning at login. Revision 39 adds a narrow exception to the anonymous catalog decision for a private experiment. With an explicitly supplied ytmusicapi browser session and fresh consent, replace public Home with For You and use that session for its playlist and mix cards. Check channel identity for each request. Preserve the existing Google login, anonymous search, Explore, Charts, lyrics, radio and playback boundaries. Keep the feed in session memory only. Do not copy ytm-player code, discover browser profiles, renew browser sessions or save new credentials. Listener consent does not confer provider permission. Live testing and distribution remain separate decisions.

## Phase 6.1 · Signed-in Browse · 2026-12-13

Revision 40 extends the optional Music session to all listener-initiated Browse reads, matching the scope requested after the Home-only preview. Include Search, Top Picks, Radio, Discovery, Explore, Charts and nested collections. Keep the existing explicit file option and per-login risk decision. Retain the isolated per-request helper and channel check. No signed-in background reads, new storage or silent public fallback. Preserve public Browse as the default. The provider chooses the results and some feeds are regional. Provider permission remains necessary.

## Phase 6.1 · Hybrid access · 2026-12-13

The owner confirmed the hybrid approach. Keep desktop OAuth and the YouTube Data API for channel checks, owned playlist reads and authorized public comments. Use `ytmusicapi` for Music discovery and lyrics under the limits above. This keeps the Google grant out of the Music helper while supporting personalized Browse. The relative risk of account suspension is unknown. Playlist additions remain [session-only](../navigation.md#add-to-a-playlist).

## Phase 6.1 · Private resolver selection · 2026-12-14

A system update left a different yt-dlp version ahead of an existing compatible installation. Keep the two fixed [resolver paths](../authentication.md#private-audio-preview) and the exact 2026.12.06 pin. Check protected candidates in system-first order with an empty input and the isolated version command. Send a track only to the verified installation. Never switch tools after sending a track or when cancelled.

Use the same selection for the explicit offline audio check and the first fresh lookup. During playback reuse a successful choice only while its protected path, device, inode and change time still match. Doctor and ordinary login checks remain passive. No package changes or additional search paths.

## Phase 6.1 · Provider workspace · 2026-12-16

Keep the Spotify read-only experiment independently testable in `vibes-spotify`. The standalone terminal example consumes it through a development dependency. CI checks that the player builds without Spotify and the Spotify crate builds without the player or terminal UI.

The owner agreed to start with a [private tester check](../../INSTALL_SPOTIFY.md). After reviewing the results, define one [shared search operation](../provider-development.md#shared-contract-proposal) and test cases for both providers. Move YouTube Music catalog reads behind that interface incrementally. Keep playback, credentials and provider-specific permissions separate. The existing decision to defer Spotify integration into the player until after 1.0 still applies.

## Phase 6.1 · Private Spotify streaming test · 2026-12-16

The owner requested an audible test without the Spotify desktop app. The separate [streaming example](../../examples/spotify_stream.rs) uses a dedicated grant and the [Web Playback SDK](https://developer.spotify.com/personal/documentation/web-playback-sdk) in a browser tab. The [Spotify host](../../examples/spotify/player.rs) uses the shared signed-in Ratatui player, input handling, grouped search pages, queue and playback timeline. The [catalog adapter](../../examples/spotify/library.rs) maps Spotify tracks, playlists, albums and artists to local rows. The SDK tab receives playback commands, reports device state and timing over loopback and [starts the chosen track on its own device](https://developer.spotify.com/personal/documentation/web-api/reference/start-a-users-playback) after explicit activation. Keep the original checker read-only and the production player independent of Spotify. The owner reported a [successful tester run](../phase-6.md#spotify-terminal-player). The next step is to agree on a [shared search contract](../provider-development.md#shared-contract-proposal).

## Phase 6.1 · YouTube Music renewal and listening data · 2026-12-17

For the owner preview, the one-hour cap applies to each access token. A remembered session may obtain another token under the same agreement and original grant deadline. Recheck scope and channel, keep quota counters and update subsequent requests only. A missing grant leaves the existing token to expire. Rejection or a different channel ends the session. A complete login frame replaces the expired player. Share three delayed retries between connection and transfer failures for each playback attempt, with one fresh link and no retry on rate limits.

**Reliability follow-up · 2026-12-18** — During in-session renewal, share two delayed retries between failure to establish the connection and network failure during the read-only channel check. Reuse an issued token for that check. A response timeout can hide a completed refresh-token rotation, so never repeat an ambiguous exchange. Keep the existing access deadline for the entire operation. Snapshot credentials when starting each new read, including a retry or the next page. Keep writes single-attempt.

**Private playback recovery · 2026-12-18** — The owner reported both denied and moved links. A failed next-song preload invalidates only its matching link. The existing single foreground refresh bypasses the link cache. For a redirect or a 403 or 410 without evidence of expiry, prefer M4A after WebM and WebM after an MP4 MIME hint. Fall back to the original format if it is the only one available. Keep the same track, quality setting, anonymous client, validation and retry budget. A fresh stream starts at byte zero and seeks to the confirmed position. A provider refusal can still stop playback. Keep preload limited to one song because a playlist of partial buffers adds requests and memory without ensuring access to the rest of each track.

**One media redirect · 2026-12-18** — The owner confirmed that some tracks still redirected after a fresh lookup and approved one verified Google media redirect for the same audio. This supersedes the earlier blanket refusal for the initial foreground audio request only. Keep automatic redirects disabled. The [reader](../../src/youtube/direct/transfer.rs) must verify a single absolute HTTPS media URL and matching recording, format and expiry before connecting. Recheck public DNS, pin addresses and validate the TLS peer independently. Share one redirect across all retries and resolutions. Ignore redirect bodies and never forward credentials, referrers or previous headers. The [threat model](../threat-model.md#phase-3--private-playback-adapter) records the remaining limits.

Pull the collection again every 30 minutes while using the cache, respecting the existing budget. Allow manual refresh at both playlist levels. Read Liked Songs only on demand through signed-in Browse. Never submit playlist changes, ratings or history. The [streaming library](../authentication.md#streaming-library) stores minimal song records under separate, default-off queue and history settings. Use the private playlist snapshot and its original lifetime. Recheck the channel before restore. Require explicit playback after restoring the queue. Live authorization, retention review and extended listening remain open.

**Private queue preloading · 2026-12-19** — The owner approved [sequential playlist intros](0002-audio.md#phase-61--buffered-listening-and-queue-intros--2026-12-19). This supersedes the one-song restriction. Disclose requests across the queue before consent. Require a fresh private audio agreement (v4). Browser playback stays on v2. Never prepare audio on sign-in or browsing. During playback the next ID can resolve early within the ten-minute window. A full song allows preparation across the active queue. Retain up to 72 validated links in RAM for at most 15 minutes, allowing 64 prepared songs and eight additional links. Keep the one-minute expiry margin, foreground-only redirect validation and five-minute background failure cooldown. Intros cannot guarantee permission or availability for continuation.

**First selection · 2026-12-20** — After private audio consent, the signed-in player can run the isolated local version check while waiting for the first song selection. Share an unfinished check with that selection. Remember only a successful installation for this login. Recheck protected paths and file identity on each fresh lookup and keep foreground verification available after a failed check. The probe takes empty input. No media or song IDs are requested while browsing. This changes when version verification runs for private audio only. Doctor and browser-only login remain passive.

**Audio readiness and refusals · 2026-12-21** — The installed ytm-player 2.3.0 checks the selected format’s availability time before playback. The [Vibes resolver](../../src/youtube/direct/resolver.rs) now reads that time with the URL, waits up to 30 seconds before either playback or preloading and stops on a longer delay. A missing time defaults to immediate use. On a 403 without known expiry, prefer an untried rendition across the two supported audio containers. Remember the most recent denials for that song for up to five minutes in session memory. Keep the existing single fresh lookup, rate limit handling, anonymous audio requests and explicit retry after failure. The [fixed diagnostic codes](../troubleshooting.md#reading-signed-in-player-errors) distinguish repeated and different formats without logging identifiers.

### Phase 6.1 · Info preloading · 2026-12-23

The owner approved preparing Lyrics, public comments when enabled and Related for the playing song, plus lyrics for the next queued song. This supersedes the visible-tab restriction during consented in-app playback. Keep browser reads on demand and Queue local. Use the anonymous catalog for lyrics and recommendations. Public comment reads use the authorized account and quota, so require a fresh in-app agreement. Read replies only on opening a thread. Keep results bounded to the session and protect active reply targets from refresh.

### Phase 6.1 · Mid-song recovery · 2026-12-23

The owner reported two audio link refusals mid-song and resumed successfully by pressing Play. Automate that retry once. This amends the December 21 limit of one fresh lookup only when both links return 403 without known expiry and the decoder has reported progress. Wait two seconds plus jitter before the final lookup. Keep the existing format preferences, retry limits for transport failures, playback position and pause state. Stop and Skip cancel recovery. A further refusal leaves the queue in place for manual retry. Rate limits remain terminal.

## Phase 6.1 · Confirmed playlist additions · 2026-12-23

The owner chose persistent additions to owned YouTube Music playlists through Ctrl+A and `vibes add`. Automatic sync remains read-only. Recheck ownership and duplicates before review. Use the existing default Google grant for [playlistItems.insert](https://developers.google.com/youtube/v3/docs/playlistItems/insert) after explicit confirmation in the player. Update the agreement for that grant. Require a separate **Add again** action for duplicates. Keep read-only sessions free of edits and keep the optional Browse session out of writes. Report partial saves and never automatically repeat an insert.

## Phase 6.1 · Remember me · 2026-12-24

The owner approved an opt-in checkbox and automatic return through plain `vibes`. This revises the [December 13 launch rule](#phase-61--public-sections-and-remembered-sign-in--2026-12-13). Click **Remember me** or use the pause binding before agreeing. Only a checked agreement requests offline access. A successful keyring save or restore enables automatic lookup through a separate private preference. Source selection still stores only the source name. A missing or mismatched grant on automatic return leaves the box unchecked. Explicit login keeps `--remember` for direct lookup and preselection. Preserve the existing permission checks and the seven-day limit regardless of Google's publishing status. See [Remember a sign-in](../authentication.md#remember-a-sign-in).

**Upgrade from earlier builds.** An existing grant may predate the preference. On the local Linux desktop with D-Bus support, allow plain startup to check Secret Service metadata only when the preference is absent and the trusted last source is YouTube. Require exactly one unlocked Vibes item and no locked matches. Skip service activation. A disabled or unreadable preference blocks automatic lookup. Require the normal agreement and refresh checks before recording the preference. Other builds can restore it through `--remember`. Keep `--no-config` out of automatic lookup and opt-in writes.

## Phase 6.1 · Confirmed playlist removal · 2026-12-24

The owner requested removing songs from YouTube Music playlists. Offer the song menu on owned playlists with the default editing grant. Recheck ownership and the exact playlist item before showing the channel, playlist, song and current position. Require an explicit Remove action. Use [playlistItems.delete](https://developers.google.com/youtube/v3/docs/playlistItems/delete) once for that occurrence. Keep duplicates, the queue and playback intact. Update the editing agreement and leave read-only grants unchanged.

## Phase 6.1 · Personalized recommendations · 2026-12-25

The owner requested personalized recommendations wherever possible. Revision 97 extends the optional Music session to Related and automatic radio under **Personalize**. This supersedes the earlier anonymous-only rule for those two reads. Keep **Browse only** on the existing confirmation key. Omission of `--music-home` or choosing **Public Browse** keeps the public catalog. A remembered Google grant never enables either signed-in option.

Disclose background song IDs at every choice. Keep the existing playback, catalog and radio checks. Verify the channel for each signed-in lookup and fail without a public retry. Preserve each station’s ranking when mixing personal recommendations from up to five recent queue entries. Lyrics and audio remain anonymous. See [the login choices](../authentication.md#personalized-music-home) for the provider permission requirement and account risk.

## Phase 6.1 · One Music session per launch · 2026-12-25

Revision 98 supersedes the separate recommendation choice. The owner requested automatic personalization wherever supported. Providing `--music-home <FILE>` opts that launch into Browse, Related and automatic radio even on restoration. Omission keeps those reads public. Keep the provider warning, per-request channel checks and separate permission for browser catalog access. Keep lyrics and audio resolution anonymous. Never discover or remember the file automatically.

## Phase 6.1 · Background playlist additions · 2026-12-25

Revision 103 changes the timing of the 23 December addition checks. The owner requested a Save prompt on choosing a destination and no loading screens after confirmation. Start the channel lookup in the picker. After Save, process additions in order within the signed-in session. Verify ownership, title and duplicates before writing. Keep the separate **Add again** confirmation for duplicates, report partial results and never replay an uncertain write. Removal keeps its existing review order.
