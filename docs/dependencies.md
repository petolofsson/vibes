# Dependency guide and license survey

Research dated 2026-12-11. No Cargo manifest, downloads, installations or dependency lock in Phase 0. Entries are candidate review versions, not a resolved or audited graph. Use [platform-specific floors](platforms.md) and recheck all transitive dependencies, current advisories, licenses and minimum compiler versions when resolving. There is no third-party implementation bundled in this package.

## Local diagnostics · 2026-12-14

The [player log](../src/diagnostics/log.rs) uses `time` 0.3.55 for UTC timestamps. It was already in [Cargo.lock](../Cargo.lock). The player now depends on it directly. The writer uses the existing rustix dependency and standard library channels. It needs no logging service.

## Optional YouTube Music catalog · 2026-12-13

The private [catalog helper](../src/youtube/catalog.py) uses a user-installed Python 3.10+ environment, [ytmusicapi 1.12.4](https://pypi.org/project/ytmusicapi/1.12.4/) (MIT) and its requests dependency (Apache-2.0, 2.34.2 here). The helper code ships inside the Rust executable. No Python packages are bundled, downloaded or needed to start the player. The [installation guide](authentication.md#youtube-music-catalog) covers the optional paths and consent. The package check covers the ytmusicapi version only. Review interpreter and transitive dependencies separately before distribution. Cargo checks do not cover Python. Live service stability, resource use and distribution permission remain unverified.

## Linux build options · 2026-12-12

The default `linux-dbus` feature enables the Linux desktop adapters below. Debian and Ubuntu need `libdbus-1-3` at runtime, even if the user never starts a bus. Arch's base image already included the library in [Phase 6 testing](phase-6.md#linux-images).

Use `cargo build --locked --release --no-default-features` for a Linux build without the libdbus dependency. The C toolchain is still needed for ring. Tokio still uses Mio internally. The offline demo, local playback, terminal input and read-only library remain available. Use a manual browser link for external playback. Both builds use the same mpv checks and login policy.

## Pre-Phase 6 diagnostics · 2026-12-12

The [timing collector](../src/diagnostics.rs) uses tracing 0.1.44 and tracing-subscriber 0.3.23 (both MIT). Formatting and standard library support are enabled. Default subscriber features, exporters and environment filters are off. Release builds strip debug tracing. The new lockfile entries are tracing-subscriber, sharded-slab 0.1.7 (MIT), lazy_static 1.5.1 and thread_local 1.1.10 (both MIT or Apache-2.0). The offline license check passed. The [profiling configuration](refactoring.md#verification-gates) keeps line numbers for sampled call stacks.

## Phase 5 local desktop controls · 2026-12-12

The [Linux MPRIS adapter](../src/desktop/linux.rs) uses Mio 1.2.6 (MIT) directly with `os-ext` and `os-poll`. Tokio already uses the same locked version. The adapter waits for readiness on the socket owned by libdbus. Only local playback with `--mpris` starts this worker.

## Phase 3 external playback · 2026-12-12

Default Linux builds use [dbus 0.9.12](https://crates.io/crates/dbus/0.9.12), [libdbus-sys 0.2.7](https://crates.io/crates/libdbus-sys/0.2.7) and the [pkg-config 0.3.34](https://crates.io/crates/pkg-config/0.3.34) build dependency. All three declare MIT or Apache-2.0 in their manifests. Link dynamically to system libdbus (1.16.6 here). Include the appropriate notices for the chosen licenses and review native packaging separately. No D-Bus library is bundled.

- Install pkg-config and libdbus development headers for the default build. Use `libdbus-1-dev` on Debian or Ubuntu and `dbus` with `pkgconf` on Arch. The demo and local playback without `--mpris` skip the bus.
- For automatic opening use a local graphical session, a user bus at `/run/user/<uid>/bus`, xdg-desktop-portal, its desktop backend and an HTTPS handler. Controls depend on Music track URLs and MPRIS capabilities. A manual browser link works without a desktop service. No extension, browser driver or playerctl required.
- Cargo audit covered 241 dependencies against 1,641 cached advisories. Offline deny passed with duplicate version warnings. Cargo bloat attributed about 140 KiB of release code to dbus. The external browser and desktop services need separate resource measurements.

## Phase 3 sign-in · 2026-12-12

The [Google adapter](../src/youtube/api.rs) uses reqwest 0.13.5 with default features disabled, Rustls 0.23.46, platform certificate verification and ring 0.17.14. The other new direct dependencies are base64 0.22.1, httparse 1.10.1, url 2.5.9 and zeroize 1.9.0. No browser bindings, cookies, automatic proxy selection or separate sign-in helper. Ring includes native crypto and requires a working C toolchain. Zeroizing owners reduce the lifetime of sensitive buffers. Copies inside parsers, TLS and host memory are outside that guarantee.

- [License rules](../deny.toml) add version-scoped allowances for [ring](licenses/ring-LICENSE.txt) and its [Apache](licenses/ring-LICENSE-BoringSSL.txt) and [ISC](licenses/ring-LICENSE-other-bits.txt) notices, [rustls-webpki](licenses/rustls-webpki-LICENSE.txt) and [untrusted](licenses/untrusted-LICENSE.txt) under ISC, [subtle](licenses/subtle-LICENSE.txt) under BSD-3-Clause and the [webpki root data](licenses/webpki-root-certs-LICENSE.txt) under CDLA-Permissive-2.0. Include all applicable notices again when packaging.
- Offline deny passed. Duplicate base64, syn and windows-sys versions remain visible. Cargo audit scanned 238 dependencies against 1,641 cached advisories with no findings. Recheck online before release. Machete found no unused direct dependencies. The release analysis attributed about 370.5 KiB of code to Rustls, 288.7 KiB to ring and 122.3 KiB to reqwest. See [measurements](performance.md#results).

## Phase 2 local audio · 2026-12-12

The `play` command uses an independently installed `/usr/bin/mpv`. Linux 0.42.0 was exercised with FFmpeg 9.1. The development host reported packages `mpv 1:0.42.0-3.1` and `ffmpeg 2:9.1-2.1`. The executable matched the installed package SHA-256 record. See [platform limitations](platforms.md) and [security review](../SECURITY.md). No helper download or redistribution. Volume smoothing uses mpv’s `af-command` and FFmpeg’s `asplit`, `aeval`, `volume`, `lowpass` and `amultiply` filters. The default demo remains independent of mpv.

Enabled Tokio process, Unix socket and I/O utility features. The lockfile adds bytes 1.12.2 and socket2 0.6.5. No direct dependency was added. Cargo audit scanned 140 dependencies against 1,641 advisories and reported no known vulnerabilities. Cargo deny passed with the existing duplicate syn warning.

## Phase 1 resolved graph · 2026-12-12

See [Cargo.toml](../Cargo.toml), [Cargo.lock](../Cargo.lock) and [deny.toml](../deny.toml). The tested release uses stable Rust 1.96.0. Direct dependencies from `cargo tree --depth 1` are Ratatui 0.30.2, Crossterm 0.29.0, Tokio 1.54.2, futures-util 0.3.34, Clap 4.6.10, Serde 1.0.230, serde_json 1.0.157, toml 1.2.3+spec-1.1.0, notify 8.2.2, rustix 1.1.6, unicode-segmentation 1.14.0 and unicode-width 0.2.3. Tests use insta 1.49.0, proptest 1.12.0 and tempfile 3.27.0. No media or external service runtime is required.

- The [file watcher](../src/settings.rs) uses notify 8.2.2 (CC0-1.0) with inotify 0.11.5 and inotify-sys 0.1.8 on Linux. Both Linux crates share the [ISC notice](licenses/inotify-ISC.txt). License exceptions in `deny.toml` apply only to these three versions. The macOS FSEvents backend needs native testing. The reader and starter writer use rustix with `fs` and `process`. Tokio’s `sync` feature provides the bounded change channel.
- `cargo audit` 0.23.0 reported no known vulnerabilities in 138 dependencies against 1,641 advisories. `cargo deny check` 0.22.3 passed advisory, ban, license and source checks. Its duplicate warning covers syn 2.0.119 and 3.0.10 from build-time macros. Keep it visible for dependency updates.
- Reviewed `cargo tree -e features`. `cargo machete` 0.9.1 reported no unused direct dependencies. Version 0.10.1 failed to build with this toolchain, so the workspace uses the older checker under ignored build output.
- `cargo bloat --release --crates -n 12` 0.12.1 estimated 47.0 KiB of code for notify in the analysis build. The largest contributions came from std, vibes and clap_builder. Rebuilt with stripping for the [recorded baseline](performance.md#results). The analysis tools are development-only.

## Rust application candidates from Phase 0

Propose Rust and Cargo **1.96.0** as the initial build floor, Edition 2024, plus a current stable CI lane. Verify on all target triples. Prefer a patched stable release and raise the floor if a selected crate requires it. This is a conservative test pin based on available tools. It is not a measured minimum. The initial prototype only needs UI, configuration, commands, diagnostics and fixture support.

| Component and candidate | License | Maintenance evidence and cost decision |
|---|---|---|
| [Ratatui 0.30.2](https://docs.rs/crate/ratatui/0.30.2) | [MIT](https://github.com/ratatui/ratatui#license) | June 2026 index, Rust 1.88. Start with `crossterm_0_29`. Avoid the full widget set, macros and layout cache until measured |
| [Crossterm 0.29.0](https://docs.rs/crate/crossterm/0.29.0) | MIT | April 2025 release in cache. Older release merits issue review. Check events, paste and event-stream support on Unix, no Windows-only extras |
| [Tokio 1.54.1](https://docs.rs/tokio/) | MIT | October 2026. Runtime, time, macros and sync first. Add process, I/O, signals and networking when required. Avoid `full` |
| [Reqwest 0.13.5](https://docs.rs/crate/reqwest/0.13.5) | [MIT OR Apache-2.0](https://github.com/seanmonstar/reqwest) | September 2026. Disable defaults. Opt into Rustls with explicit timeouts and redirect policy. Avoid automatic system proxy, charset and unused HTTP/2 features |
| [Rustls 0.23.40](https://docs.rs/crate/rustls/0.23.40) | [Apache-2.0 OR MIT OR ISC](https://github.com/rustls/rustls#license) | April 2026 index. Reqwest's Rustls feature selects AWS-LC and platform verification. Budget native compilation and crypto size. Verify one provider, roots and actual transitives |
| [Serde 1.0.230](https://docs.rs/serde/) and [serde_json 1.0.157](https://docs.rs/serde_json/) | MIT OR Apache-2.0 | December 2026. Derive only required fields, cap input before parse, stream larger lists |
| [rusqlite 0.40.1](https://docs.rs/crate/rusqlite/0.40.1) | [MIT](https://github.com/rusqlite/rusqlite#license) | June 2026. Native blocking API, isolate one worker. Start with system linking, no bundled SQLite or optional extensions. Check build against baseline headers |
| [SQLite](https://www.sqlite.org/copyright.html) ≥3.37.2 | Public domain | Proposed app floor from Jammy. libsqlite3-sys 0.38.1 metadata lists a 3.34.1 minimum feature. Restrict SQL to tested common functionality. Recheck system patches |
| [TOML 1.2.3+spec-1.1.0](https://docs.rs/toml/) | MIT OR Apache-2.0 | November 2026. Parse and validate via Serde, enable writing for migration. Avoid format-preserving editing until needed |
| [Clap 4.6.10](https://docs.rs/clap/) | MIT OR Apache-2.0 | November 2026. Measure generated help, color and suggestions. Keep accessible plain help |
| [tracing 0.1.44](https://docs.rs/tracing/) | MIT | December 2025. Review maintenance and filtering before selection. No payload logging, heavy default subscriber or exporter |
| [thiserror 2.0.21](https://docs.rs/thiserror/) and [anyhow 1.0.105](https://docs.rs/anyhow/) | MIT OR Apache-2.0 | September and November 2026. Typed domain errors, sanitized application boundary only. Avoid sensitive error chains |
| [unicode-width 0.2.2](https://docs.rs/unicode-width/) and [unicode-segmentation 1.14.0](https://docs.rs/unicode-segmentation/) | MIT OR Apache-2.0 | Locally cached manifests. Verify compatibility with Ratatui's resolved versions, CJK, emoji and combining sequences |
| [proptest 1.12.0](https://github.com/proptest-rs/proptest), [insta 1.49.0](https://github.com/mitsuhiko/insta), [Criterion 0.8.2](https://github.com/criterion-rs/criterion.rs) | MIT OR Apache-2.0, Apache-2.0, MIT OR Apache-2.0 respectively | Test and benchmark only. Isolate runner and plotting dependencies from shipped builds |

Dates come from the local Cargo sparse index. License checks used cached package manifests or the linked upstream declarations. Release activity is an indicator only. Offline caches may lag and do not prove a complete build graph. Review open security and platform issues before pinning. In particular validate Ratatui's adapter resolution, Rustls crypto build prerequisites, SQLite ABI and native keyring and media bindings before selecting those adapters.

## External runtime inventory

| Component | Reviewed baseline and license | Policy |
|---|---|---|
| [mpv](https://formulae.brew.sh/formula/mpv) | 0.42.0 or reviewed patched equivalent. Homebrew and [Arch](https://archlinux.org/packages/extra/x86_64/mpv/) list GPL-2.0-or-later AND LGPL-2.1-or-later | External executable for approved audio, never linked or redistributed by default. Inspect actual package, codecs and transitive runtime |
| [FFmpeg](https://ffmpeg.org/legal.html) | License varies by build and enabled components. Local package declares GPL-3.0-only | Count decoder libraries even without an ffmpeg process. No additional transcoder planned |
| [yt-dlp](https://github.com/yt-dlp/yt-dlp#licensing) | [2026.12.6](https://formulae.brew.sh/formula/yt-dlp) reviewed, upstream source Unlicense, PyInstaller bundles GPL-3.0-or-later. Current Python distribution documents Python ≥3.11 | No approved resolver minimum or runtime dependency for Vibes. Disable mpv's auto-resolver. Homebrew mpv can pull this package indirectly |
| [EJS](https://pypi.org/project/yt-dlp-ejs/) and [runtime matrix](https://github.com/yt-dlp/yt-dlp/wiki/EJS) | Solver Unlicense AND MIT AND ISC. Upstream minimum Deno 2.3.0 or Node 22.0.0, both MIT projects with additional notices | Excluded. A future permitted adapter must match solver and tool versions and use patched local runtimes. No downloaded execution |
| [ytmusicapi 1.12.4](https://pypi.org/project/ytmusicapi/) | MIT, Python ≥3.10 per project documentation | Excluded for [access and consent reasons](feasibility.md). No Python process in the planned core |
| [Workflow reference](https://github.com/peternaame-boop/ytm-player) | MIT | Public workflow documentation and a [read-only local review](feasibility.md#reference-playback). No copied material or dependency |

**Observed locally** — CachyOS x86_64. Rust and Cargo 1.96.0, mpv 0.42.0, FFmpeg 9.1, SQLite 3.54.1 and Node 26.15.0. yt-dlp and Deno were absent from PATH. `mpv --no-config --list-options` listed input-ipc-client and controls for configuration, autoplay resume, scripts, video and ytdl. `mpv --no-config --ao=help` listed PipeWire and PulseAudio. That initial inventory preceded the Phase 2 playback checks above.

The local package database reports installed sizes of 8.36 MiB for mpv, 51.86 MiB for FFmpeg, 17.03 MiB for SQLite and 57.23 MiB for Node. These figures describe individual host packages. They exclude other dependencies, say nothing about incremental installation or RSS and are not a benchmark of Vibes.

Before packaging, audit Cargo.lock for each build and target, generate notices from exact distributed artifacts including optional code and crypto, identify required source offers and preserve attribution. No project license chosen. Obtain an owner decision before external distribution.

### Optional remembered sign-in

Linux packages supporting `login --remember` should depend on the distribution's [secret-tool](https://manpages.debian.org/bookworm/libsecret-tools/secret-tool.1.en.html) at `/usr/bin/secret-tool` and document the need for an unlocked Secret Service provider. Debian and Ubuntu package the CLI as `libsecret-tools` and Arch ships it with `libsecret`. The current Cargo build uses the installed executable. macOS links the locked `security-framework` crate directly for [Keychain Services](https://developer.apple.com/documentation/security/keychain-services). Normal session-only sign-in needs neither a CLI nor a running keyring service.
