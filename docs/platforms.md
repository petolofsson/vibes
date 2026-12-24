# Platform and packaging matrix

Research snapshot on 2026-12-11. These are **proposed minimum test environments**. Exact OS and package lines are planning inputs. Use security-patched point releases. The oldest working combination is unverified until real installations and audio tests pass. No Windows target.

The [development checks](performance.md#results) ran on CachyOS x86_64. The Phase 2 player requires Linux procfs, an approved system mpv path and a release version of at least 0.42.0. Older backports are currently rejected. macOS needs a separate reviewed way to deliver private local media to the decoder. Native installation, login, audible output and media keys remain unverified across release targets.

| Development host | Build | Install | Login | Playback | Media keys |
|---|---|---|---|---|---|
| CachyOS x86_64 · mpv 0.42.0 · FFmpeg 9.1 | Rust 1.96 release | Temporary Cargo install, reinstall and removal passed | [Owner confirmed sign-in, playlist names and entry order on one account](acceptance.md). Denial, details, local Find, retry and expiry recovery tested with fixtures | Owner heard local and private preview audio and confirmed external handoff. Silent background jobs passed | External player and local MPRIS controls passed on private buses. Hardware controls and desktop routing unverified |

[Phase 6 Linux image checks](phase-6.md#linux-images) passed for Ubuntu 22.04, 24.04 and 26.04, Debian 13 slim and Arch base on amd64. Both executables were built on Ubuntu 22.04. The CachyOS build required a newer glibc. Container CLI results are recorded separately from the native ledger below.

## Linux preview · 2026-12-24

The [archive and Homebrew formula](../README.md#try-it) target Linux x86-64 with glibc 2.35+ and `libdbus-1.so.3` (`libdbus-1-3` on Debian and Ubuntu). Audio additionally requires Linux procfs and a trusted system mpv 0.42+ at `/usr/bin/mpv`. Check the installed version before a listening test. The [container and Homebrew results](phase-6.md#linux-preview-1) cover offline installation and startup. Native desktop checks remain open in the [ledger](#compatibility-ledger).

## macOS today · 2026-12-24

The [macOS 15 CI job](https://github.com/petolofsson/vibes/actions/runs/51492594933/job/159131804614) passed the offline workspace tests and Clippy at `af1fc73` and [again at `09a950e`](https://github.com/petolofsson/vibes/actions/runs/51494727858). A source build can explore the silent demo. The app has macOS configuration and cache paths and a native Keychain implementation. Live sign-in and grant restoration on a Mac still need testing.

Both local files and in-app YouTube playback require the [Linux audio backend](../src/audio/source.rs). It checks a system mpv executable and passes open files through Linux procfs. Installing mpv with Homebrew alone cannot enable playback on a Mac. [Browser handoff](../src/youtube/external.rs) falls back to manual links. [Second-terminal playback commands](../src/control.rs) and desktop media controls require Linux. Neither Mac architecture has a verified player package.

## Remembered sign-in

Linux uses the system `/usr/bin/secret-tool` and an unlocked Secret Service provider. Include this dependency in [packaging checks](dependencies.md) for builds offering remembered login. macOS uses the native login Keychain. Test locked, missing and expired grants on each platform. The owner confirmed [both launches](phase-6.md#two-launch-check) worked on CachyOS with `--remember`. Live grant rotation, expiry and native macOS checks remain open. Session-only login works without a saved grant.

## Deployment candidates

| Target and CPU | Floor or test lanes | Distribution packages observed | Delivery and verification |
|---|---|---|---|
| macOS arm64 | 15.0 deployment target, patched 15, 26 and 27 | [Homebrew mpv](https://formulae.brew.sh/formula/mpv) 0.42.0 with Apple Silicon bottles | Formula and signed archive. Check Keychain, Core Audio, sleep, media commands, Now Playing and Gatekeeper |
| macOS x86_64 | 15.0 deployment target, patched 15 and 26 on supported Intel hardware | No new Intel bottles per [Homebrew tiers](https://docs.brew.sh/Support-Tiers) | Native signed archive essential. Test formula separately and qualify a trusted Intel mpv build. Dependency supply unresolved |
| Ubuntu amd64 | 22.04 LTS · glibc 2.35 | mpv 0.34.1, SQLite 3.37.2 | Build oldest Ubuntu .deb in Jammy. Verify actual symbol versions and PulseAudio path |
| Ubuntu amd64 | 24.04 LTS · glibc 2.39 | mpv 0.37.0, SQLite 3.45.1 | Test upgrade, removal, PipeWire and PulseAudio |
| Ubuntu amd64 | 26.04 LTS · glibc 2.43 | mpv 0.41.0, SQLite 3.46.1 | Test clean install and LTS upgrade with fresh dependency resolution |
| Debian amd64 | 13.0 trixie · glibc 2.41 | [mpv](https://packages.debian.org/trixie/mpv) 0.40.0, [SQLite](https://packages.debian.org/trixie/libsqlite3-0) 3.46.1 | Build a Debian .deb in stable, verify [libc6](https://packages.debian.org/trixie/libc6) symbols, install, upgrade, remove and test older dependencies |
| Arch Linux x86_64 | Fully updated rolling system. First dated baseline 2026-12-11, then latest at release | [mpv](https://archlinux.org/packages/extra/x86_64/mpv/) 0.42.0, [glibc](https://archlinux.org/packages/core/x86_64/glibc/) 2.44, [SQLite](https://archlinux.org/packages/core/x86_64/sqlite/) 3.55.0 | Review PKGBUILD, verify source checksums, build in a clean chroot, install via pacman and repeat after full upgrade |
| Ubuntu arm64 | Evaluate 26.04 LTS separately | Verify actual arm64 builds and fixes | Exploratory .deb and native audio lane |
| Debian arm64 | Evaluate 13.0 separately | Verify actual arm64 builds and fixes | Exploratory .deb and native audio lane |

Ubuntu lines use the [release cycle](https://ubuntu.com/about/release-cycle) and archive indexes for [mpv](https://packages.ubuntu.com/search?keywords=mpv), [libc6](https://packages.ubuntu.com/search?arch=amd64&keywords=libc6&searchon=names) and [SQLite](https://packages.ubuntu.com/libsqlite3-0). Revisit 22.04 when standard maintenance ends. Debian's [stable release](https://www.debian.org/releases/stable/) is trixie. Do not copy binaries built against a newer glibc into an older suite. Use distro-specific dependency generation and inspect dynamic symbols with readelf. Avoid CPU-native optimization in portable packages.

### Playback security gate

Propose **mpv 0.42.0** as the upstream baseline or a reviewed distribution backport with equivalent fixes and required private IPC features. Check newer advisories before shipping. [Ubuntu's advisory](https://ubuntu.com/security/CVE-2026-123095) lists 0.34.1-1ubuntu3+esm1, 0.37.0-1ubuntu4+esm1 and 0.41.0-2ubuntu4+esm1 for this issue through ESM Apps. [Debian's tracker](https://security-tracker.debian.org/tracker/CVE-2026-123095) lists trixie 0.40.0-3+deb13u1 as vulnerable. The affected hook is unnecessary for the design and must be disabled. A version banner alone cannot verify backports.

Stock Ubuntu and Debian paths therefore need a patched package route or a documented security review of a build excluding the affected component. Test with ordinary repositories before assuming a paid extension. Do not install an unverified replacement. Keep offline demo available when audio is unavailable.

## Packaging and native checks

- **Linux** — Build with a reviewed stable Rust toolchain and C compiler. For the default desktop build, add pkg-config, libdbus headers and the libdbus runtime even on headless systems. The [minimal build](dependencies.md#linux-build-options--2026-12-12) omits this dependency. Add SQLite headers when required. The desktop portal, its backend and a browser are optional for [external playback](troubleshooting.md#external-player). Resolve runtime libc, SQLite, certificate roots and mpv through apt or pacman. Verify actual codec, audio backend and indirect helper dependencies. Respect [XDG](https://specifications.freedesktop.org/basedir-spec/latest/) directories. Probe [Secret Service](https://specifications.freedesktop.org/secret-service-spec/latest/) and [MPRIS](https://specifications.freedesktop.org/mpris-spec/latest/) on the session bus only when needed. Missing desktop services leave basic playback and explicit ephemeral login available.
- **macOS** — Build for [both Darwin triples](https://doc.rust-lang.org/rustc/platform-support.html) with a compatible current SDK and developer tools. Resolve a validated user override, trusted executable search and queried Homebrew prefixes for the actual architecture. Never assume one prefix or execute an arbitrary PATH match. [Homebrew installation guidance](https://docs.brew.sh/Installation) currently treats Intel as Tier 3. Test native builds independently of Rosetta. Verify system SQLite meets the floor.
- **Signing** — Plan a Developer ID Application signature on each Mach-O executable, hardened runtime and secure timestamp. Package the signed contents, submit the ZIP with notarytool, inspect acceptance and verify a quarantined download on a clean host. ZIPs cannot themselves be Apple code-signed. Publish a detached signature and checksums for the archive only after approval. For offline ticket stapling evaluate a signed disk image or installer. See Apple’s [packaging](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution) and [notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution) guidance. No signing or external submission in Phase 0.
- **Every lane** — Verify shell launch, ordinary terminal, tmux and SSH. Audio normally comes from the machine running mpv. Test headless without keyring or bus. Verify reinstall and migration rollback, no orphaned processes, no service installation, and removal preserving private user state. Containers supply package and CLI evidence only.

## Compatibility ledger

U means untested. Replace each U with a dated result and linked evidence including OS patch, CPU, dependencies, artifact and commit. Roll up a family only after all required lanes pass.

| Target | CPU | Tested versions | Build | Install | Login | Playback | Media keys |
|---|---|---|---|---|---|---|---|
| macOS | arm64 | None | U | U | U | U | U |
| macOS | x86_64 | None | U | U | U | U | U |
| Ubuntu 22.04 | amd64 | None | U | U | U | U | U |
| Ubuntu 24.04 | amd64 | None | U | U | U | U | U |
| Ubuntu 26.04 | amd64 | None | U | U | U | U | U |
| Debian 13 | amd64 | None | U | U | U | U | U |
| Arch rolling | x86_64 | None | U | U | U | U | U |
| Ubuntu 26.04 | arm64 evaluation | None | U | U | U | U | U |
| Debian 13 | arm64 evaluation | None | U | U | U | U | U |

The research host identifies as CachyOS x86_64. Its tool inventory is [recorded separately](dependencies.md). It cannot certify Arch Linux.
