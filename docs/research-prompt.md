# Independent engineering review of vibes

Act as a senior Rust engineer with experience in Ratatui, Crossterm, Tokio, terminal graphics and media playback. Audit the entire supplied vibes source tree. Produce a practical restructuring, refactoring, debugging and testing plan that another engineer can implement in small, independently verifiable changes.

Work read-only. You may run offline checks with disposable test data and write build products under `target/`. Do not edit source, configuration, snapshots or documentation. Never use real accounts, inspect private files, contact providers, post comments or start audible playback. If you have only an archive or cannot execute commands, do a static review and label the limits. If source is missing, identify what you need before drawing conclusions.

## Establish the baseline

Read `AGENTS.md` and `BRIEF.md` in full. Check `ROADMAP.md`, `docs/decisions/`, `docs/architecture.md`, `docs/refactoring.md`, `docs/performance.md`, `SECURITY.md` and the threat model. The brief defines requirements and the roadmap records progress. Verify historical findings against current code. Inventory the actual files, including untracked source when present. Exclude generated output and private material. Identify the revision or archive reviewed, toolchain, features, platform and unexamined areas.

## Start with a concrete rendering incident

Opening **Browse → Search songs** previously made the rounded sidebar fills appear rectangular. Treat this as a regression case. The checkout may already contain a fix. Check whether it is still reproducible, whether the same mechanism affects other views and whether the tests would catch a recurrence. Do not assume one bug proves a structural problem.

1. Trace mouse and keyboard actions through the active keymap, focus, layer state, layout, Ratatui buffer, hit targets, optional graphics, terminal writes and cleanup. Cite each transition. Compare the demo and signed-in paths.
2. Compare the frame before opening Search songs, while typing, after resizing, after Esc and after submitting. Repeat with Filter, playlist picker, Queue, Help, theme preview, confirmation and playback errors. Include both sidebars open, one collapsed and neither visible. Identify intentional full-screen replacements.
3. Distinguish a wrong cell background, absent overlay, overlapping tile, stale placement, terminal fallback and invalidated cache. Inspect actual emitted commands or a terminal emulator where possible. Text snapshots alone cannot demonstrate pixel coverage. Check that visible edges remain stable, headings and controls are unobscured, background clicks are blocked, and closing restores the appropriate frame. An unchanged frame should send no new graphics.
4. Build a view-by-view table of who owns colors, state styles, panel fills, margins, padding, borders, titles, clipping, z-order, pointer geometry and terminal capabilities. Identify duplicated decisions, legitimate exceptions and missing shared rules. Show how a future dialog would reuse the proposed path. Evaluate the simplest change to the current renderer alongside any larger proposal.

## Audit the rest of the system

Verify these starting points in the supplied revision. Follow calls into related modules and tests.

- **Composition and state** — `src/main.rs`, `src/cli.rs`, `src/lib.rs`, `src/app.rs`, `src/app/`, `src/navigation.rs`, `src/actions.rs`, `src/shortcuts.toml`, configuration and reload. Trace which code owns each mutation, command and side effect. Compare configured dispatch, hints, Help, mouse and desktop controls.
- **Event loops and rendering** — `src/terminal.rs::run`, `src/youtube/session/player.rs::play_session`, `src/youtube/session.rs::choose`, `src/ui.rs::render_into`, `src/ui/{surface,dialog,controls,context,list}.rs` and `src/terminal/edges.rs::Edges::update`. Check shared invariants, divergent paths, redraw scheduling, allocation, viewport work and resize behavior.
- **Playback and concurrency** — `src/local.rs`, `src/playback.rs`, `src/audio.rs`, `src/audio/{ipc,source}.rs`, `src/youtube/direct.rs` and desktop integration. Separate mpv decoding from Rust control work. Trace a paused seek, rapid skips, expired stream, dropped IPC, queue completion, retry, cancellation and shutdown. Check timeouts, bounded work, stale completions and child cleanup.
- **Data boundaries** — Follow fixture filtering, signed-in playlist loading, catalog search, cache refresh, preload, auto-radio, lyrics, comments and Python helper calls. Check identity, ordering, isolation between accounts, stale data and authorization boundaries. Distinguish implemented functionality from roadmap items.
- **Robustness** — Check panic paths, raw mode, cursor and alternate screen restoration, terminal escape handling, Unicode width, tiny rectangles, missing metadata, zero duration, corrupt inputs, closed channels and errors lost at module boundaries. Identify any internal invariant silently hidden by a fallback.

## Debugging and test strategy

Inspect `src/diagnostics.rs`, tracing configuration, panic hooks, tests, snapshots and `tools/` before proposing additions. Design a minimal opt-in way to reconstruct a rendering or playback failure from synthetic event sequences. Give one example sanitized trace and explain how an engineer would distinguish the competing causes. Include frame timings, state transitions, relevant geometry, request generations and error categories only where useful. Bound storage and overhead. Protect credentials, signed URLs, media metadata, paths, input text and account data. Never print diagnostics into an active TUI.

Map actual regression risks to existing tests, uncovered assertions and the cheapest reliable test layer. Cover pure state transitions, buffer symbols and styles, graphics placement and deletion, hit testing, PTY restoration, simulated network and mpv failures, cancellation races and performance. Include a deterministic regression test that fails under the original sidebar suppression rule. Explain how to prove a test detects the defect without modifying the reviewed checkout. Identify flaky timing, false positives and unsafe snapshot updates.

Use representative sizes 160×50, 120×35, 119×41, 100×30, 80×24, 60×15 and 1×1. Test breakpoint crossings, padding on and off, bundled themes, terminal colors, plain and monochrome output, direct graphics and fallback terminals. Include long Unicode titles and empty lists. Prioritize combinations by risk and explain which can run in CI.

## Required report

1. Give a one-page verdict with the three most important risks and what should stay unchanged. Distinguish isolated defects, repeated architectural issues and intentional behavior.
2. Draw the current dependency and data-flow map and a proposed target module tree. For each changed boundary specify what it owns, what it may depend on, what moves and why. Include concrete Rust signatures for the most valuable changes. Justify any new abstraction, crate or dependency.
3. Rank findings by user impact, likelihood, confidence, effort and regression risk. For every finding give current `file:line` evidence, the triggering sequence, expected and actual behavior, the cause, the smallest safe fix and a verification test. Label reproduced, source-confirmed and hypothetical findings separately. Report measured performance with method and units. Label estimates as needing profiling.
4. Supply a sequence of small pull requests starting with characterization tests and diagnostics. Separate behavior fixes, structural moves and hot-path optimizations. Give dependencies, affected files, acceptance criteria, exact checks, rollback points and a stopping condition for each. Preserve the approved appearance, shortcuts, CLI, configuration compatibility, platform support, privacy and resource budgets. Avoid a rewrite unless evidence rules out an incremental path.
5. Finish with three focused before/after examples, the highest-value missing tests, and an implementation-ready task for the first pull request. List executed checks with actual outcomes separately from proposed checks and remaining unknowns.

## Baseline checks

Use the following from the repository root where supported. Inspect script prerequisites first. Keep tests offline, isolate the test home and use only synthetic data. Report missing dependencies and platform restrictions.

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --no-default-features
cargo test --locked --offline --workspace
cargo test --locked --offline --workspace --all-features
cargo build --locked --offline --release
python3 -B tools/check_input.py
python3 -B tools/check_login.py
python3 -B tools/check_catalog.py
python3 -B tools/check_playback.py
```

Inspect ignored tests individually before running host-dependent checks. For performance work use the profiling profile and existing baseline tools. Keep synthetic measurements separate from real service behavior. Stop after the report and wait for approval before implementation.
