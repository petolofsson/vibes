# Performance protocol and trend log

[BRIEF `07](../BRIEF.md#performance) supplies proposed targets pending measurement. Track core, each helper and the combined tree separately. Never infer one from the others.

| Metric | Proposed target | Measurement definition |
|---|---|---|
| Stripped core | <10 MiB | Exact bytes of release executable after stripping. Report archive and installed dependency delta separately |
| Core RSS | <20 MiB idle, <40 MiB active | Sample settled no-playback state and workloads separately, include peaks and allocator retention |
| Core CPU | <0.1% idle, <1% steady playback | 100 × process CPU seconds / wall seconds on a one-core scale |
| First interactive frame | <100 ms warm, <250 ms cold | Spawn to first flushed local frame accepting input. Exclude network. Report p50 and p95, propose p95 as decision metric |
| Input response | p95 <16 ms | Monotonic PTY injection to observed final frame bytes for that input. Also time reducer and render separately |
| Idle | No unnecessary redraw, poll or AI wakeup | Trace events, frame counts, timers, tasks, child launches and requests |
| Cache caps | 50 MiB metadata, 100 MiB art, 10 MiB lyrics | Check eviction including partial files. Report database, journal and state overhead separately. No persistent AI responses or audio by default |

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

#### Half-hour recording

The fixture allocates a 36,652,436-byte WebM/Opus tone at 160 kbit/s before taking the test process baseline. Each 10 MiB range incurs a 150 ms header delay. Timing starts when decoder startup and the initial request begin together. The test samples Linux VmRSS every 10 ms after the first headers, until the transfer is complete and playback reports at least one second. The core delta subtracts the fixture baseline. The simultaneous sum includes the full mpv process and can double-count shared pages. Samples can miss short spikes.

| Run | Playing, ms | Sample ends, ms | Baseline, KiB | Peak core delta, KiB | Peak mpv, KiB | Peak simultaneous delta, KiB |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 163 | 1203 | 44672 | 37808 | 63752 | 101560 |
| 2 | 161 | 1202 | 44624 | 37704 | 64032 | 101736 |
| 3 | 161 | 1202 | 44712 | 37636 | 63860 | 101496 |

Median time to Playing was 161 ms, with a maximum of 163 ms. Median peak core growth was 36.8 MiB and median peak mpv RSS was 62.4 MiB. The simultaneous increase peaked at 99.4 MiB. A long buffer alone can use most of the proposed 40 MiB active core budget. This test excludes normal UI costs and cannot establish sustained memory use or compliance with that target.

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
