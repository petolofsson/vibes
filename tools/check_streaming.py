"""Measure Linux release playback with generated audio, loopback and silent mpv."""
import argparse
from collections import Counter, defaultdict
from datetime import datetime
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile

from baseline import Demo
from sample_player import release_test_binary, stats

DIRECT = "youtube::direct::tests::"
TRANSFER = "youtube::direct::transfer::tests::"
MEASURE = TRANSFER + "measurements::"


def check(ok, message):
    if not ok:
        raise SystemExit(message)


def run(binary, env, name, *options, minimum=1):
    print("Checking", name, flush=True)
    completed = subprocess.run(
        [binary, name, "--test-threads=1", "--nocapture", *options],
        env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=360)
    output = completed.stdout
    totals = re.findall(r"test result: ok\. (\d+) passed", output)
    check(completed.returncode == 0 and totals and int(totals[-1]) >= minimum,
          f"{name} failed or missing\n{output[-1500:]}")
    return int(totals[-1]), output


def timings(binary, env):
    log, recoveries = check_diagnostics(binary, env)
    rows = {}

    def record(name, values, count=5):
        check(len(values) == count, f"Expected {count} observations for {name}, got {len(values)}")
        rows[name] = values
        s = stats(values)
        print(f"{name:32} {count:2d}  {s['p50']/1000:9.3f} {s['p95']/1000:9.3f} ms", flush=True)

    def add(name, output, pattern, count=5):
        record(name, [int(x) for x in re.findall(pattern + r"(\d+)", output)], count)

    def transition(name, output, flags):
        # mpv reports the end while buffered output is still draining.
        # Keep the whole Playing-to-Playing interval for the 750 ms tone.
        pairs = re.findall(r"intro_us=(\d+) " + flags + r" transition_us=(\d+)", output)
        record(name, [int(t) for _, t in pairs])
        record(name + ".start_to_start", [int(a) + int(t) for a, t in pairs])

    def measure(name, environment=env):
        return run(binary, environment, name, "--ignored", "--exact")[1]

    print("                                  n     median       p95")
    frames = []
    for _ in range(55):
        with Demo() as demo:
            frames.append(round(demo.frame() / 1000))
            demo.close()
    record("demo.first_frame", frames[5:], 50)
    # Only these offline resolver checks need the protected user installation.
    measure("youtube::direct::resolver::tests::prefer_untried_formats", os.environ)
    output = measure("youtube::direct::worker::tests::reuse_extractor", os.environ)
    add("resolver.synthetic_init", output, "worker_init_us=", 1)
    add("resolver.synthetic_warm", output, "worker_warm_us=")
    rss = re.search(r"worker_warm_kib=(\d+) worker_after_128_kib=(\d+)", output)
    check(rss, "Missing synthetic resolver memory samples")
    resolver_rss = dict(warm=int(rss[1]), after_128=int(rss[2]))
    print("Synthetic resolver RSS (KiB)", resolver_rss)
    output = measure(DIRECT + "resolver_preflight", os.environ)
    add("resolver.probe", output, "probe_us=")
    add("resolver.recheck", output, "recheck_us=")
    output = measure("youtube::session::tests::soak::measure_session_switches")
    for case in ("cold", "uncached", "skip", "prepared", "forward", "back"):
        add("controls." + case, output, f"case={case} playing_us=")
    output = measure(MEASURE + "measure_manual_switch")
    for reuse, label in (("false", "restart"), ("true", "reuse")):
        add("manual." + label, output, f"reuse={reuse} switch_us=")
    output = measure(MEASURE + "measure_transitions")
    for preload, opening in (("false", "cold"), ("true", "ready")):
        for reuse, label in (("false", "restart"), ("true", "reuse")):
            transition(f"end.{opening}.{label}", output, f"preload={preload} reuse={reuse}")
    output = measure(MEASURE + "measure_slow_handoff")
    for opening in ("SlowCold", "Partial"):
        transition("slow." + opening, output, f"opening={opening}")

    decoders, _ = run(binary, env, DIRECT, "--ignored", "--skip", "resolver_preflight", minimum=4)
    transfers, output = run(binary, env, TRANSFER, "--include-ignored", "--skip", "measurements",
                            "--skip", TRANSFER + "mid_song_", minimum=24)
    add("saved.cold_decoder", output, "saved_us=")
    for container in ("webm", "mp4"):
        add("buffered_1_to_3." + container, output, f"{container} buffered_1_to_3_us=", 1)
    add("refill_to_5", output, "refill_to_5_us=", 1)
    return dict(decoder_tests=decoders, transfer_tests=transfers + recoveries, samples_us=rows,
                resolver_rss_kib=resolver_rss,
                summary_us={name: stats(v) for name, v in rows.items()}, simulated_log=log)


def check_refresh_summary():
    # A rejected opening must count once if the replacement succeeds.
    def marker(ms, code, level="TIMING", component="stream"):
        return (f"2026-01-01T00:00:00.{ms:03}Z {level} component={component} "
                f"code={code} version=1\n")

    saved = [marker(0, "switch"), marker(4, "cache_ready"),
             marker(8, "decoder_ready"), marker(12, "playing")]
    check(log_summary(saved)["milliseconds"]["switch.cache.playing"] == stats([12]),
          "Missing cached switch")
    for lookup, stop in ((2, 3), (3, 2)):
        overlap = [marker(lookup, "lookup_ready"), marker(stop, "previous_stopped")]
        metrics = log_summary(saved[:1] + sorted(overlap) + saved[1:])["milliseconds"]
        check(metrics["switch.cache.lookup_ready"] == stats([lookup])
              and metrics["switch.cache.previous_stopped"] == stats([stop])
              and metrics["switch.cache.lookup_and_stop"] == stats([4])
              and metrics["switch.cache.playing"] == stats([12]), "Incorrect switch overlap")
        for invalid in (overlap[:1], sorted(overlap, reverse=True), overlap[:1] * 2):
            check(not log_summary(saved[:1] + invalid + saved[1:])["milliseconds"],
                  "Incomplete or out-of-order switch counted")
    rejected = [marker(0, "start"), marker(20, "link_ready"),
                marker(30, "link_denied", "WARN", "stream_refresh")]
    success = [marker(40, "availability_wait"), marker(60, "link_ready"),
               marker(80, "decoder_ready"), marker(85, "playing")]
    summary = log_summary(rejected + success)
    recover = rejected[-1:] + [marker(31, "recover")]
    for state in ("playing", "paused"):
        metrics = log_summary(recover + success[:-1] + [marker(85, state)])["milliseconds"]
        check(metrics[f"recover.link.{state}"] == stats([54])
              and metrics["recover.link.wait_and_lookup"] == stats([29]), "Missing first recovery")
    for interruption in (marker(34, "link_denied", "ERROR"), marker(34, "seek")):
        check(not log_summary(recover + [interruption] + success)["milliseconds"],
              "Interrupted recovery counted")
    resume = [marker(32, "denied_both_formats", "WARN", "stream_refresh"), marker(35, "resume")]
    metrics = log_summary(recover + resume + success)["milliseconds"]
    check(metrics["resume.link.playing"] == stats([50])
          and metrics["resume.link.wait_and_lookup"] == stats([25])
          and not any(k.startswith("recover.") for k in metrics), "Incorrect final resume")
    check(not log_summary(resume + [marker(36, "denied_after_resume", "ERROR")]
                          + success)["milliseconds"], "Failed resume counted")
    check(summary["milliseconds"] == {
        "start.refresh.link." + key: stats([value])
        for key, value in dict(playing=85, before_refresh=30, refresh_to_link=30,
                               open=20, position=5).items()
    }, "Missing or miscounted refreshed start")
    for interrupted in (rejected + [marker(40, "refresh_failed", "ERROR")],
                        rejected + [marker(25, "link_ready")], rejected[:2]):
        check(not log_summary(interrupted + success)["milliseconds"],
              "Invalid sequence counted as a refreshed start")


def check_diagnostics(binary, env):
    check_refresh_summary()
    # Exercise the log reader against the same isolated real writer as the
    # transfer regression. The synthetic switch gets a 429 after a good seek.
    with tempfile.TemporaryDirectory(dir="target") as folder:
        root = Path(folder).resolve()
        name = TRANSFER + "timing_log_distinguishes_a_failed_switch_from_a_successful_seek"
        child = dict(env, XDG_STATE_HOME=str(root), HOME=str(root), VIBES_TEST_TIMING_CHILD="1")
        run(binary, child, name, "--ignored", "--exact")
        recoveries, _ = run(binary, child, TRANSFER + "mid_song_", "--ignored", minimum=4)
        log = live_log(root)
    metrics = log["milliseconds"]
    check(log["diagnostics"] == {"stream.rate_limited": 1, "stream_refresh.link_denied": 4,
                                 "stream_refresh.denied_both_formats": 3, "stream.denied_after_resume": 1}
          and metrics.get("start.intro.playing", {}).get("n") == 5
          and metrics.get("seek.playing", {}).get("n") == 1
          and metrics.get("recover.link.playing", {}).get("n") == 1
          and metrics.get("resume.link.playing", {}).get("n") == 1
          and not any(k.startswith("switch") for k in metrics), f"Incorrect synthetic diagnostics {log}")
    return log, recoveries


def memory(directory, seconds, track):
    print(f"Sampling {seconds}s of playback with {track}s songs", flush=True)
    path = directory / "samples.jsonl"
    with path.open("w") as stream:
        result = subprocess.run(
            [sys.executable, "-B", "tools/sample_player.py", "--synthetic",
             "--seconds", str(seconds), "--track", str(track), "--interval", "1"],
            stdout=stream, stderr=subprocess.PIPE, text=True, timeout=seconds + 180)
    markers = result.stderr
    check(result.returncode == 0 and "test result: ok. 1 passed" in markers
          and "resumed_at=" in markers and "closed_after_ms=" in markers,
          f"Missing recovery or cleanup\n{markers[-1000:]}")
    starts = re.findall(r"start=(\d+) elapsed_ms=(\d+) intros=(\d+) fds=(\d+)", markers)
    check(len(starts) >= 3, "Too few natural transitions")
    report = dict(starts=len(starts), resumed_at_byte=int(re.search(r"resumed_at=(\d+)", markers)[1]),
                  peak_intro_bytes=max(int(s[2]) for s in starts),
                  warm_fds=sorted({int(s[3]) for s in starts[2:]}))
    samples = [s for s in map(json.loads, path.read_text().splitlines()) if 5000 <= s["ms"] < seconds * 1000]
    check(samples and samples[-1]["ms"] >= (seconds - 3) * 1000, "Incomplete memory recording")
    for role in ("core", "mpv", "tree"):
        groups = [[p for p in s["processes"] if role in ("tree", p["role"])] for s in samples]
        check(all(groups), f"Missing {role} samples")
        report[role] = {}
        for field in ("rss", "pss", "fds", "swap", "anon"):
            values = [sum(p[field] for p in g) for g in groups if all(p[field] is not None for p in g)]
            if values:
                report[role][field] = stats(values)
        print(role, "peak RSS (KiB)", report[role]["rss"]["max"])
    return report


def log_summary(lines):
    # No identifiers are recorded. Only pair uninterrupted, ordered sequences
    # from one player. Never reproduce log lines, timestamps or arbitrary text.
    values = defaultdict(list)
    failures = Counter()
    case = None
    for line in lines:
        match = re.fullmatch(
            r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z) (TIMING|ERROR|WARN) "
            r"component=(stream(?:_refresh|_preload|_resume)?|youtube|terminal) code=([a-z_]{1,48}) version=[\w.+-]+\n", line)
        if not match:
            case = None
            continue
        stamp, level, component, code = match.groups()
        # A resolver wait can also belong to a background preload.
        if level == "TIMING" and code == "availability_wait":
            continue
        if level != "TIMING":
            failures[f"{component}.{code}"] += 1
            if level == "ERROR":
                case = None
                continue
            if component != "stream_refresh" or not case:
                continue
        try:
            now = datetime.fromisoformat(stamp[:-1])
        except ValueError:
            case = None
            continue
        if level == "TIMING" and code in ("start", "switch", "advance", "seek", "recover", "resume"):
            case, start, stages, refresh = code, now, [], None
            overlap, last = {}, 0
        elif case:
            elapsed = round((now - start).total_seconds() * 1000)
            if elapsed < last or elapsed > 120000:
                case = None
                continue
            last = elapsed
            if level == "WARN":
                # One foreground refresh can replace an already opened link.
                # Preserve the original start, but reset the failed attempt's stages.
                if case.split(".")[0] in ("seek", "recover", "resume") or refresh is not None:
                    case = None
                else:
                    case = case.split(".")[0] + ".refresh"
                    refresh, stages = elapsed, []
            elif case == "switch" and code in ("lookup_ready", "previous_stopped") and code not in overlap:
                overlap[code] = elapsed
            elif code in ("intro_ready", "link_ready", "cache_ready") and not stages and case != "seek":
                # Older logs contain neither completion. Never infer one from the other.
                if len(overlap) == 1:
                    case = None
                    continue
                case += "." + code.removesuffix("_ready")
                stages.append(elapsed)
            elif code == "decoder_ready" and len(stages) == 1:
                stages.append(elapsed)
            elif code in ("playing", "paused") and (case == "seek" or len(stages) == 2):
                values[f"{case}.{code}"].append(elapsed)
                if stages:
                    for name, value in overlap.items():
                        values[f"{case}.{name}"].append(value)
                    if case.startswith(("recover.", "resume.")):
                        values[f"{case}.wait_and_lookup"].append(stages[0])
                    elif refresh is None:
                        values[f"{case}.lookup_and_stop"].append(stages[0])
                    else:
                        values[f"{case}.before_refresh"].append(refresh)
                        values[f"{case}.refresh_to_link"].append(stages[0] - refresh)
                    values[f"{case}.open"].append(stages[1] - stages[0])
                    values[f"{case}.position"].append(elapsed - stages[1])
                case = None
            else:
                case = None
    return dict(milliseconds={name: stats(v) for name, v in values.items()}, diagnostics=failures)


def live_log(root):
    if not root.is_absolute():
        root = Path.home() / ".local/state"
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    try:
        folder = os.open(root / "vibes", flags | os.O_DIRECTORY)
        try:
            directory = os.fstat(folder)
            check(directory.st_uid == os.getuid() and not directory.st_mode & 0o077,
                  "Expected a private player state directory.")
            fd = os.open("vibes.log", flags, dir_fd=folder)
        finally:
            os.close(folder)
        with os.fdopen(fd, "rb") as stream:
            meta = os.fstat(fd)
            check(stat.S_ISREG(meta.st_mode) and meta.st_nlink == 1 and meta.st_uid == os.getuid()
                  and stat.S_IMODE(meta.st_mode) == 0o600 and meta.st_size <= 1024 * 1024,
                  "Expected a private log.")
            return log_summary(stream.read(meta.st_size).decode("ascii", "replace").splitlines(True))
    except OSError:
        raise SystemExit("No readable private player log.") from None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=65, help="length of the memory check")
    parser.add_argument("--track", type=int, default=20, help="song length for the memory check")
    parser.add_argument("--live-log", action="store_true", help="summarize the current private log only")
    args = parser.parse_args()
    if args.live_log:
        print(json.dumps(live_log(Path(os.environ.get("XDG_STATE_HOME", ""))), indent=2))
        return
    if not 10 <= args.track <= 1800 or not 2 * args.track + 5 <= args.seconds <= 28800:
        parser.error("Use 10–1800 second songs and at least two songs plus 5 seconds, up to 8 hours.")
    subprocess.run(["cargo", "build", "--locked", "--offline", "--release", "--bin", "vibes"], check=True)
    binary = release_test_binary()
    target = Path("target/phase61")
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as home:
        root = str(Path(home).resolve())
        env = dict(os.environ, HOME=root, XDG_STATE_HOME=root, XDG_CONFIG_HOME=root, XDG_CACHE_HOME=root)
        env.pop("VIBES_TEST_TIMING_CHILD", None)
        report = timings(binary, env)
        report["synthetic"] = dict(output="mpv null", controls_delay_ms=100, end_delay_ms=150,
                                   slow_delay_ms=800, seconds=args.seconds, track_seconds=args.track)
        report["memory_kib"] = memory(Path(home), args.seconds, args.track)
        path = target / "streaming.json"
        temporary = Path(home) / "report.json"
        temporary.write_text(json.dumps(report, indent=2) + "\n")
        temporary.replace(path)
        print("Passed. Report saved to", path)


if __name__ == "__main__":
    main()
