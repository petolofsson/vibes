# Can Vibes show my YouTube Music Home?

**Phase 6.1 private preview · 2026-12-13 · Linux · ytmusicapi 1.12.4**

The [For You preview](authentication.md#personalized-music-home) uses a separate, explicitly supplied browser session. Offline tests passed. Live personalization remains unverified. We verified that the library can attach a supplied bearer header to a Home request. Whether YouTube Music would accept a Vibes Desktop token and return the right channel's recommendations remains unknown. We found no supported public API for that feed. Switching to a TV client has poor evidence for Home and would require another grant.

## Risk to listeners

**Owner direction · 2026-12-13** — Pursue ytm-player-style personalized Music Home. Explain the account risk on the login screen and let listeners decide whether to accept it. A future block of Vibes would be acceptable.

**Launch option · 2026-12-25** — Supplying `--music-home <FILE>` personalizes Browse, Related and automatic radio, including on a remembered login. The [sign-in screen](../src/ui/startup.rs) and CLI help warn about account suspension. Omit the option to keep Home public.

**What we found.** [TeamYouTube's enforcement notice](https://support.google.com/youtube/thread/269521462/enforcement-on-third-party-apps?hl=en) describes playback failures in third-party apps. The [ytmusicapi OAuth incident](https://github.com/sigma67/ytmusicapi/issues/813) documents rejected requests. Neither establishes an account suspension. We found no verified case of a listener suspended solely for reading Music Home via ytm-player or ytmusicapi and no reliable estimate of that risk.

**What remains possible.** [YouTube's terms for Sweden](https://www.youtube.com/static?template=terms&gl=SE&hl=en) restrict automated access with specified exceptions. Material or repeated breaches can lead to loss of YouTube access or suspension or termination of a Google account. [Developer policies III.D.7](https://developers.google.com/youtube/terms/developer-policies) require express permission for undocumented APIs. No such permission for Vibes was established. A read-only view still makes requests tied to the listener when it [reuses a browser session](https://ytmusicapi.readthedocs.io/en/1.12.4/setup/browser.html). Switching to a bearer token would leave the permission question open.

**Current boundary.** Listener consent and provider permission are separate. [ADR 0003](decisions/0003-providers.md) allows a user-supplied Music session for manual Browse reads, Related and automatic radio. Search queries, song choices and opened sections can be associated with the account. The [threat model](threat-model.md#phase-61--optional-signed-in-music-home) excludes automatic discovery, renewal and new credential storage. Audio resolution remains anonymous.

## Available reads with either Desktop scope

**Owner decision · 2026-12-13** — Keep Browse focused on YouTube Music. Exclude YouTube video ratings, channel subscriptions and Liked videos as sources of recommendations. The [brief](../BRIEF.md#playback) keeps Liked Music in scope if a music-specific source becomes available.

We checked ten GET methods in [Google's YouTube Data API discovery document](https://github.com/googleapis/google-api-python-client/blob/main/googleapiclient/discovery_cache/documents/youtube.v3.json), revision `20261204`. Both `youtube.readonly` and `youtube.force-ssl` cover those methods. No account data was queried.

| Music feature | Evidence for the existing sign-in |
|---|---|
| Music playlists the listener owns | [Owned playlists](https://developers.google.com/youtube/data/reference/rest/v3/playlists/list) and [their entries](https://developers.google.com/youtube/data/reference/rest/v3/playlistItems/list) are available. A saved mix may belong to someone else. [Item dates](https://developers.google.com/youtube/data/reference/rest/v3/playlistItems) do not establish when someone listened. |
| Personalized Home, Supermix and Discover Mix | No documented feed or music-specific mix lookup found. A successful response for an owned playlist leaves access to personal mixes unverified. |
| Liked Music, saved albums and the complete Music library | No documented Music library read found under either scope. The [Music library export](https://developers.google.com/data-portability/schema-reference/youtube) needs a [separate authorization flow](https://developers.google.com/data-portability/user-guide/configure-oauth). |
| Recently played songs and listening counts | No documented personal listening history or play counts found. [Watch history queries](https://developers.google.com/youtube/data/reference/rest/v3/playlistItems/list) return empty lists. |

## What the listener sees

[YouTube Music Home](https://support.google.com/youtubemusic/answer/13401025?hl=en) can use signed-in listening activity. [ytm-player at bcde51a](feasibility.md#personalized-home-in-ytm-player) gives its For You client a browser session and asks the service for Home. It does not have to download history or compute the rankings itself. That browser session is separate from the Google Desktop sign-in in Vibes.

Both apps call `YTMusic.get_home()`. In ytm-player, the same signed-in Music client can also fetch playlist and mix tracks (`services/ytmusic.py`, methods `get_playlist` and `get_watch_playlist`). The same client also serves ytm-player’s search, Explore, charts and song radio. In Vibes the [isolated helper](../src/youtube/catalog.py) opens a fresh client for each lookup and verifies the Music channel after opt-in. Look for **Music channel verified** at the bottom after a successful load. Both apps resolve audio anonymously by default in their private playback paths.

The [ytm-player changelog](https://github.com/peternaame-boop/ytm-player/blob/master/CHANGELOG.md#v100-2026-02-07) dates v1.0.0 to February 7, 2026. The [earliest retained source](https://github.com/peternaame-boop/ytm-player/tree/c762d9a511364705e3b6e8235a620e2ca6230ebf/src/ytm_player) already includes browser authentication and For You on February 10. Both remain in [v2.3.0](https://pypi.org/project/ytm-player/2.3.0/) from November 25. Release history cannot establish uninterrupted service or the rate of account suspensions.

| In Vibes today | Source | What can change the result |
|---|---|---|
| Playlists | [Rust Data API client](../src/youtube/api.rs), signed in | The verified channel and the playlists it owns |
| For You, signed-in Explore, Charts and their collections | Separate browser session matching the signed-in channel | YouTube Music chooses the shelves. Results stay in memory |
| Default Home, Explore, Charts | [Anonymous catalog](../src/youtube/catalog.py) | Public shelves, region and time. Refresh replaces the public snapshot, reusable for up to 24 hours |
| Discovery | Explore in the chosen Browse mode | Trending songs or new releases can look similar in both modes |
| Search | Music search in the chosen Browse mode | The query and the provider’s ranking |
| Related and automatic refill | Verified Music session with `--music-home`, otherwise anonymous | Current song for Related, up to five recent queue entries for radio |
| Lyrics | Anonymous catalog | Selected or queued songs |
| Top Picks and Radio | Selected Browse mode with one selected or playing song | Highlight a track in a playlist, open the section and click **↻**. Without a song Top Picks can use Home or For You and Radio asks for a selection |

Remembering a login renews access for the Rust client. It cannot change the identity of the separate catalog process. Repeating consent or clearing the cache is unnecessary for this symptom. The [current brief](../BRIEF.md#playback) keeps public groups as the default. The Desktop token stays in Rust.

## Evidence for one sign-in

1. **Google's public API.** The [old activities Home filter](https://developers.google.com/youtube/data/reference/rest/v3/activities/list) returns an empty response. The replacement filters describe channel activity. On November 19 the [YouTube API team](https://issuetracker.google.com/issues/587493045#comment2) confirmed the lack of a public personalized **video** Home feed even with consent. The team distinguished TV partner access from a general API. The [Music-specific request](https://issuetracker.google.com/issues/529369157#comment2) was referred to support. Neither response documents Music Home access.
2. **Bring an access token.** The [library's custom header mode](https://ytmusicapi.readthedocs.io/en/1.12.4/reference/api/ytmusicapi.auth.html) takes an existing bearer header without issuing or renewing the token. This rules out a client-side requirement to run the TV grant just to prepare the request. The [Vibes scopes](../src/youtube.rs) are `youtube.force-ssl` for the comments mode or `youtube.readonly` for read-only mode. We found no verified example of either returning personalized Music Home with a Desktop client. A successful playlist read establishes access to a different service.
3. **Ask the library for a token.** Its [OAuth guide](https://ytmusicapi.readthedocs.io/en/1.12.4/setup/oauth.html) specifies TVs and limited-input devices. The installed package requests `youtube` in this flow. [Google's platform rule](https://developers.google.com/identity/protocols/oauth2/policies) and [Desktop guide](https://developers.google.com/identity/protocols/oauth2/native-app) place browser-capable Linux CLI tools under Desktop. No evidence supports changing registration or broadening consent for Home.
4. **Provider permission.** [YouTube developer policies III.D.7](https://developers.google.com/youtube/terms/developer-policies) require express permission for undocumented APIs. Owner consent and a functioning token alone cannot establish that permission. No live credential experiment was run.

### Why the TV setup guide is insufficient

The [upstream incident, issue 813](https://github.com/sigma67/ytmusicapi/issues/813), distinguishes successful device login from a working Music request.

- On July 31, 2026 one developer reported that a token worked with the Data API while Music rejected it. On August 29 another developer on Arch Linux with 1.12.2 completed a fresh TV login and received HTTP 400 on authenticated Music requests. Neither tested our Desktop Home configuration.
- On September 1 the maintainer reported that the previously working TV approach appeared restricted. The [1.12.3 and 1.12.4 release notes](https://github.com/sigma67/ytmusicapi/releases) list no restoration of OAuth Home.
- On November 27 a contributor described partial success with a separate branch using the Data API and a TV backend. The contributor explicitly excluded **Home**, history and account info. This is a report about a fork, outside the installed release.

## Reproducible offline check

Run from the checkout with the [catalog interpreter](authentication.md#youtube-music-catalog). The commands below use the existing Linux fallback environment tested here.

```sh
p="$HOME/.local/share/uv/tools/ytm-player/bin/python"
env -i HOME=/nonexistent PATH=/usr/bin "$p" -I -B tools/check_home_auth.py
env -i HOME=/nonexistent PATH=/usr/bin "$p" -I -B tools/check_catalog.py
```

Both passed. The [Browse study](../tools/check_home_auth.py) blocks Python socket operations and intercepts prepared HTTP requests. It uses a fixed dummy value in a standalone library instance. The [catalog regression check](../tools/check_catalog.py) also uses simulated HTTP.

| Observed with synthetic data | What it establishes |
|---|---|
| Visitor setup carried no bearer header. Only the standalone client attached the fixture to the Home POST | The library can prepare that request without a device login or refresh token |
| The public and custom clients parsed the same simulated “Listen again” shelf identically | A plausible title, HTTP success or parsed rows alone cannot prove personalization |
| Public Home and its mix used separate anonymous requests | A public card sends no Music session to the helper |
| For You and its mix each checked the synthetic channel before returning a shelf or track | The signed-in path covers the follow-up mix lookup and reads the private pipe format |
| Synthetic default headers without a visitor ID worked. Top Picks followed a Home mix. Search, seeded picks and radio used signed-in calls | Session handling works with the pinned client’s visitor setup and manual query paths |
| Explore, Charts, Discovery, playlists, albums, artists and moods prepared signed-in requests after the channel check | These checks stop at the simulated transport. They establish the request path only |
| Signed-in Related and refill checked the channel first. Wrong, ambiguous or missing channels and a logged-out reply failed. Requests for unrelated features with session data failed | These cases cannot quietly return public results as For You |

These checks used no browser, real credentials, keyring, account, playlist cache or live Music requests. Separate Rust tests cover launches with and without the option, cache isolation and nested public and personal folder targets with identical IDs.

## Remaining verification

The [ordinary two-launch sign-in and audio test](../handoff.md#run-the-test) remains independent. No provider permission has been established or inquiry sent. No supported read-only Desktop route for personalized Music Home was found.

Only with express provider permission, the owner can compare a recognizable personal mix and a few of its tracks with the same channel in official Music, allowing for reorder and refresh. Refresh Explore, Charts and a song-based Radio station. Confirm the channel status on each fresh load. Check public Browse separately. Verify expiry, channel mismatch, cancellation and relaunch without silent substitution of public results. Record only outcomes and redacted error categories. A mismatch or an unverified channel leaves the feature unconfirmed.
