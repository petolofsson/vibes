# Workflow comparison

Reviewed public [overview](https://github.com/peternaame-boop/ytm-player#features), [keyboard and mouse guide](https://github.com/peternaame-boop/ytm-player/blob/master/docs/keybindings.md) and [command guide](https://github.com/peternaame-boop/ytm-player/blob/master/docs/cli-reference.md) on 2026-12-11. The web views of master can change. Claims below describe documented workflows only. The [separate playback review](feasibility.md#reference-playback) covers local implementation evidence. No code, history, assets or branding imported. The reference declares MIT. See [licenses](dependencies.md).

**Offline** identifies the subset exercised by the Phase 1 [workflow tests](../tests/offline.rs) and [command tests](../tests/cli.rs). The default demo simulates transport. [Local playback](../README.md#play-local-files-on-linux) is opt-in. **Deferred** has a proposed phase, **blocked** needs external evidence, **unsupported** has no planned route under the current constraints. A dash in the comparison means no claim established from the reviewed pages.

| Workflow | Reference observation | vibes status | Planned behavior or reason |
|---|---|---|---|
| Setup | Cookie discovery or manual headers | Offline · partial | [Readiness and configured keys](troubleshooting.md#service-availability) only. No browser scanning or raw credential entry |
| Secure login and account change | Account selection | Preview · C2 open | [Desktop login](authentication.md) confirmed on one account in read-only mode. Verify the default comments grant live. Synthetic renewal passed. Check [remembered sign-in](authentication.md#remember-a-sign-in) across two real launches |
| Search categories and pages | Filtered CLI search, search screen | Offline | Fixture albums, artists, tracks, playlists and pagination |
| YouTube Music catalog search | Music search, jump to album | Private preview · C1 open | [Grouped search](navigation.md#youtube-preview) covers songs including live recordings, albums, artists and playlists. Live verification remains open |
| General YouTube search | Mixed songs and videos | Deferred | Keep separate from YouTube Music search. Playback stays audio-only |
| Library, liked music, recent plays | Direct navigation | Local implemented · C3 open | [Local collections](local-library.md) include likes, favourites and recent plays. The [Liked Songs preview](authentication.md#streaming-library) reads up to 100 songs with separately authorized Music Browse |
| Playlist editing, likes and dislikes | Track actions, batch add, rating commands | Local implemented · Live blocked · C2/C3 | Local playlists and ratings persist with `--library`. Live edits and ratings require authority and ownership checks |
| History and listening stats | CLI history and statistics | Local implemented | Local library history and statistics cover 500 starts. The private streaming player can keep 200 starts on this device. Both are opt-in. Remote watch history unsupported through reviewed API |
| Home, charts, new releases | Browse shelves and chart regions | Private preview · C1 open | Dynamic public Home, Explore and Charts sections support refresh and reuse for up to 24 hours. [For You](personalized-home.md) enables signed-in Browse with session-only results. Verified offline only |
| Recommendations, radio, discovery mixes | Radio seeds and discovery actions | Private preview · C1 open | Top Picks, Radio and Discovery use the selected public or signed-in Music session. Local mixes stay offline |
| Public comments | Track discussion | Private preview · C2 open | [Public threads, comments and replies](authentication.md#public-comments) use the default login grant. Verify live access with consent |
| Movement and history | Counts, pane focus, forward/back | Offline | Conventional keys and stable row and scroll anchors |
| Filter, sort, multi-select | Marks persist when rows disappear | Offline | `/` filters until a song action. Choose all marks or matching marks before editing |
| Help, remapping and themes | Configured bindings, theme picker | Offline | Registry generates help and hints. F10 opens the menu and Settings |
| Mouse | Scrubbing, range marks | Offline | [Mouse controls](keybindings.md#mouse) cover navigation, lists, menus, playback buttons and the playlist picker. Ctrl-click toggles marks. Shift-click selects a range. Drag to seek or reorder Queue |
| Art | Cover controls | Deferred · 4 | Evaluate Kitty, Sixel and text fallback |
| Queue inspection | Queue view, current item navigation | Offline | Context view or overlay, independent IDs for repeats |
| Queue edits | Add, next, move, remove, jump by index | Local and demo | Append or play next immediately. Move, remove, undo and jump to current. No direct jump by index |
| Repeat, random, shuffle and lock | Repeat cycle, random pick and playlist shuffle lock | In-app playback · partial | Repeat and reversible shuffle have keys and responsive playbar controls. Playlist preferences and random pick deferred |
| Local transport and resume | mpv, seek, mute, resume | Local implemented | Playback, seek, mute, child recovery and opt-in paused queue recovery |
| Open a song in YouTube Music | External playback | Preview | [Browser handoff](authentication.md) from owned playlist entries. Linux controls require one matching desktop player. Live sound unverified |
| Direct live playback, free and paid tiers | Both account tiers advertised | Blocked · C4 | No tier support assumed |
| Prefetch and gapless | Both advertised | Private preload · Gapless unverified | Once the current song is buffered, prepare roughly 15 seconds per queued song within 8 MiB, next song first. [Silent streaming checks](performance.md#private-audio-transitions) measure decoder status. Check sample continuity separately |
| Speed, quality, normalization, sleep timer | — | Source dependent | [Playback settings](local-library.md#playback-settings) adapt to the active player |
| Lyrics, sync, follow, seek, transliteration | Timed display, scrolling, transliteration, fallback | Private preview · C6 open | Local files and [YouTube Music](authentication.md#youtube-music-catalog) support timed or plain lyrics. Verify live availability. LRCLIB remains deferred |
| Audio caching | Bounded local downloads | Blocked · C4 | No offline YouTube cache. Evaluate separately licensed media only |
| Local collections and crossfade | — | Local implemented · Crossfade deferred | Overlap requires mixing two decoded streams |
| CLI and diagnostics | Independent queries and running-session commands | Offline · partial | Versioned JSON, redacted doctor, fixture search and no-session errors. Control socket deferred to 5 |
| Detach and reattach | Running-session control documented | Deferred · 5 | Measure demand and resource release first |
| MPRIS, Now Playing, notifications | Native media controls | Deferred · 5 | Optional platform bridges with sharing controls |
| Spotify | Imports playlist metadata and matches songs on YouTube Music | Deferred | After 1.0. Review Spotify as an alternative provider at setup. Assess playlist import separately |
| Discord and Last.fm | Presence and scrobbling | Deferred · 5 | Off by default, require service and data permission |
| AI and editable generated playlists | — | Deferred · 5 | Capability-tested clients, verified IDs and confirmation |
| Windows and additional distributions | Wider packaging | Unsupported | Four initial release targets only |

Gate IDs refer to [feasibility](feasibility.md). Reclassify individual rows with test links as work lands.
