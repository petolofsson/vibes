# Player refactoring before project Phase 6

The four maintenance phases below are separate from the [product roadmap](../ROADMAP.md#phase-ledger). They preserve the keyboard, mouse, layout, playback and sign-in contracts. Line references describe the 2026-12-12 working tree.

## Module map

- **Session** — `src/main.rs:12` calls `src/cli.rs:135`. Local flags, prerequisites and explicit lyrics loading are handled before the event loop at `src/cli.rs:310`. The app and decoder meet at `src/local.rs:12` and `src/local.rs:41`, including natural end handling.
- **UI** — `src/terminal.rs:145` waits for input, signals, reloads, deadlines and worker events. A dirty frame goes through `src/terminal.rs:183` to `src/ui.rs:135`. Input flows through `src/app.rs:400`, `src/app/dialogs.rs:4` and `src/app/navigation.rs:4`. App owns layout and playback intent at `src/app.rs:119`. The UI reads the player model, with no decoder handle or IPC calls.
- **Catalog** — `src/app.rs:359` resolves pending fixture reads. `src/navigation.rs:108` materializes the route once, `src/provider.rs:186` searches fixtures and `src/navigation.rs:174` filters loaded items. Local titles come from the supplied filenames at `src/local.rs:19`. There is no recursive filesystem scan or tag index. The account loop at `src/youtube/session.rs:285` uses page-local Find at `src/youtube/library.rs:83`.
- **Audio** — `src/playback.rs:205` and `src/playback.rs:218` exchange intent and confirmed state. `src/audio.rs:72` starts the worker. `src/audio.rs:182` and `src/audio.rs:250` supervise it. Local media validation runs at `src/audio/source.rs:50` via `src/audio.rs:273`. `src/audio/ipc.rs:118` launches mpv. The optional private adapter at `src/youtube/direct.rs:256` shares this backend. mpv owns real-time audio. Rust handles asynchronous control and bounded IPC.

## Work in order

Within each phase the higher-impact change comes first. Performance effects per change are **estimated, needs profiling**. The [measured comparison](performance.md#results) covers the whole binary.

| Phase | Change and evidence | User impact | Regression risk |
|---|---|---|---|
| 0 | Restore the terminal before reporting a redacted panic at `src/terminal.rs:38`. Prevent further output from racing cleanup at `src/terminal.rs:50`. CLI output stays outside active drawing at `src/cli.rs:115`. | High for terminal recovery | Medium, tested with UI and worker panics in child PTYs |
| 0 | Measure event handling and drawing at `src/terminal.rs:251` and `src/terminal.rs:188`. Write two opt-in aggregates after restoration at `src/diagnostics.rs:34`. Keep source lines at `Cargo.toml:46`. | Diagnose stalls without recording content | Low, disabled in release |
| 1 | Isolate CLI, local session, modal, navigation and renderer modules. Protect queue order at `src/playback.rs:101`, track identity at `src/playback.rs:7` and volume at `src/playback.rs:144`. | Consistent transport and volume | Medium, checked queue properties and all snapshots |
| 1 | Declare toolchain and formatting at `rust-toolchain.toml:1` and `rustfmt.toml:1`. Enforce unwrap and clone warnings at `Cargo.toml:51` under strict Clippy. Mark consequential return values at `src/playback.rs:247`. | Earlier fault detection | Low |
| 2 | Reuse hit storage at `src/app/mouse.rs:26`, borrow names at `src/navigation.rs:132`, limit side rows at `src/ui/context.rs:115` and preserve existing list bounds at `src/ui/list.rs:157`. | Less work per visible frame | Medium, pointer and layout checks |
| 2 | Reuse the catalog at `src/navigation.rs:147`, page in place at `src/app.rs:370`, keep the paused demo timer asleep at `src/terminal.rs:232`. | Less filter and paging work, no idle redraw | Medium, selection and history checks |
| 3 | Move process startup and path checks off the event thread at `src/audio.rs:23`, `src/youtube/direct.rs:94` and `src/youtube/direct.rs:143`. Reuse IPC storage at `src/audio/ipc.rs:187`. Surface worker failures at `src/audio.rs:96` and `src/audio.rs:108`. | Lower risk of input stalls and lost playback errors | Higher, tested recovery and cancellation with local processes |
| 3 | Guard empty ranges at `src/navigation.rs:245`, unknown durations at `src/playback.rs:461` and progress at `src/ui/controls.rs:154`. Clip at grapheme boundaries at `src/ui/dialog.rs:42`. Handle small views at `src/ui.rs:156` and `src/ui.rs:492`. | Prevent crashes and non-terminating repeat | Low, targeted regression tests |

## Five changes in brief

The removed lines show the earlier implementation. Added lines point to the running path.

1. Restore before diagnostics, `src/terminal.rs:39`.

```diff
-std::panic::set_hook(Box::new(|_| eprintln!("vibes: unexpected failure")));
+std::panic::set_hook(Box::new(move |_| {
+    FAILED.store(true, Ordering::SeqCst);
+    restore();
+    let _ = writeln!(io::stderr().lock(), "vibes: {message}");
+    PANICKED.notify_one();
+}));
```

2. Give the player responsibility for volume limits, `src/app.rs:754`.

```diff
-Louder => self.player.volume = (self.player.volume + 5).min(100),
+Louder => self.player.adjust_volume(5),
```

3. Reuse pointer storage across frames, `src/terminal.rs:192`.

```diff
-hits = ui::render(f.buffer_mut(), &app, mono);
+ui::render_into(f.buffer_mut(), &app, mono, &mut hits);
```

4. Borrow local titles and check the offset, `src/navigation.rs:135`.

```diff
-(Some(names), Item::Track(id)) => names.get((id - LOCAL_START) as usize).cloned().unwrap_or_default(),
+(Some(names), Item::Track(id)) => id.checked_sub(LOCAL_START)
+    .and_then(|offset| names.get(usize::from(offset)))
+    .map_or_else(|| "Untitled".into(), |name| Cow::Borrowed(name.as_str())),
```

5. Update the active page after checking the request generation, `src/app.rs:359`. The separate result path still supports delayed, stale and failed test responses.

```diff
-if let Some(req) = self.pending.clone() {
-    let view = req.resolve(self.view());
-    self.complete(req, Ok(view));
+let Some(req) = self.pending.take_if(|r| r.generation == self.nav.generation) else { return };
+match req.kind {
+    Read::Search(q) => self.open_search(View::new(Route::Search(q))),
+    Read::More => self.nav.view.more(),
 }
+self.show_results();
```

## Remaining costs and limits

- The binary still coordinates the player and UI through public fields on `App` at `src/app.rs:119`. The selection preview at `src/app.rs:31` and insertion boundary at `src/playback.rs:252` still use catalog numbers. Queue entries have a typed track identity. Keep any further conversion separate from changes to queue order or filtering.
- Help formats all command labels and aliases before clipping at `src/ui/dialog.rs:14`. Local filtering lowercases loaded titles on each edit at `src/navigation.rs:178`. Both run on the UI thread. The impact on input latency needs profiling.
- Queue edits copy both orders for undo at `src/playback.rs:239`. The insertion limit is 10,000 entries at `src/playback.rs:253`. Check the cost at that limit before changing undo semantics.
- A timeout bounds the wait for process startup at `src/audio.rs:26` and media validation at `src/audio.rs:271`. It cannot interrupt a blocking OS call already in progress. The worker keeps the corresponding permit until the call exits.
- The UI waits for events and deadlines. The decoder owns the audio callback. The assertions at `src/terminal.rs:208` and `src/audio.rs:306` express internal ownership conditions. Closed channels surface as I/O errors at `src/audio.rs:96`.

## Verification gates

Repeat these commands after each maintenance phase on a Linux development host with the private bus and decoder test prerequisites. The ignored tests include an offline resolver version check. They require the reviewed local executable. No Google account is required. The callback test at `src/youtube/callback.rs:273` allows 200 ms to observe a connection refusal after the listener is dropped. Two earlier parallel runs intermittently connected immediately after closure. The cause was not established. The application deadline and callback behavior are unchanged.

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace -- --include-ignored
cargo build --locked --offline --profile profiling
cargo build --locked --offline --release
python3 -B tools/check_input.py
python3 -B tools/check_login.py
python3 -B tools/check_playback.py --formats
```

For manual verification run `./target/release/vibes --no-config --demo`. Open Help, resize from 160×50 through 120×35, 100×30, 80×24 and 60×15 to 1×1, then back. Close Help, pause, navigate and quit. Check that the normal prompt, cursor, mouse and echo return. For audible testing use `./target/release/vibes --no-config play --lyrics examples/first-light.lrc examples/first-light.ogg`. Pause, resume, seek, change volume, resize, then quit. On a desktop that permits sharing playback status, repeat with `./target/release/vibes --no-config play --mpris examples/first-light.ogg` and test physical media keys. Record these separately from silent and private bus checks.

For timings use `VIBES_TIMINGS="$PWD/target/timing-$$.log" cargo run --locked --offline -- --no-config --demo` with a fresh filename. Only debug builds write a file. The counters include event count, total and maximum microseconds and the number of samples at least 16 ms long. The timing window excludes waiting for the next event. For release comparisons run the [performance protocol](performance.md#results).
