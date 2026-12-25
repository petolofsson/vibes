# Performance protocol and trend log

[BRIEF `07](../BRIEF.md#performance) supplies proposed targets pending measurement. Track core, each helper and the combined tree separately. Never infer one from the others.

| Metric | Proposed target | Measurement definition |
|---|---|---|
| Stripped core | <10 MiB | Exact bytes of release executable after stripping. Report archive and installed dependency delta separately |
| Core RSS | <20 MiB idle, <40 MiB active | Sample settled no-playback state and workloads separately, include peaks and allocator retention |
| Whole player during normal streaming | Aim for 100 MB (95.4 MiB) or less | On Linux, sum simultaneous proportional memory (PSS) for Vibes, mpv, the resolver and any other child processes. Report median, p95 and peak separately. |
| Core CPU | <0.1% idle, <1% steady playback | 100 × process CPU seconds / wall seconds on a one-core scale |
| First interactive frame | <100 ms warm, <250 ms cold | Spawn to first flushed local frame accepting input. Exclude network. Report p50 and p95, propose p95 as decision metric |
| Input response | p95 <16 ms | Monotonic PTY injection to observed final frame bytes for that input. Also time reducer and render separately |
| Idle | No unnecessary redraw, poll or AI wakeup | Trace events, frame counts, timers, tasks, child launches and requests |
| Cache caps | 50 MiB metadata, 100 MiB art, 10 MiB lyrics | Check eviction including partial files. Report database, journal and state overhead separately. No persistent AI responses or audio by default |

The whole-player goal covers steady playback with normal preloading. Use p95 as a proposed comparison point and report startup and switch peaks separately. PSS apportions shared pages across processes. Count a sample only when every observed process reports PSS. Keep summed RSS visible for comparison. The [offline checks](#automated-playback-checks) measure the resolver separately, so a live session is needed to evaluate this goal.

## Experimental design

1. Save commit and dirty status, lockfile hash, hardware, logical cores, RAM, OS and kernel, power plan, terminal and dimensions, shell, tmux or SSH, toolchain, flags, package versions, backend, fixture seed and size. Use controlled machines. Record virtualization, contention and whether a real audio sink was active. No account data.
2. Build no-default, default and all-feature release profiles. Minimal retains secure playback, library and navigation. Standard adds themes, lyrics, optional artwork, media controls and lightweight clients. Full adds advanced integrations. Label unimplemented features and identical builds explicitly. Phase 1 measures the offline subset only.
3. Compare optimization 2, 3, s and z with no LTO, thin and fat LTO, default versus one codegen unit, stripping and current-thread versus two-worker Tokio. Start with one variable at a time, then cross promising combinations. Keep unwind restoration. Check cargo tree features, cargo-bloat and cargo-machete. Record clean build time and binary size.
4. Use a PTY harness for first-frame timing. Hyperfine may measure a deterministic first-frame-and-exit mode separately. Do five warm-ups, 50 warm samples and 20 independent cold samples on fresh controlled host images or reboots. Distinguish application cache from OS page cache. Never flush a user's machine caches. If a cold protocol is unavailable mark it untested.
5. For each of 100, 1,000, 10,000 and 100,000 generated rows, exercise first page, end jump, rapid search replacement, sort, selection, queue edits and return. Inject ≥1,000 discrete inputs per scenario, correlate events and frames, report merged inputs separately. Benchmark pure transitions with Criterion. Inspect real screen output independently.
6. Settle 30 s, then sample idle and active playback for 5 minutes each, three runs per condition. Include paused and hidden contexts, progress visible and low-power modes. Run artwork churn, simulated AI streaming, denied cloud, helper crashes, disconnect and an 8-hour soak once relevant. Include a control run without instrumentation.
7. Collect wall time, process CPU, RSS, peak memory, requests and bytes, disk use, descriptors, threads, children, frame count and changed cells. Record process lifetime peaks and simultaneous tree peaks. On Linux use perf and procfs PSS where available. On macOS use Instruments and separate footprint from RSS. Label summed RSS as double-counting shared pages. Record externally run model server and persistent service costs separately with before/after deltas.
8. Store sanitized raw samples per run and nearest-rank p50 and p95, max, sample count and variability here. Compare like hardware, profiles and scenarios. Rerun a budget miss or regression beyond observed noise, profile the dominant contributor and link the fix or owner decision before release.

## Results

### YouTube Data API quota

**Phase 6.1 · 2026-12-24 · Offline estimate.** One listener starts Vibes with Remember me, opens one 250-song playlist and plays 15 different four-minute songs. Assume at most 50 owned playlists, full pages, no other browsing, no changes or errors, a fresh one-hour access token and successful renewal. Comments stays closed. A warm cache holds the complete, unchanged collection and playlist checked within the last day.

| First hour | Cold cache | Warm cache |
|---|---:|---:|
| Channel checks at startup and renewal | 2 | 2 |
| Owned playlists, including scheduled checks | 2 | 2 |
| Playlist entries, up to 50 per page | 5 | 0 |
| Background comments | 15 | 15 |
| **Total units** | **24** | **19** |
| Total with `--read-only` | 9 | 4 |
| Total with one confirmed addition to another 250-song playlist | 81 | 76 |

The [Google quota table](https://developers.google.com/youtube/data/determine_quota_cost) gives these methods a shared default budget of 10,000 units per project per day, resetting at midnight Pacific time. Each list page costs one unit. At this rate, the entire budget covers about 416 cold or 526 warm one-hour sessions per day. Leave room for other activity and failed requests. The figures describe launches, so longer sessions have a different average.

**Reproduce the background counts** with `cargo test --locked --offline --bin vibes first_hour_background_reads`. The [test](../src/youtube/session/tests/info_tabs.rs) advances a simulated clock with a fake account and a temporary cache. It counts 15 comment reads with either cache, zero without public comments and 60 when switching to a new song every minute. It also counts one background collection check after a cold foreground load and two after a warm start. The table adds the foreground pages and [channel checks](../src/youtube/api.rs) from code inspection. The OAuth exchange itself doesn't use Data API units. This estimate excludes separate services used for search, audio, lyrics and recommendations. No live project counters were sampled.

**What changes the total**

- [Comment preloading](../src/youtube/session/comments.rs) starts after two seconds of playback and a 350 ms delay. Up to eight tracks stay in memory for five minutes. Replaying a cached song can save a read. Long songs may trigger another read after expiry. Opening replies can add up to five pages. Preparing and publishing a comment or reply costs one channel check plus 50 units before any refresh.
- [Adding to a playlist](../src/youtube/session/playlist.rs) starts a channel check in the picker and reuses the verified name during the session. Cancelling at confirmation avoids the ownership and destination reads. After Save, those checks run in the background. The first confirmed addition in this example costs seven reads including the channel check. Each confirmed song adds 50 units. A five-song batch costs 257 units including checks. Removing one entry uses the same ownership, playlist and channel checks plus 50 units for the confirmed [removal](https://developers.google.com/youtube/v3/docs/playlistItems/delete).
- [Highlighting an uncached playlist](../src/youtube/session/preload.rs) can cost a page after 450 ms. Opening it can reuse that page. Changes and older cached entries can trigger [extra checks](../src/youtube/session/sync.rs). The sync budget covers only background reconciliation.

Loading comments only when opened would save 15 units here while keeping playlist edits available. This is a proposed change. The existing `--read-only` option also disables edits.

### Audio meter

**Phase 6.1 · Linux · 2026-12-23.** Short runs on a modified `1b384e8` checkout, default release, Rust 1.96.0, Ryzen 7 9800X3D, Linux 7.3.7-2-cachyos, mpv 0.42.0 with silent output. A 120×35 truecolor PTY played a 64-entry local queue of generated stereo tones with decaying envelopes at 80, 900 and 5200 Hz. After one second of settling per state, measure elapsed scheduler time across each process's threads from procfs, PTY bytes per second and total completed frames. CPU is a percentage of one core.

The revised meter run advertised a direct Rex session to exercise the graphics path. The second effect now changes text and colors across the entire screen. Replaying captured bytes through Ghostty VT with 12×24 cells showed a single 1416×120 pixel meter spanning the rounded playbar below the text during playback and none while paused or disabled. The measurements exclude the terminal emulator and replay.

| State | Seconds | Core CPU | mpv CPU | PTY B/s | Frames |
| --- | ---: | ---: | ---: | ---: | ---: |
| Off | 5 | 0.030% | 0.170% | 190 | 5 |
| Spectrum | 5 | 0.230% | 0.335% | 26,055 | 45 |
| Echo | 5 | 0.357% | 0.488% | 52,554 | 47 |
| Tide | 5 | 0.311% | 0.385% | 18,882 | 45 |
| Tide paused | 3 | 0.000% | 0.002% | 0 | 0 |
| Tide and second effect | 5 | 0.430% | 0.317% | 167,158 | 43 |
| Second effect only | 5 | 0.259% | 0.310% | 156,279 | 48 |
| Last shortcut removed during playback | 5 | 0.034% | 0.208% | 190 | 5 |

Before extending the meter into the border cells, the same test used a 1392×72 pixel placement.

| State | Seconds | Core CPU | mpv CPU | PTY B/s | Frames |
| --- | ---: | ---: | ---: | ---: | ---: |
| Off | 5 | 0.032% | 0.165% | 190 | 5 |
| Spectrum | 5 | 0.210% | 0.308% | 26,336 | 47 |
| Echo | 5 | 0.258% | 0.312% | 52,453 | 46 |
| Tide | 5 | 0.254% | 0.306% | 19,160 | 42 |
| Tide paused | 3 | 0.000% | 0.002% | 0 | 0 |
| Tide and second effect | 5 | 0.461% | 0.355% | 168,828 | 45 |
| Second effect only | 5 | 0.266% | 0.327% | 142,096 | 44 |
| Last shortcut removed during playback | 5 | 0.030% | 0.156% | 190 | 5 |

The previous text-only implementation and original second effect gave these results.

| State | Seconds | Core CPU | mpv CPU | PTY B/s | Frames |
| --- | ---: | ---: | ---: | ---: | ---: |
| Off | 5 | 0.033% | 0.196% | 190 | 5 |
| Spectrum | 5 | 0.132% | 0.343% | 28,045 | 46 |
| Echo | 5 | 0.132% | 0.316% | 24,927 | 44 |
| Tide | 5 | 0.137% | 0.320% | 17,125 | 43 |
| Tide paused | 3 | 0.000% | 0.002% | 0 | 0 |
| Tide and second effect | 5 | 0.175% | 0.383% | 21,401 | 44 |
| Second effect only | 5 | 0.133% | 0.350% | 4,175 | 45 |
| Last shortcut removed during playback | 5 | 0.036% | 0.215% | 190 | 5 |

The full backgrounds increased terminal traffic. For comparison, the earlier meter occupied only the volume blocks in the same setup.

| State | Seconds | Core CPU | mpv CPU | PTY B/s | Frames |
| --- | ---: | ---: | ---: | ---: | ---: |
| Off | 6 | 0.029% | 0.156% | 190 | 6 |
| Meter | 6 | 0.093% | 0.299% | 2,204 | 52 |
| Both effects | 6 | 0.123% | 0.306% | 6,245 | 54 |
| Both paused | 3 | 0.000% | 0.001% | 0 | 0 |
| Second effect only | 6 | 0.120% | 0.297% | 4,279 | 53 |
| Last shortcut removed during playback | 5 | 0.030% | 0.166% | 192 | 5 |

Core CPU stayed below the 1% playback target in this sample. Verify sustained CPU, memory, terminal traffic and audible synchronization during a requested streaming review. This run used no live provider, audio device or terminal emulator.

### Private audio transitions

**Phase 6.1 · Linux · 2026-12-17** — Default release tests on a modified `915b415` checkout. CachyOS 7.3.7-2-cachyos x86_64, Ryzen 7 9800X3D, 16 logical CPUs, performance governor, 30.5 GiB RAM, Rust 1.96.0, mpv 0.42.0 with null output and FFmpeg 9.1. Cargo.lock SHA-256 `a4f0f8404681e4b5318abc256020649df20c6f6579cdbddcd05978714297b65e`. Other jobs could run concurrently. No terminal rendering, resolver, live provider, credentials or hardware output.

Run the [fixtures](../src/youtube/direct/transfer/tests/measurements.rs) separately so the allocator from one run cannot affect the next.

```sh
cargo test --locked --offline --release --bin vibes measure_transitions -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release --bin vibes measure_long_buffer -- --ignored --nocapture --test-threads=1
```

A generated 750 ms WebM/Opus tone leads into a 12 s tone. A loopback server delays each response for the second song by 150 ms. Preload trials finish the prefix request before the first song starts. The old path closes mpv, starts another process and then opens the stream. The new path opens the stream while checking the existing process. Each trial applies the first end to the player and waits for Playing on the new generation. Five interleaved trials per condition. Nearest-rank p95 equals the maximum.

| Decoder | Preload | End to Playing, p50 / max, ms | Playing to Playing, p50 / max, ms | Raw first song / transition pairs, µs |
|---|---|---:|---:|---|
| Restart | No | 634.69 / 635.62 | 981.29 / 982.37 | 346750/635616, 346251/633287, 346601/634686, 346478/635560, 346357/634534 |
| Restart | Yes | 482.86 / 483.31 | 829.37 / 829.63 | 346315/483311, 346334/481919, 346402/483146, 346633/482602, 346502/482864 |
| Reuse | No | 445.97 / 446.11 | 792.28 / 792.46 | 346278/446005, 346218/445911, 346351/446106, 346344/445932, 346391/445969 |
| Reuse | Yes | 446.42 / 446.52 | 792.67 / 792.83 | 346249/446418, 346212/446342, 346246/446074, 346305/446523, 346259/446498 |

mpv reported the first end about 346 ms after Playing on a 750 ms tone. The event interval includes time for queued audio to finish. Start-to-start timing also depends on decoder reporting. Neither measure establishes audible silence or gapless playback. With reuse, the 150 ms delay fit inside the remaining output time. A completed prefix can still help on a slower connection.

#### Buffered playback during a disconnect

**Phase 6.1 · Linux · 2026-12-19** — [Silent mpv tests](../src/youtube/direct/transfer/tests.rs) held the resumed response after a disconnect at one second. WebM and MP4 both remained Playing and reached three seconds about 1.98 seconds later. In a separate WebM run, two temporary server failures exhausted playable bytes. The server then supplied about 0.8 seconds and withheld the tail. Before disabling the pipe cache pause the decoder missed the 1.5 second deadline. With the change it reached the five-second mark in 496 ms. These are playback clock observations on loopback. Audible continuity and live YouTube response times still need a listening check.

The [queue tests](../src/youtube/direct/streams.rs) use 16 maximum-size prefixes to fill 8 MiB and 64 tiny prefixes to hit the count limit. A jump prioritizes its successor. Separate checks cover nonadjacent reuse, duplicates, expiry, link replacement, stop, queue revision and quality changes. These limits apply to encoded intro allocations. Measure full process RSS separately. The transition tests now use an 18-second song after the first tone so a 15-second preload still needs a continuation. The December 18 measurements used 12 seconds.

#### Slow next-song handoff

**Phase 6.1 · Linux · 2026-12-18** — Modified `c42a982`, same host, generated tracks and silent decoder as above. The [release measurement](../src/youtube/direct/transfer/tests/measurements.rs) compares opening a new request at the transition with taking over an unfinished preload. Both use a single mpv and an 800 ms header delay. In the preload case the request has already received headers before the intro plays. The server sends only half the requested prefix and withholds the rest through the next Playing event. Five interleaved pairs, other builds and tests running concurrently.

```sh
cargo test --locked --offline --release --bin vibes measure_slow_handoff -- --ignored --nocapture --test-threads=1
```

| Opening | End to Playing, p50 / max, ms | Playing to Playing, p50 / max, ms | Raw first song / transition pairs, µs |
|---|---:|---:|---|
| New request | 803.74 / 803.99 | 1150.29 / 1150.59 | 346760/803833, 346337/803988, 346556/802794, 346551/803741, 346632/802678 |
| Partial preload | 446.12 / 446.34 | 792.81 / 793.04 | 346694/446113, 346689/446293, 346683/446122, 346697/446340, 346513/446015 |

Reusing the partial response saved about 358 ms at the median in this slow-start case. The test isolates work that can move before the transition. A late resolver or missing headers can still require a new request. These are player events. The test cannot measure audible silence. A separate [transfer check](../src/youtube/direct/transfer/tests.rs) held the second half of a WebM or MP4 prefix until one second of playback, then completed the same response and verified the next range. Both tracks finished without retries.

#### Half-hour recording

The fixture allocates a 36,652,436-byte WebM/Opus tone at 160 kbit/s before taking the test process baseline. Each 10 MiB range incurs a 150 ms header delay. Timing starts when decoder startup and the initial request begin together. The test samples Linux VmRSS every 10 ms after the first headers, until the transfer is complete and playback reports at least one second. The core delta subtracts the fixture baseline. The simultaneous sum includes the full mpv process and can double-count shared pages. Samples can miss short spikes.

| Run | Playing, ms | Sample ends, ms | Baseline, KiB | Peak core delta, KiB | Peak mpv, KiB | Peak simultaneous delta, KiB |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 163 | 1203 | 44672 | 37808 | 63752 | 101560 |
| 2 | 161 | 1202 | 44624 | 37704 | 64032 | 101736 |
| 3 | 161 | 1202 | 44712 | 37636 | 63860 | 101496 |

Median time to Playing was 161 ms, with a maximum of 163 ms. Median peak core growth was 36.8 MiB and median peak mpv RSS was 62.4 MiB. The simultaneous increase peaked at 99.4 MiB. A long buffer alone can use most of the proposed 40 MiB active core budget. This test excludes normal UI costs and cannot establish sustained memory use or compliance with that target.

#### Successive long tracks

**Phase 6.1 · Linux · 2026-12-18** — Modified `c42a982`, same kernel and lockfile as the transition measurements. The [release fixture](../src/youtube/direct/transfer/tests/measurements.rs) generates one 36,652,436-byte, 30-minute WebM/Opus recording in memory. It queues eight occurrences, serves every byte over loopback with 50 ms per range and reuses a single silent mpv process after natural ends. Each track must reach Playing, finish its transfer without retries and reach Ended. After the second track, the core descriptor count must stay constant and retained growth must stay below one additional recording. Closing the decoder must restore the initial descriptor count and reap the child.

```sh
cargo test --locked --offline --release --bin vibes measure_long_queue -- --ignored --nocapture --test-threads=1
VIBES_TEST_REALTIME=1 cargo test --locked --offline --release --bin vibes measure_long_queue -- --ignored --nocapture --test-threads=1
```

The first command seeks to 29:58 on each track and samples RSS every 20 ms. The second plays all four hours at normal speed and samples every 500 ms. Core figures are increases over the test process after generating the recording. mpv figures are absolute RSS. The test excludes the terminal UI, resolver, credentials, actual service and speakers.

The accelerated run after the handoff change took 17 seconds of queue time. Baseline RSS was 42,904 KiB. Core growth peaked at 40,088 KiB. After-track growth was 4,000, 4,052, 4,156, 4,156, 4,288, 4,292, 4,292 and 4,292 KiB. mpv peaked at 76,904 KiB. The core had 12 open descriptors at each boundary. Both cleanup assertions passed.

A normal-speed run started before the handoff change. Four tracks completed in 7,199 seconds with 12 descriptors at each boundary. The test process received SIGTERM (exit 143) during track five. The cause is unknown. This is partial evidence only. The run did not reach its final cleanup checks. With a 42,832 KiB baseline, peak core growth per completed track was 39,920, 38,552, 38,116 and 37,084 KiB. After-track growth was 0, 1,308, 0 and 0 KiB, with values below baseline reported as zero. mpv peaked at 76,260 KiB. Neither queue measurement exercises next-song preloading or represents a full eight-hour player session.

### Intro promotion and recovery

**Phase 6.1 · Linux · 2026-12-25** — Modified `44efa91`, default release test harness, loopback and silent mpv. [Transfer](../src/youtube/direct/transfer.rs) now moves the intro into the playback buffer. The allocation test verifies that a complete 512 KiB prefix keeps its allocation. A growing buffer can still move. The existing 8 MiB intro budget and full-track buffering policy remain in effect.

The [session fixture](#session-memory-and-recovery) ran for 65 seconds with 20-second tracks and preloading enabled. It resumed at byte 102,030, reached four starts, held 7,958,366 intro bytes at each transition and shut down cleanly. The sampler took 60 readings at one-second intervals from 5 to 65 seconds.

| Process | Median PSS, KiB | p95 PSS, KiB | Peak PSS, KiB | Peak RSS, KiB |
|---|---:|---:|---:|---:|
| Test process | 15,037 | 17,842 | 17,842 | 20,852 |
| mpv | 40,148 | 52,840 | 52,840 | 62,800 |
| Simultaneous total | 55,088 | 70,682 | 70,682 | 83,652 |

Total p95 was 72.4 MB. Other tests ran concurrently and can affect shared-page accounting. This fixture excludes the live resolver. Evaluate the 100 MB goal during authorized live playback.

The [slow handoff](#slow-next-song-handoff) check recorded median end-to-Playing times of 803.64 ms for a new request and 446.08 ms for a partial preload over five pairs. This measures the two opening strategies within the same build. The accelerated eight-track test peaked at 40,404 KiB of core RSS above the fixture baseline. It held 13 descriptors at each boundary and passed cleanup checks.

The [scheduler check](../src/youtube/direct/streams.rs) measured 50,000 calls each to quality maintenance and queue scheduling per case with a fixed queue and paused Tokio time. One release run averaged 71 ns per pair with no intros, 336 ns with 16 full 512 KiB intros and 3,599 ns with 64 one-byte intros. This excludes network, resolver and decoder work. The measurements support keeping the existing scan. Reproduce with `cargo test --locked --offline --release --bin vibes steady_preload_updates -- --ignored --nocapture`.

### Redrawing a large selection

**Phase 6.1 · Linux · 2026-12-25** — The [render check](../src/ui.rs) marks 10,000 local songs, filters to 5,000 and paints 21 frames at 120×35. Median render time fell from 38.17 ms to 36.29 µs in the release test harness. Previously each mark triggered a list scan and several controls repeated the count. The renderer now counts hidden marks once per frame using 8 KiB of temporary storage for visible track IDs. This measures rendering into a buffer. Terminal writes and input handling are outside the timed interval.

Run `cargo test --locked --offline --release --lib redraw_large_selection -- --ignored --nocapture` to repeat the measurement.

### Session memory and recovery

**Phase 6.1 · Linux · 2026-12-20** — Modified `c42a982`, same host, toolchain, default release profile and lockfile as [private audio transitions](#private-audio-transitions). The [session test](../src/youtube/session/tests/soak.rs) runs the signed-in player loop with a fake account, 40 distinct queue IDs, repeat all and an 80×24 Ratatui test terminal. It sends Help, filter and Queue keys during startup. The session, scheduler, range reader and silent mpv run at normal speed. The core includes the test harness and loopback server. FFmpeg writes a generated 160 kbit/s Opus tone to an anonymous file before playback so the server keeps no second recording in the heap. No Google traffic, credentials, real resolver, TLS, physical terminal or audible output.

The server drops the first transfer at one quarter of the file or 512 KiB, whichever comes first. It returns 503 on the first retry and checks that both retries request the same missing byte. Each natural end must select the next ID, reuse the decoder and stay within two seconds of the track length. The test checks intro capacity at starts, descriptor stability from the third start and descriptor restoration after shutdown. See [separate WebM and MP4 checks](phase-6.md#playback-reliability) for disconnects after full transfer.

Run from the repository root with host loopback access, cached dependencies and trusted helpers. The [sampler](../tools/sample_player.py) reads Linux process counters without recording command lines, environment, links or song metadata. Use a fresh output name per trial. A nonzero exit means the recording is incomplete.

```sh
python3 -B tools/sample_player.py --synthetic --seconds 330 --track 20 > target/queue.jsonl
python3 -B tools/sample_player.py --synthetic --seconds 65 --track 1800 > target/long.jsonl
python3 -B tools/sample_player.py --synthetic --seconds 65 --track 1800 --no-intros > target/control.jsonl
python3 -B tools/sample_player.py --synthetic --seconds 28800 --track 180 --interval 5 > target/soak.jsonl
python3 -B tools/sample_player.py --summary target/queue.jsonl --settle 30 --until 330
python3 -B tools/sample_player.py --summary target/long.jsonl --settle 35 --until 65
```

[Raw counters and run markers](benchmarks/phase6-1-session/) use the trial names below. The summary command also reads `.jsonl.gz`. Short runs sampled every second. Queue trials used 408,121-byte, 20-second songs and a five-minute window after 30 seconds. Long and control trials played the first 65 seconds of a 36,652,436-byte, 30-minute recording. Their 35–65 second window allows for fixture generation and intro preparation. Only controls disable intros. The last column includes startup. All other columns cover the indicated window. Nearest-rank percentiles, KiB. Tree RSS counts shared pages more than once. Samples include PSS to compare proportional cost.

| Trial | Samples | Core RSS p50 / p95 / max | mpv RSS p50 / p95 / max | Peak simultaneous tree RSS | Peak sampled core RSS, whole run |
|---|---:|---:|---:|---:|---:|
| queue-1 | 300 | 20188 / 20284 / 20284 | 63004 / 63088 / 63096 | 83380 | 20284 |
| queue-2 | 300 | 20056 / 20056 / 20056 | 63084 / 63128 / 63132 | 83188 | 20056 |
| queue-3 | 300 | 20320 / 20320 / 20320 | 63320 / 63496 / 63500 | 83820 | 20320 |
| long-1 | 30 | 15712 / 15724 / 15724 | 46544 / 47584 / 47624 | 63336 | 54800 |
| long-2 | 30 | 55488 / 55488 / 55488 | 65452 / 66128 / 66176 | 121664 | 55488 |
| long-3 | 30 | 55436 / 55436 / 55436 | 66212 / 66876 / 66904 | 122340 | 55436 |
| control-1 | 30 | 48028 / 48028 / 48028 | 65920 / 66584 / 66608 | 114636 | 48028 |
| control-2 | 30 | 47840 / 47840 / 47840 | 65892 / 66560 / 66588 | 114428 | 47840 |
| control-3 | 30 | 47776 / 47776 / 47776 | 65992 / 66652 / 66684 | 114460 | 47776 |

**The long recording exceeded the 40 MiB active core target in all six trials.** Median whole-run peak RSS was 54.1 MiB with intros and 46.7 MiB without them. The 7.4 MiB difference is close to the cost of the queued prefixes. The [current buffer](../src/youtube/direct/transfer.rs) retains 35.0 MiB of encoded audio for offline playback and rewind. In long-3, anonymous RSS was 45,692 KiB compared with 38,112 KiB in control-3. Neither process reported swap during that window. Disabling queue preparation alone cannot close the gap. A lower current-song cap would affect offline playback and rewind and needs a separate decision.

Each completed short queue run started 17 songs in order, reused one decoder and closed cleanly. The first retry and successful continuation requested byte 102,030 for short songs and 524,288 for long songs. Ready prefixes reached 7,958,366 bytes at queue boundaries, within 8 MiB. The test counted 14 core descriptors at warm handoffs, including its open descriptor directory. FFmpeg peaked at 52,820 KiB in the long recording setup. No helper besides mpv appeared during the measurement windows.

The host ran concurrent jobs and used compressed swap. Several processes lost resident pages together, particularly during queue-1 and long-1. A lower late RSS alone cannot establish that the allocator returned memory. Swap and anonymous RSS counters were added partway through testing. Missing fields mean unmeasured. Helpers shorter than the sampling interval may be missed.

A separate control ran without the external sampler. With 40 distinct ten-second songs on repeat, all 42 starts stayed in order through a wrap. The first retry resumed at byte 51,127 after the injected cutoff and 503. The test recorded 14 descriptors at warm handoffs, one decoder, a maximum of 7,975,929 bytes of intros and clean shutdown at 417.77 seconds. This checks queue behavior without sampling. The shorter tracks preclude a direct memory comparison.

The three 330-second runs had 5,815,729 bytes ready at the first natural end, enough for 19 intros. After [scheduling](../src/youtube/session/player.rs) was decoupled from redraws, three 65-second runs with the same 20-second fixture reached 7,958,366 bytes or 26 intros at the first transition (19,645, 19,677 and 19,672 ms from session start). All three stayed at that level for starts three and four, resumed at byte 102,030 and closed cleanly. The header delay on loopback is negligible. Live preparation still depends on resolver and media latency.

**Queue wrap after the [immediate skip change](#automated-playback-checks).** The [905-second session](benchmarks/phase6-1-session/early-skip.txt) played the same 20-second fixture with normal preparation. It resumed at byte 102,030, made 46 starts in order with one decoder, wrapped the queue and closed cleanly. All 45 handoffs had 7,958,366 intro bytes and 14 descriptors. Across [874 samples](benchmarks/phase6-1-session/early-skip.jsonl.gz) from seconds 30–905, core RSS stayed at 20,224 KiB, peak mpv RSS was 63,080 KiB and peak combined PSS was 65,483 KiB. Core CPU averaged 0.063% of one CPU. Core anonymous RSS ended at 10,392 KiB with no reported swap. This test covers sustained natural playback. The paired manual skips run separately.

#### Long recording recheck · 2026-12-24

One new pair on modified `44efa91` used the same Linux release protocol and 36,652,436-byte recording above, Rust 1.96.0 and Cargo.lock SHA-256 `67ce46d778bbca14c67e9b129add682596984893c3474e93e31bb682b4fa0c17`. The silent transfer suite ran concurrently. Both runs resumed at byte 524,288, reached 65 seconds and closed cleanly. The sampler took 30 observations per run from seconds 35–65. RSS is in KiB. CPU is the change in process ticks over that window as a percentage of one core.

| Queue intros | Core RSS p50 / peak | mpv RSS p50 / peak | Core CPU | mpv CPU |
|---|---:|---:|---:|---:|
| Enabled | 56080 / 56080 | 66212 / 66912 | 0.034% | 0.344% |
| Disabled | 48584 / 48584 | 66204 / 66904 | <1 tick | 0.344% |

Core RSS peaked at 54.8 MiB with intros and 47.4 MiB without them, including startup. The 7,496 KiB difference is consistent with the earlier trials. Both exceed 40 MiB. Neither process reported swap during the sampled window. The core CPU difference amounts to one tick, too small to establish a trend. The synthetic resolver runs separately from this fixture.

#### Eight-hour playback check

**2026-12-20 to 2026-12-21 · Linux.** This normal-speed run began before the resolver, decoder and skip changes. The [run log](benchmarks/phase6-1-session/soak.txt) records 160 starts in order with one decoder, three queue wraps and 175 seconds of playback on the last song. The test stopped at 28,800.798 seconds and verified that mpv exited and the core descriptor count returned to baseline. All 159 handoffs recorded 14 descriptors and 7,943,000 intro bytes. The initial transfer resumed at byte 524,288 after the disconnect and 503. Each generated song was 180 seconds and 3,665,996 bytes.

The [five-second samples](benchmarks/phase6-1-session/soak.jsonl.gz) gave 5,753 observations from seconds 30–28,800. Core RSS measured 18,420 / 19,476 / 23,136 KiB at p50 / p95 / max. The peak including startup was 22.6 MiB, under the 40 MiB core target for this fixture. mpv RSS measured 24,804 / 30,520 / 67,264 KiB. Simultaneous tree RSS peaked at 90,400 KiB and combined PSS at 52,906 KiB. Core CPU averaged 0.043% of one CPU.

Median core RSS rose from 12,340 KiB in the first five minutes after settling to 18,140 KiB in the last 60 samples. The host used swap, so RSS alone overstates the change in retained memory. A [second sampler](benchmarks/phase6-1-session/swap.jsonl.gz) started about 194 seconds into the same run and took 2,861 samples ten seconds apart. Core anonymous RSS plus swap rose from 13,696 to 14,332 KiB and held at 14,332 KiB for the last 3½ hours. This is a proxy for retained memory. The test found no continuing growth in that period. It covers generated playback, one injected failure and normal shutdown. Live provider recovery, repeated failures under sustained load and long recordings remain separate questions.

#### Live listening on Linux

The owner heard the affected song, retained the queue and confirmed forward and backward seeking in the read-only, no-cache, no-config release before the timing changes. One six-minute observation began during that signed-in session. The [sampler](../tools/sample_player.py) polled at 250 ms intervals. It identified mpv separately and combined other children without reading arguments. Only aggregates are published. Raw counters stay local. Rows below count samples where that role was present. Values are KiB.

| Role | Samples | RSS p50 / p95 / max | Peak PSS | Descriptor range |
|---|---:|---:|---:|---:|
| Core | 1,432 | 16360 / 19880 / 19880 | 16352 | 13–22 |
| mpv | 1,375 | 70852 / 76412 / 76412 | 58873 | 4–28 |
| Other helpers combined | 62 | 65176 / 106764 / 116512 | 90860 | 3–9 |
| Simultaneous tree | 1,432 | 87204 / 96292 / 198180 | 152422 | 13–58 |

The core averaged 0.075% of one CPU and peaked at 19.4 MiB RSS. At most one mpv and two other children appeared together. The combined tree peaked at 193.5 MiB summed RSS and 148.8 MiB proportional memory. A second observer sampled every five seconds. It saw the same core peak in 60 samples from seconds 140–440 after attachment but missed the short tree peak. The windows overlap. No process counter establishes uninterrupted sound or which response the service returned.

After the resolver and decoder changes, the owner restarted and reported faster playback, some remaining delay and an error. A new six-minute window used the same 250 ms interval. This build preceded the queue scheduling change. Song choices and the timing of requests were uncontrolled, so the two windows cannot isolate the cost of the changes.

| Role | Samples | RSS p50 / p95 / max | Peak PSS | Descriptor range |
|---|---:|---:|---:|---:|
| Core | 1,431 | 21048 / 21060 / 21060 | 17619 | 13–19 |
| mpv | 1,400 | 79336 / 81912 / 81944 | 65306 | 7–28 |
| Other helpers combined | 51 | 48044 / 105972 / 113352 | 89642 | 3–8 |
| Simultaneous tree | 1,431 | 100396 / 102964 / 205832 | 162491 | 13–55 |

Core CPU averaged 0.036% of one CPU. Core RSS peaked at 20.6 MiB, with up to one mpv and two other children. The tree peaked at 201.0 MiB summed RSS and 158.7 MiB proportional memory.

#### Live playback timings

**2026-12-21 · Linux.** The owner used the optimized release with a read-only, no-cache sign-in and the [timing configuration](../examples/playback-timing.toml). The first 11 completed actions in this session reached Playing. The [local markers](troubleshooting.md#reading-signed-in-player-errors) measure worker start or seek intent to positioned decoder state at millisecond resolution. These measurements exclude time spent handling input before the worker starts and audio device latency. No earlier live timing baseline is available. The [loopback test](#automated-playback-checks) uses different conditions.

| Path | Observations | Time to Playing, ms |
|---|---:|---:|
| Initial start with denied link and successful refresh | 1 | 2,874 |
| Switch with prepared intro | 2 | 7–8 |
| Switch with link ready in the same millisecond | 1 | 53 |
| Switch waiting for link and previous decoder | 2 | 1,255–1,299 |
| Other starts with link ready in the same millisecond | 4 | 53–54 |
| Seek | 1 | 47 |

The first link was denied 1,052 ms into startup. A replacement took another 1,582 ms, opening took 228 ms and positioning took 12 ms. The two slow switches spent 1,143 and 1,128 ms respectively waiting for the link and previous decoder, then 107 and 166 ms opening and 5 ms positioning. The log measures lookup and shutdown together. This small sample shows the advantage of prepared audio but cannot predict how frequently the queue will be ready. A successful link refresh does not test recovery from a live network outage.

A separate six-minute sample began after these actions. Across 1,432 observations at 250 ms intervals, core RSS peaked at 24.0 MiB, mpv at 73.8 MiB and the simultaneous tree at 167.8 MiB summed RSS or 137.0 MiB PSS. Raw timing and memory logs remain local.

### Resolver reuse and saved audio

**Phase 6.1 · Linux · 2026-12-21.** The [release check](../tools/check_streaming.py) ran with `--seconds 35 --track 12`. The [resolver test](../src/youtube/direct/worker.rs) loads the installed yt-dlp 2026.12.06 module and injects synthetic format metadata before extraction. It selects a WebM audio stream first, then a combined MP4 when the only other format lacks audio. The [saved recording test](../src/youtube/direct/transfer/tests.rs) uses a four-second generated WebM and a fresh silent mpv each time. Any lookup on replay fails the test.

| Path | Trials | Median ms | p95 ms |
|---|---:|---:|---:|
| Start resolver process and load module | 1 | 135.399 | — |
| Reuse resolver for synthetic format selection | 5 | 1.250 | 1.962 |
| Read saved song and start a fresh decoder | 5 | 42.947 | 45.594 |
| Immediate skip with 100 ms response delay | 5 | 2.255 | 2.475 |
| Same skip with preparation disabled | 5 | 105.686 | 106.192 |

The 35-second session made three starts, resumed at byte 61,308 and recorded 14 descriptors at the third start. Peak RSS was 20,220 KiB for the core, 62,396 KiB for mpv and 82,192 KiB for the sampled tree. This session bypasses the resolver. In a separate helper run, RSS went from 59,356 KiB warm to 59,360 KiB after 128 additional synthetic lookups. The [runner](../tools/check_streaming.py) now records those two helper samples separately in `resolver_rss_kib`. Live extraction could have a different memory cost. The numbers cover local processing and positioned playback. They cannot establish a live speedup, time to audible sound or recovery on a particular YouTube song.

### Automated playback checks

**2026-12-24 · Linux recheck.** The modified `44efa91` release passed `python3 -B tools/check_streaming.py --seconds 35 --track 12` with 33 transfer and four decoder tests. With the 100 ms response delay described below, five immediate skips measured 2.270 ms median and 3.079 ms p95 with preparation, versus 105.604 and 105.894 ms without it. Five later prepared skips measured 4.370 and 4.664 ms. These intervals end at Playing. The short session resumed at byte 61,308, made four starts, held 15 descriptors at warm handoffs and recorded up to 8,092,689 intro bytes. Sampled core and mpv RSS peaked at 20,576 and 62,524 KiB respectively. The separate synthetic resolver measured 59,136 KiB warm and 59,140 KiB after 128 lookups.

**Phase 6.1 · Linux · 2026-12-20** — Run [check_streaming.py](../tools/check_streaming.py) from the repository root on the same host as the [session runs](#session-memory-and-recovery). It builds the default release with locked, cached dependencies, uses the [PTY demo](../tools/baseline.py), checks the local resolver version with empty input, verifies selection and start times against synthetic metadata and exercises the player on loopback with generated audio and silent mpv. It needs no login, external requests or manual inputs. The desktop account, cache and normal settings stay untouched.

```sh
python3 -B tools/check_streaming.py
```

A successful run replaces `target/phase61/streaming.json`. The [recorded run](benchmarks/phase6-1-session/streaming.json) includes raw microseconds, nearest-rank statistics, recovery tests and memory counters. The runner verifies the expected number of observations. It checks a successful seek followed by a rate-limited switch against the private log writer. A failed switch must produce an error and no successful duration. The final session samples memory every second from seconds 5–65 and verifies reconnect, natural transitions and cleanup. For a sustained run use `--seconds 28800 --track 180`. The [standalone sampler](../tools/sample_player.py) also retains time series.

The [control test](../src/youtube/session/tests/soak.rs) sends keys to the real session with a fake playlist, fresh decoder on the first song and a 100 ms delay per HTTP response. It skips 100 ms after Playing, waits 1.1 seconds on the second song for queue preparation, then skips again. Each early skip is paired with an identical skip with preparation disabled. Both must open exactly two ranges starting at byte zero, one per song. With preparation enabled the second request must already be in progress or complete before the skip. The timer begins when the test sends the key and ends at Playing on that generation or a confirmed five-second seek. The 100 ms, 1.1 s and seek settling waits are outside the timers. The test bypasses live resolution. The separate demo uses 120×35, five warm-ups and 50 fresh processes with warm OS caches.

| Measurement | Trials | Median ms | p95 ms |
|---|---:|---:|---:|
| Demo launch to frame | 50 | 1.295 | 1.548 |
| First selection | 5 | 108.687 | 109.420 |
| Immediate skip with preparation disabled | 5 | 105.761 | 106.359 |
| Immediate skip | 5 | 2.331 | 2.383 |
| Prepared skip | 5 | 4.811 | 4.892 |
| Seek forward | 5 | 1.339 | 1.454 |
| Seek backward | 5 | 1.303 | 1.551 |

**Immediate skip.** The [previous run](benchmarks/phase6-1-session/before-early-skip.json) measured 105.768 ms median and 106.253 ms p95. Starting the next eligible lookup earlier and taking over a matching response cut the median by 97.8% with this timing. All five skips reused the opening request. This case lets the player overlap nearly the entire simulated round trip with playback. A skip before preparation, a different selection or a slower server can still require a new request. An in-flight intro can add up to 15 ms waiting for headers before fallback. A [clock-controlled test](../src/youtube/direct/streams.rs) started two background requests across 12 selections spaced 100 ms apart with a queue revision on each.

The [prepared format switch](#first-selection-and-manual-switches) took 1.833 ms with reuse and 34.417 ms with restart at the median. On the [750 ms natural-end fixture](#private-audio-transitions), the median Playing-to-Playing interval was 792.610 ms with a ready intro and decoder reuse. The 446.154 ms end-to-Playing interval includes draining the previous output. These measurements cannot establish the silent gap, speaker latency or live YouTube response time. Small samples have p95 equal to max. The longer synthetic session ran concurrently.

### First selection and manual switches

**Phase 6.1 · Linux · 2026-12-20** — Same working tree, host and release profile as the [session runs](#session-memory-and-recovery). Run with the reviewed local yt-dlp installation for the first check. Neither command makes a provider request.

```sh
cargo test --locked --offline --release --bin vibes resolver_preflight -- --ignored --nocapture
cargo test --locked --offline --release --bin vibes measure_manual_switch -- --ignored --nocapture
```

**First song.** Five pairs on the same host measured [version verification](../src/youtube/direct/resolver.rs) from an empty session cache and then the path and installation recheck. The median fell from 267.446 ms to 0.015 ms for this step if the local check finished before selection. An earlier click shares the unfinished probe. This measures a cold application cache with an uncontrolled OS cache. Sign-in, actual link resolution, fetching media and audio output remain outside this timer.

**Manual switch.** The [fixture](../src/youtube/direct/transfer/tests/measurements.rs) switches from playing an eight-second WebM tone to a prepared eight-second MP4. Both songs are in RAM. The timer starts at replacement and ends when silent mpv reports Playing for the next generation. The control closes the old worker and starts a fresh decoder with the same ready audio. The test verifies the original PID survives only in reuse trials and disappears on close. Three runs of five alternating pairs gave a combined median of 35.804 ms with restart and 1.876 ms with reuse. The last run measured the final build after extracting the shared stop and test helpers. These times exclude input, rendering, service latency and physical audio output. An uncached song still needs a resolver and media request.

Raw timings in microseconds, in collection order. With these sample sizes nearest-rank p95 equals max.

| Step | Run | Samples | p50 | p95 / max |
|---|---|---|---:|---:|
| Version probe | 1 | 326394, 264335, 264800, 271155, 267446 | 267446 | 326394 |
| Recheck | 1 | 14, 15, 15, 15, 15 | 15 | 15 |
| Restart | 1 | 35037, 33882, 34338, 35396, 34736 | 34736 | 35396 |
| Reuse | 1 | 1773, 1731, 1951, 1784, 1906 | 1784 | 1951 |
| Restart | 2 | 36357, 35808, 35883, 35508, 39342 | 35883 | 39342 |
| Reuse | 2 | 1853, 2208, 1799, 1886, 1852 | 1853 | 2208 |
| Restart | 3 | 40460, 36737, 35804, 37855, 35706 | 36737 | 40460 |
| Reuse | 3 | 1979, 1933, 1860, 1876, 2062 | 1933 | 2062 |

### Resolver selection

**Phase 6.1 · Linux · 2026-12-14** — CachyOS x86_64, kernel 7.3.7-2-cachyos, Ryzen 7 9800X3D, Cargo 1.96.0. Default frozen release on `f2c2d99` with the [resolver changes](phase-6.md#resolver-selection), 6,721,520 bytes. The offline audio check with a synthetic registration and both helper paths took 260, 266 and 260 ms wall time including startup. Checking only the mismatched system copy took 152 ms and failed as expected. The probes run on explicit audio checks and the first fresh resolution, outside the UI thread during playback. A [fixture](../src/youtube/direct/resolver.rs) counted one probe per installation across two selections with an unchanged second installation.

One [silent local playback](../tools/check_playback.py) run used a generated 180-second WAV and a 120×35 PTY. Each 30-second sample followed 30 seconds settling. Paused playback produced zero terminal frames. Playing produced 30 frames, with 0.021% core CPU and 0.114% mpv CPU on a one-core scale. Peak RSS was 7,704 KiB for the core and 62,832 KiB for mpv. Combined playing PSS was 37,677 KiB. Concurrent checks could affect timing. These samples exclude live network playback and resolver resource use.

### Player log measurements

**Phase 6.1 · Linux · 2026-12-14** — Repeated the [release checks](phase-6.md#player-log-checks) using the same 120×35 terminal, five warm-ups, 50 launches, 1,000 inputs and 30-second samples after 30 seconds settling. Builds and tests ran concurrently. Desktop first-frame p95 was 4.105 ms during that run and 1.489 ms over another 50 warm launches after the other jobs finished. Both demos and both silent local players drew zero frames while paused. These steady samples exclude active error reporting. The writer starts on the first diagnostic.

| Metric | Desktop | Minimal |
|---|---:|---:|
| Stripped executable, bytes | 6,705,128 | 6,233,424 |
| Warm first frame, p50 / p95, ms | 1.630 / 4.105 | 1.149 / 1.314 |
| Navigation, p50 / p95, ms | 0.074 / 0.090 | 0.074 / 0.093 |
| Simulated playback CPU, % of one core | 0.0242 | 0.0255 |
| Local playback core / mpv CPU, % of one core | 0.0497 / 0.2490 | 0.0582 / 0.3022 |

Local samples are in `target/log-demo.json`, `target/log-audio.json`, `target/log-minimal-demo.json`, `target/log-minimal-audio.json` and `target/log-warm.json`. These generated files are ignored by Git.

### Phase 6.1 · 2026-12-14 · Linux player

The [Linux checks](phase-6.md#phase-61-checkpoint) used Rust 1.96.0 on CachyOS x86_64, kernel 7.3.7-2-cachyos. The default and all-feature release binaries matched. The 120×35 PTY test measured 50 warm launches after five warm-ups and 1,000 alternating `s` and `w` inputs. Each idle or playing sample used 30 seconds to settle and 30 seconds to measure. The audio test used a generated WAV and mpv null output.

| Metric | [Desktop demo](benchmarks/phase6-1-demo.json) and [audio](benchmarks/phase6-1-audio.json) | [Minimal demo](benchmarks/phase6-1-minimal-demo.json) and [audio](benchmarks/phase6-1-minimal-audio.json) |
|---|---:|---:|
| Stripped executable, bytes | 6,646,880 | 6,175,440 |
| Warm first frame, p50 / p95 / max / standard deviation, ms | 1.280 / 1.379 / 1.491 / 0.055 | 1.120 / 1.297 / 1.356 / 0.067 |
| Navigation, p50 / p95 / max / standard deviation, ms | 0.074 / 0.087 / 0.199 / 0.011 | 0.075 / 0.110 / 0.321 / 0.019 |
| Paused demo core RSS, KiB | 7,272 | 6,612 |
| Simulated playback CPU, % of one core | 0.0150 | 0.0150 |
| Local playback core / mpv RSS, KiB | 7,436 / 62,880 | 6,844 / 62,996 |
| Local playback core / mpv CPU, % of one core | 0.0216 / 0.1061 | 0.0254 / 0.1099 |
| Local playback combined PSS, KiB | 39,717 | 33,123 |

Both demos and local players drew zero frames during the paused samples. The measured core values stayed inside the proposed budgets. Other checks ran concurrently, which can affect timing and shared memory accounting. Controlled cold starts, sustained workloads, live streaming and native platform comparisons remain open.

### Phase 6 · 2026-12-12 · Linux build options

On the [development host](phase-6.md#host-checks), the default and all-feature release binaries matched. The minimal build omitted Linux D-Bus support. Each used a fresh 120×35 PTY, five warm-ups, 50 measured launches and 1,000 separate `j` and `k` inputs while paused. Both playback runs used the same mpv executable, synthetic WAV and null output.

| Metric | [Default demo](benchmarks/phase6-demo.json) and [audio](benchmarks/phase6-audio.json) | [Minimal demo](benchmarks/phase6-minimal-demo.json) and [audio](benchmarks/phase6-minimal-audio.json) |
|---|---:|---:|
| Stripped executable, bytes | 5,659,944 | 5,191,080 |
| Warm first frame, p50 / p95 / max / standard deviation, ms | 1.027 / 1.250 / 1.358 / 0.080 | 0.845 / 0.973 / 1.341 / 0.083 |
| Navigation, p50 / p95 / max / standard deviation, ms | 0.070 / 0.111 / 0.342 / 0.024 | 0.070 / 0.087 / 0.323 / 0.011 |
| Paused demo core RSS, KiB | 6,272 | 5,608 |
| Simulated playback CPU, % of one core | 0.0135 | 0.0142 |
| Local playback core / mpv RSS, KiB | 6,320 / 61,344 | 5,676 / 61,248 |
| Local playback core / mpv CPU, % of one core | 0.0280 / 0.1175 | 0.0248 / 0.1006 |
| Local playback combined CPU, % of one core | 0.1455 | 0.1254 |
| Local playback combined PSS, KiB | 44,095 | 43,849 |

Each state settled for 30 seconds before a 30-second sample. Both builds drew zero paused frames and wrote zero paused terminal bytes for both demo and local playback. Each drew 30 frames during playback. Minimal saved 468,864 executable bytes. The earlier refactoring run measured 34,378 KiB combined PSS. Almost all the increase in this default sample came from mpv (30,702 to 40,467 KiB PSS with the same executable). Shared page accounting can vary with other processes. Recheck on an isolated host with an actual device.

Default navigation p95 rose from the earlier 0.088 ms to 0.111 ms. [Three more alternating runs per build](benchmarks/phase6-repeat.json) repeated the same warm-up, launch and input protocol. Default navigation p95 ranged from 0.083 to 0.120 ms and minimal from 0.087 to 0.095 ms. Warm startup p95 ranged from 1.073 to 1.176 ms and 0.937 to 1.010 ms respectively. The short runs fall inside the measured core budgets. Host load was uncontrolled. They cannot establish a lasting speed difference or cover cold starts, large libraries, sustained playback and the soak.

### Before project Phase 6 · 2026-12-12 · terminal and playback refactoring

The Linux development host ran the stripped default release in isolated 120×35 terminals. The three Cargo feature configurations produced the same release binary at this point. The profiling binary is separate. The [earlier demo](benchmarks/refactor-before-demo.json) and [earlier silent playback](benchmarks/refactor-before-audio.json) describe the same pre-change executable. The [updated demo](benchmarks/refactor-after-demo.json) and [updated silent playback](benchmarks/refactor-after-audio.json) describe the same rebuilt executable. The source and lockfile hashes match their respective trees. Both playback runs used the same mpv binary.

| Measurement | Before | After |
|---|---:|---:|
| Stripped executable, bytes | 5,549,928 | 5,658,872 |
| Warm first frame, 50 launches, p50 / p95 ms | 1.115 / 1.194 | 1.065 / 1.146 |
| Navigation, 1,000 inputs, p50 / p95 ms | 0.083 / 0.095 | 0.073 / 0.088 |
| Paused demo core RSS, KiB | 6,136 | 6,220 |
| Simulated playback CPU, % of one core | 0.0146 | 0.0142 |
| Local playback core RSS, KiB | 6,224 | 6,388 |
| Playing local audio, core / mpv CPU, % of one core | 0.0218 / 0.0916 | 0.0253 / 0.1001 |
| Playing local audio, combined PSS, KiB | 35,799 | 34,378 |

Each state settled for 30 seconds before a 30-second sample. Both versions recorded zero paused frames, zero terminal bytes and zero measured core CPU while paused in both scenarios. During playback the updated app drew 30 frames in each scenario. Warm startup and navigation were slightly faster in this sample. The binary grew by 108,944 bytes. Local playback used 164 KiB more core RSS and slightly more CPU. The measured core metrics remain inside the proposed budgets. These single runs cannot isolate the effect of an individual change or establish a sustained speedup.

```sh
cargo build --locked --offline --release
python3 -B tools/baseline.py --output target/refactor-demo.json
python3 -B tools/check_playback.py --formats --measure target/refactor-audio.json
```

These short runs on a shared development machine use the null audio output. They cannot establish real device latency, underrun rate, cold launch time, battery life or long-session stability.

### Phase 3 · 2026-12-12 · external player build

The [Linux demo run](benchmarks/phase3-handoff.json) used `python3 -B tools/baseline.py --output target/phase3-handoff-final.json` on the same development host with Rust 1.96 and the default release profile. Verified the source, lockfile and binary hashes. All three builds measured **5,264,136 bytes** stripped (+390,192 from the preceding build). The release analysis attributed 140.3 KiB of code to the dbus crate. System libdbus, the browser, its processes and desktop services are separate installation costs.

Over 50 warm starts the first frame took 1.072 ms p50 and 1.176 ms p95. Over 1,000 movements the figures were 0.081 and 0.099 ms. After 30 seconds settling in each state, paused RSS was 5,980 KiB with zero CPU time and no frames in the 30-second sample. Simulated playback produced 31 frames at 0.0154% of one core with a sampled peak of 6,044 KiB. Both used three threads, 16 descriptors and no children. The demo never contacts the portal. Browser, combined desktop cost and signed-in resource use remain unmeasured.

### Phase 3 · 2026-12-12 · player padding and divider build

The [demo run](benchmarks/phase3-padding.json) followed the Linux protocol used for the volume wheel build. Ran `python3 -B tools/baseline.py --output target/phase3-padding-clean.json` and verified binary, source and lockfile hashes before saving the report. All three stripped builds matched at **4,873,200 bytes** (+1,368).

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.936 | 1.001 | 1.034 |
| Demo navigation | 1000 | 0.081 | 0.096 | 0.159 |

The paused demo used 5,352 KiB RSS and 0.00000% of one core with no frames in 30 seconds. Simulated playback used 0.01657% of one core with 30 frames and 2,437 terminal bytes. Signal and terminal restoration checks passed. These measurements exclude divider clicks, wheel events, Help, live sign-in and YouTube requests.

### Phase 3 · 2026-12-12 · volume wheel build

The [demo run](benchmarks/phase3-volume.json) followed the Linux protocol used for the liked videos and logo build. Ran `python3 -B tools/baseline.py --output target/phase3-volume-clean.json` and verified binary, source and lockfile hashes before saving the report. All three stripped builds matched at **4,871,832 bytes** (+128).

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.934 | 1.021 | 1.287 |
| Demo navigation | 1000 | 0.083 | 0.098 | 0.280 |

The paused demo used 5,332 KiB RSS and 0.00014% of one core with no frames in 30 seconds. Simulated playback used 0.01481% of one core with 31 frames and 2,520 terminal bytes. Signal and terminal restoration checks passed. These measurements exclude wheel events, Help, live sign-in and YouTube requests.

### Phase 3 · 2026-12-12 · liked videos and logo build

The [demo run](benchmarks/phase3-likes.json) followed the Linux protocol used for the video details build. Ran `python3 -B tools/baseline.py --output target/phase3-likes-clean.json` and verified binary, source and lockfile hashes before saving the report. All three stripped builds matched at **4,871,704 bytes** (+7,584).

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.953 | 1.008 | 1.053 |
| Demo navigation | 1000 | 0.084 | 0.101 | 0.219 |

The paused demo used 5,276 KiB RSS and 0.00004% of one core with no frames in 30 seconds. Simulated playback used 0.01422% of one core with 30 frames and 2,453 terminal bytes. Signal and terminal restoration checks passed. These measurements exclude Help, live sign-in and YouTube requests.

### Phase 3 · 2026-12-12 · video details build

The [demo run](benchmarks/phase3-metadata.json) followed the Linux protocol used for the video search build. Ran `python3 -B tools/baseline.py --output target/phase3-metadata-clean.json` and verified binary, source and lockfile hashes before saving the report. All three stripped builds matched at **4,864,120 bytes** (+11,280).

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.959 | 1.058 | 1.425 |
| Demo navigation | 1000 | 0.083 | 0.099 | 0.336 |

The paused demo used 5,404 KiB RSS and 0.00015% of one core with no frames in 30 seconds. Simulated playback used 0.01621% of one core with 30 frames and 2,453 terminal bytes. Signal and terminal restoration checks passed. These measurements exclude live sign-in, search and playlist requests.

### Phase 3 · 2026-12-12 · video search preview build

The [demo run](benchmarks/phase3-search.json) followed the Linux protocol used for the playlist build. Ran `python3 -B tools/baseline.py --output target/phase3-search-clean.json` and verified binary, source and lockfile hashes before saving the report. All three stripped builds matched at **4,852,840 bytes** (+14,352).

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.961 | 1.056 | 1.166 |
| Demo navigation | 1000 | 0.083 | 0.105 | 0.230 |

The paused demo used 5,460 KiB RSS and 0.00004% of one core with no frames in 30 seconds. Simulated playback used 0.01554% of one core with 31 frames and 2,520 terminal bytes. Signal and terminal restoration checks passed. These measurements exclude live sign-in, search and playlist requests.

### Phase 3 · 2026-12-12 · playlist browser build

The [offline run](benchmarks/phase3-playlists.json) used the same Linux checkout protocol as the sign-in preview. The three release builds matched at **4,838,488 bytes** (+10,688). Discarded the first sample because the size analyzer had replaced the stripped executable. Rebuilt with `cargo build --release --locked --offline`, reran `python3 -B tools/baseline.py --output target/phase3-playlists-clean.json` and verified the release, source and lockfile hashes before saving the report.

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.937 | 1.029 | 1.244 |
| Demo navigation | 1000 | 0.084 | 0.093 | 0.341 |

The paused demo used 5,316 KiB RSS and 0.00000% of one core with no frames in 30 seconds. Simulated playback used 0.01365% of one core with 30 frames and 2,453 terminal bytes. Signal and terminal restoration checks passed. These measurements exclude the live sign-in and playlist views.

### Phase 3 · 2026-12-12 · sign-in preview build

[Demo benchmark](benchmarks/phase3-login.json) under the same Linux release protocol as the setup build. Ran `python3 -B tools/baseline.py --output docs/benchmarks/phase3-login.json` on the uncommitted checkout. All three builds matched at **4,827,800 bytes**, up 2,781,456 bytes with the [HTTPS and sign-in dependencies](dependencies.md). The stripped binary remains below 10 MiB. Terminal restoration and signal checks passed.

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.945 | 0.997 | 1.064 |
| Demo navigation | 1000 | 0.084 | 0.096 | 0.549 |

Observed 5,232 KiB RSS and peak RSS, 3 threads, 16 descriptors and zero children at sampling points. Over the two 30 s windows the paused demo produced zero frames with no measurable CPU time. Simulated playback used 0.01526% of one core with 30 frames and 2,453 terminal bytes. The browser, live authentication and playlist requests were outside these measurements.

### Phase 3 · 2026-12-12 · offline setup build

The [demo run](benchmarks/phase3-demo.json) used `python3 -B tools/baseline.py --output docs/benchmarks/phase3-demo.json` on the same Linux development host with a direct 120×35 PTY, release settings as in Phase 2 and no Git commit. All three builds were byte-identical at **2,046,344 bytes** (+14,720 from the Phase 2 sample follow-up). No dependency or feature tree change. The harness also checked signal exits and terminal restoration.

| Measurement | Samples | p50 ms | p95 ms | Max ms |
|---|---:|---:|---:|---:|
| Warm first frame | 50 | 0.937 | 1.067 | 1.149 |
| Demo navigation | 1,000 | 0.083 | 0.112 | 0.389 |

After 30 s settling per state, both 30 s windows showed 4,608 KiB RSS and peak RSS at sampling points, 3 threads, 16 descriptors and zero children. Paused CPU was 0.00004% of one core with no frames. Simulated playback used 0.01516% with 31 frames and 2,520 terminal bytes. The sample covers the offline demo only. Cold startup, sustained playback and live traffic remain unmeasured.

### Phase 2 · 2026-12-12 · local playback

[Decoder and core samples](benchmarks/phase2-audio.json) and [demo samples and build fingerprints](benchmarks/phase2-demo.json) share one binary. No Git commit existed. The stripped executable was **2,032,128 bytes (1.94 MiB)**, up 209,216 bytes from the shortcut build. No-default, default and all-feature builds were byte-identical. There are no separate feature tiers yet.

- CachyOS x86_64, Linux 7.3.7-2-cachyos, Ryzen 7 9800X3D, 8 cores / 16 threads, RAM 32,013,000 KiB. Direct 120×35 xterm-256color PTY, Bash, Python 3.14.10. Developer machine with concurrent activity.
- Rust and Cargo 1.96.0, optimization 3, thin LTO, one codegen unit, unwind, symbols stripped. System mpv 0.42.0 and FFmpeg 9.1. Tokio now uses `process`, `net` and `io-util` for the child and local socket. The feature tree includes socket2 and bytes. `cargo bloat` attributed about 291 KiB of text to vibes, 199 KiB to clap_builder and 103 KiB to Tokio in its analysis build.
- Reproduce with `cargo build --release --locked`, `python3 -B tools/check_playback.py --formats --measure target/audio.json` and `python3 -B tools/baseline.py`. The [playback test](../tools/check_playback.py) runs `--plain --no-config play --silent` with one generated 180 s mono 16 kHz 16-bit WAV (5,760,044 bytes). One 30 s sample per state after 30 s settling. Null output keeps the physical device out of these timings.

| State | Core RSS / peak KiB | mpv RSS / peak KiB | Summed RSS KiB | Total PSS KiB | Core CPU | mpv CPU | Combined CPU | Frames / bytes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Paused | 4,776 / 4,776 | 61,492 / 61,492 | 66,268 | 33,298 | 0% | 0.00113% | 0.00113% | 0 / 0 |
| Playing | 4,780 / 4,780 | 61,504 / 61,504 | 66,284 | 34,186 | 0.02481% | 0.09949% | 0.12431% | 31 / 2,300 |

CPU uses per-thread procfs scheduler time on a one-core scale. End-of-window RSS sums double-count shared pages. PSS apportions them across processes. At the sample points the core had 2 threads and 15 descriptors, its one child had 7 threads and 8 descriptors. These figures exclude audio servers and other users of shared libraries.

The [demo harness](../tools/baseline.py) exercised the same seed 17 catalog, config watcher and keyboard workload as the shortcut build.

| Demo latency in ms | N | p50 | p95 | Max | Population SD |
|---|---:|---:|---:|---:|---:|
| Warm first frame | 50 | 0.937 | 1.029 | 1.084 | 0.039 |
| Cursor move | 1,000 | 0.084 | 0.131 | 0.163 | 0.015 |

Demo RSS and peak were 4,604 KiB (+152 KiB) with 3 threads, 16 descriptors and no children at sampling points. Paused output and measured CPU were zero. Simulated playback used 0.01359% CPU and produced 30 frames (2,453 bytes) in 30 s. First-frame and cursor p95 rose from 0.932 and 0.105 ms respectively. Both remain within target on this host. Repeat on controlled runners before attributing the changes. Cold starts, real-device resource costs, scale, long runs, other platforms and installed dependency sizes remain open.

### Phase 1 · 2026-12-12 · offline only

[Raw samples and SHA-256 fingerprints](benchmarks/phase1.json) · [Linux PTY harness](../tools/baseline.py). No Git commit existed. The manifest, lock, ten source files and stripped executable are identified in the sample file. Reproduce from the project root using `cargo build --release --locked` and `python3 -B tools/baseline.py`. The harness now writes `target/baseline.json` unless given `--output`.

- Local CachyOS x86_64, Linux 7.3.7-2-cachyos, AMD Ryzen 7 9800X3D, 8 cores / 16 threads, 32,013,000 KiB RAM, performance governor observed. Uncontrolled developer machine, concurrent work possible. Bash, Python 3.14.10, direct 120×35 pseudo-terminal, xterm-256color, truecolor, no NO_COLOR, SSH or tmux.
- Rust and Cargo 1.96.0, release optimization 3, thin LTO, one codegen unit, unwind and stripped symbols. No-default, default and all-feature builds were byte-identical at **1,547,472 bytes (1.48 MiB)**. The application has no feature tiers yet. All three execute the same offline subset.
- Seed 17, Night Lines (24 tracks), three initial queue entries, original timed lyrics, 120 results for `night` in 50-row pages. No audio sink, config overrides, live client, AI, persistent cache or player helper. Resource counts are for the core. No children observed at the four sample points, so the observed combined tree equals the core.

| Latency in ms | N | p50 | p95 | Max | Population SD |
|---|---:|---:|---:|---:|---:|
| Warm first frame | 50 | 0.782 | 0.889 | 0.927 | 0.043 |
| Cursor move | 1,000 | 0.074 | 0.093 | 0.376 | 0.016 |

Five startup warm-ups excluded. Used monotonic timing from process launch or key injection through the frame's final cursor-hide bytes at the PTY. The startup check also requires the offline label. Alternated j and k with playback paused, waiting for each response. These observations exclude terminal emulator painting. Percentiles use nearest rank.

| State after 30 s settling | Wall time | CPU time | One core | RSS / peak | Frames | PTY bytes |
|---|---:|---:|---:|---:|---:|---:|
| Paused | 30.030 s | 0 ms observed | 0% | 4,172 / 4,172 KiB | 0 | 0 |
| Simulated clock | 30.000 s | 3.867 ms | 0.0129% | 4,172 / 4,172 KiB | 31 | 3,099 |

Each state had two threads and 13 descriptors at both boundaries. Used the delta of summed task schedstat CPU nanoseconds and procfs VmRSS and VmHWM. Frame counts include updates at interval boundaries. The paused observation gives no evidence of periodic redraws. These initial measurements fit the corresponding provisional budgets on this host.

Normal quit, Ctrl+C, SIGINT, SIGHUP and SIGTERM returned the expected exit codes, restored termios and emitted cursor-show and alternate-screen exit sequences on the host. A sandboxed run accepted keyboard exits but timed out on external signals. The successful run used the same binary outside that sandbox. The cause remains unconfirmed.

**Pending** — Cold launches, independent request and I/O tracing, real audio and helper cost, installer footprint, separate reducer and drawing costs, repeated five-minute runs, controlled virtualization and contention, compiler and executor comparisons, large-list scenarios, soak testing and all native target lanes. No release budget or platform certification follows from this short run.

### Phase 1 input follow-up · 2026-12-12

[Raw samples and SHA-256 fingerprints](benchmarks/phase1-input.json) for the same Linux PTY protocol with mouse reports enabled and the default Vim keymap. The harness now includes nested Rust modules and checks mouse teardown on keyboard and signal exits. The stripped binary was 1,575,560 bytes (1.50 MiB) across all feature combinations.

| Latency in ms | N | p50 | p95 | Max | Population SD |
|---|---:|---:|---:|---:|---:|
| Warm first frame | 50 | 0.838 | 0.906 | 0.983 | 0.037 |
| Cursor move | 1,000 | 0.077 | 0.103 | 0.295 | 0.016 |

RSS and peak were 4,208 KiB with two threads, 13 descriptors and no children at all four sample points. Paused for 30.030 seconds, the app sent zero frames and accrued no measured CPU time. In 30.000 seconds of simulated playback, the app sent 31 frames (3,099 bytes) and used 3.983 ms of CPU time (0.0133% of one core). No pointer traffic was injected during these intervals. [Mouse input checks](../tools/check_input.py) exercise event handling separately. The measurement limits above still apply.

### Phase 1 visual and input review · 2026-12-12

[Raw samples and SHA-256 fingerprints](benchmarks/phase1-refined.json) use the same host protocol, with button reporting enabled and drag tracking disabled. The stripped binary was 1,600,472 bytes (1.53 MiB).

| Latency in ms | N | p50 | p95 | Max | Population SD |
|---|---:|---:|---:|---:|---:|
| Warm first frame | 50 | 0.821 | 0.929 | 0.936 | 0.037 |
| Cursor move | 1,000 | 0.082 | 0.100 | 0.376 | 0.018 |

RSS and peak were 4,196 KiB at all four sample points with two threads, 13 descriptors and no children. Over 30.030 seconds paused there were zero frame bytes and no measured CPU time. In 30.000 seconds of simulated playback, the app sent 31 frames (2,520 bytes) and used 4.281 ms of CPU time (0.0143% of one core). Normal quit, Ctrl+C, SIGINT, SIGHUP and SIGTERM passed the host restoration checks. These samples exclude physical mouse input, emulator painting and real audio.

### Phase 1 live shortcuts · 2026-12-12

[Raw samples and SHA-256 fingerprints](benchmarks/phase1-shortcuts.json) use the same release profile, fixture and Linux PTY protocol. The harness selects [a fixed config](../examples/shortcuts.toml) with the Vim preset and the native watcher active. It records the config hash alongside the Rust sources. Run `cargo build --release --locked` and `python3 -B tools/baseline.py` from the project root. No commit was available.

| Latency in ms | N | p50 | p95 | Max | Population SD |
|---|---:|---:|---:|---:|---:|
| Warm first frame | 50 | 0.878 | 0.932 | 0.990 | 0.029 |
| Cursor move | 1,000 | 0.083 | 0.105 | 0.309 | 0.012 |

The stripped binary was 1,822,912 bytes (1.74 MiB). All four samples showed 4,452 KiB RSS and peak RSS, three threads, 16 descriptors and zero children. Compared with the previous run, this build used 256 KiB more RSS, one additional thread and three more descriptors. The 30.030 s paused window showed zero frames, zero terminal bytes and zero measured CPU time. In 30.001 s of simulated playback, the process used 4.077 ms CPU (0.0136% of one core) and sent 30 frames (2,453 bytes).

Quit, Ctrl+C, SIGINT, SIGHUP and SIGTERM passed the host cleanup checks. The latency samples measure navigation. File saves use a separate 100 ms delay to combine editor events. The [input checks](../tools/check_input.py) exercise live edits separately. Native emulator timing, macOS, cold starts, audio and long soaks remain open.

## YouTube Music buffer size · 2026-12-17

The [private player](authentication.md#private-audio-preview) retains the current encoded track in memory as it arrives, up to its full length. The Linux [seek fixtures](../src/youtube/direct.rs) generate 240 seconds of a 120 Hz tone at a target 160 kbit/s. Counting FFmpeg output gave 4,887,716 bytes (4.66 MiB) for WebM/Opus and 4,854,875 bytes (4.63 MiB) for fragmented MP4/AAC. Actual files vary with bitrate, duration and container.

These counts exclude allocator overhead, HTTP buffers, the core and mpv. The decoder retains its separate 4 MiB forward and 2 MiB backward cache settings. The largest accepted audio payload alone is 128 MiB and can exceed the proposed core target. Measure process-tree memory separately alongside startup and transition latency before a wider release.
