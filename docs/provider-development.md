# Developing a provider

The [Cargo workspace](../Cargo.toml) builds one player. The Spotify developer can work on sign-in and read access independently. The [provider decision](decisions/0003-providers.md) keeps YouTube Music as the only streaming provider in the player through 1.0.

## Where a change belongs

| Location | Responsibility |
| --- | --- |
| [vibes](../src/) | Application state, input, terminal rendering, settings, queue and local playback. The existing YouTube Music session still lives here. |
| [vibes-spotify](../crates/vibes-spotify/src/lib.rs) | Browser authorization, loopback callback, bounded catalog requests, fixed errors, Connect commands and the optional Web Playback SDK bridge. No terminal or player dependencies. |
| [Read-only checker](../examples/spotify/main.rs) | Consent, masked input, cancellation, fictional controller and read-only account checks. |
| [Streaming example](../examples/spotify_stream.rs) | Separate consent, a Connect device picker, optional browser audio activation, [catalog mapping](../examples/spotify/library.rs) and [shared terminal player](../examples/spotify/player.rs). |

The root package uses a development dependency. CI checks the normal player dependency graph and builds the Spotify crate independently to catch accidental reliance on the player's features. Both packages share a lockfile. Add provider-only dependencies in the provider manifest. Discuss changes to shared versions first.

## First contribution

Pick one agreed behavior, such as handling an empty playlist. Add a synthetic response and test its outcome in the provider crate. Keep signing in, selecting checks and exiting under the caller's control. Use fixed, safe failure text. Never commit data captured from an account.

```sh
cargo test --locked -p vibes-spotify
cargo test --locked --example spotify --example spotify_stream
cargo run --locked --example spotify -- --no-config
```

The first command needs local loopback for simulated browser callbacks. The demo has no network access. Follow the [terminal check](spotify.md#scope-and-evidence) before requesting review. Live checks require separate owner consent.

## Shared contract proposal

Both providers have catalog code today. The [next step](../plan.md) is to agree on one small search operation and its fixtures in an issue. Introduce a shared crate when both implementations can use it. Keep service IDs opaque and scoped to the selected provider. The caller supplies a request ID, cancels outdated work and ignores late replies. Search changes the visible results while preserving the playing track and queue.

Test both adapters against the same cases for empty results, missing fields, stale responses, cancellation and authorization loss. Keep catalog reads, transport and authentication separate. A capability should control which actions appear in the player. Keep credentials, HTTP types, terminal widgets and decoder details out of the shared contract.

The first extraction leaves the YouTube Music session in place. Move its catalog calls behind the agreed contract separately from terminal or playback changes. Provider integration, new permissions, persistent grants and Spotify playback each need owner review. Only the chosen provider may initialize or read its account data.
