# Risk register

Reviewed 2026-12-13. Playback follow-up on 2026-12-21. Ratings are qualitative planning judgments. Owners describe responsibilities, without assuming staffing. Review at each phase boundary.

| ID | Likelihood / impact | Trigger | Mitigation and exit evidence | Owner / checkpoint |
|---|---|---|---|---|
| R1 | High / critical | No authorized audio-only service interface | [Phase 3 review](feasibility.md#phase-3-findings) found no public direct source. Restrict direct streaming to the authorized private preview until C4 passes. The [approved external player](decisions/0003-providers.md) has its own limitations | Product / before live playback |
| R2 | High / high | Catalog entities, Music library, scopes, attribution or retention cannot be represented | Verify C1–C3 and C5 independently. No substitution of video results for albums. Record entitlements and deletion tests | Provider / 3 |
| R3 | High / high | Stock distro mpv affected by advisories or missing private IPC | Qualify patched packages per suite, deny unwanted hooks and nested references. Prove containment and recovery on real hosts | Playback and packaging / 2–3 |
| R4 | High / high | Intel Mac lacks maintained mpv delivery or signing access | Test native archive, qualified dependency source and notarization with owner permission. Keep target unverified meanwhile | Release / 2–7 |
| R5 | Medium / critical | Credentials, signed URLs or history leave the process | Native vault, ephemeral option, private channel and allowlist redaction. Pass S2, S3 and S5 | Security / before secrets |
| R6 | Medium / high | Invalid state, duplicate writes or stale account replies | Transactional checkpoints, generation checks, read-back and rollback. Pass S4, S7 and T08 | Storage / 2–3 |
| R7 | High / high | TLS, SQLite, helpers or models exceed proposed budgets | Measure each profile, trim features and bound work. Record separate tree results and explicit trade-offs | Performance / every phase |
| R8 | Medium / high | Resize, Unicode or intercepted key loses cursor or traps the user | Stable anchors, ASCII actions and focus restoration. Pass T02–T05 over SSH and tmux | UI / 1 and 6 |
| R9 | Medium / high | Child stalls, audio route disappears or terminal stays raw | Independent shutdown, capped recovery and fault injection. Pass T07–T08 and S10 | Playback / 2 |
| R10 | High / high | Unlicensed lyrics, artwork, imported playlists, offline use or activity disclosure | Feature-specific rights and privacy review. Keep optional transfers off, require C6 and tested denial | Product / 4–5 |
| R11 | Medium / critical | Model acts on metadata or overspends | Limit tools and consent scope, validate candidates, require human confirmation and pass adversarial tests | AI / 5 |
| R12 | Medium / high | IPC impersonation, package tampering or unreviewed transitive license | Peer checks, locked artifacts, notices, provenance and supply-chain review. Pass S6 and S11 | Security and release / 5–7 |
| R13 | Medium / medium | Existing CLIs use [both command spellings](product.md) | Check package names, paths and storage namespaces before installation. Never replace another executable | Owner / 7 |
| R14 | Medium / high | Browser uses a different account, needs manual Play or omits track metadata | Disclose the external account and queue. Check for one matching track on each command and leave unrelated players alone. Test unavailable entries and multiple sessions on a real desktop | Playback / 3 |
| R15 | Medium / high | A second session replaces or clears a saved grant, or renewal reuses outdated consent | Verify agreement matching, seven-day expiry, concurrent changes and deletion with isolated accounts on Linux and macOS. See [sign-in](authentication.md#remember-a-sign-in) | Identity / 6.1 |

Phase 1 reduced R7 and R8 uncertainty for the small offline fixture. The [first run](performance.md#results) excludes media helpers and other operating systems. R9 remains open after an external signal timeout in the sandbox. Keyboard quit and direct host signal handling restored terminal settings. The [Phase 2 run](acceptance.md) exercised a real child on one Linux host.

Phase 2 reduced R3 and R9 uncertainty for the tested mpv package. Independent sessions, recovery after child loss and cleanup with an unresponsive child passed. Other packages, native device loss, suspend and macOS remain unverified. The [resource samples](performance.md#results) separate the decoder from core costs for R7. R6 still needs durable recovery tests. R1 and R2 remain open because local files exercise no provider permissions.

Phase 6.1 keeps R1, R7 and R10 open. The [reused resolver](performance.md#resolver-reuse-and-saved-audio) has a separate memory cost. Measure it alongside the core and decoder during sustained listening. The [optional audio cache](authentication.md#optional-audio-cache) stores unencrypted recordings and may enter backups. Keep it off by default, require permission and verify channel isolation, expiry and deletion before wider use. The [earlier Spotify report](phase-6.md#spotify-terminal-player) covers the browser build only. Verify Connect device selection and playback separately.

See [feasibility gates](feasibility.md), [threat scenarios](threat-model.md), [platform blockers](platforms.md) and [test IDs](acceptance.md).
