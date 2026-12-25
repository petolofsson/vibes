# Product requirements

[BRIEF.md](../BRIEF.md) is authoritative. The app is **Vibes**. The requirements below describe planned behavior.

## Who should find it useful

A keyboard user on a modest laptop can find music, queue individual tracks and read along without losing their place. An SSH user can operate the player on the audio host without a desktop session. A listener who never configures AI gets the entire core journey without a model process, account prompt or background request from AI.

## Release requirements

Playback in Vibes is audio-only. For the Phase 3 preview, keep signed-in playlist browsing in Vibes and let the listener explicitly open a selected track in the official YouTube Music player. That external player manages its own account, playback and queue. Keep direct audio authorization separate. Initially, search only the YouTube Music catalog, including live recordings. Keep liked songs in scope. Defer general YouTube search and Liked videos until the music app is complete.

| ID | Outcome | Evidence required in [acceptance](acceptance.md) |
|---|---|---|
| P1 | Start offline with original deterministic fixtures, conventional keys, help, theme and safe exit. Setup explains missing dependencies and stays reversible. | T01–T04, T12 |
| P2 | Search pages, filter locally, visit album, artist and library, append two tracks, inspect lyrics and return exactly. Playback continues. | T02–T05, T10 |
| P3 | Play, pause, skip, seek and control volume. Preserve duplicate entries, order, repeat and shuffle. Recover into a paused session. | T05–T08 |
| P4 | Sign in with consent, browse a real library and stream authorized music. Expiry, unavailable media and disconnects produce actionable recovery. | T08–T10 and [service gates](feasibility.md) |
| P5 | Insulate playback from navigation, missing services, malicious data and disabled AI. Operate within measured [budgets](performance.md). | T03, T06–T13 |
| P6 | Install, upgrade and remove cleanly on [all four targets](platforms.md). Preserve user data unless deletion is requested. | T12–T13 |

The first working release depends on all six outcomes. The offline milestone exercises P1 and the fixture part of P2 with simulated playback. Include plain original lyrics for the journey. Require an honest unavailable state for a track without licensed lyrics. Synchronized features, additional discovery, external integrations and AI have separate [later milestones](../ROADMAP.md).

YouTube Music is the only streaming service through 1.0. [After 1.0](../ROADMAP.md#music-services-in-scope), the plan is to let listeners choose YouTube Music or Spotify during setup. Only the selected service supplies the library, search results, queue and playback. Spotify support and playlist import require a provider review.

## Proposed product boundaries

- Never imply that a plan, build, account tier, resolved URL or successful local test establishes live support.
- No always-running service, mandatory artwork, special fonts, compulsory activity sharing, embedded model or implicit installation. No Windows milestone.
- Changes to remote data must be intentional, scoped and previewed. No download or unapproved third-party lookup by default. Keep the provider name and account visible at consequential actions.
- The [gap matrix](reference-gaps.md) tracks feature scope. The [navigation contract](navigation.md) defines the primary journey. [Architecture](architecture.md) defines script behavior.

## Product name and command

The owner chose **Vibes** on 2026-12-12. Its first two letters nod to vi-style navigation, and the name is short to type. On 2026-12-25 the owner clarified the spelling. Write **Vibes** in sentences, headings and interface text. Keep the logo and the command lowercase, as in `vibes --demo` and `vibes doctor`. These commands work in the current preview. See the [player guide](../README.md) for the supported modes.

Neither spelling resolved on the review host. [Mistral Vibe](https://github.com/mistralai/mistral-vibe) uses `vibe` and [vibes.dev](https://cli.vibes.dev/cli) advertises a `vibes` command. Leave `vibe` as a possible user-defined alias. Check for executable and data-directory conflicts before installation. Never overwrite another tool. Package identifiers, trademark clearance and distribution are still open.

### Earlier Phase 0 suggestions

| Working option | Possible executable | Reason to consider |
|---|---|---|
| Lantern B-Side | `lantern-b` | Suggests finding a less obvious track |
| Needle Ferry | `needleferry` | Refers to moving between records and queues |
| Amber Refrain | `amber-refrain` | A musical phrase with a possible visual theme |

These original suggestions are retained for the research record. The owner selected Vibes instead.
