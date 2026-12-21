"""Linux process counters only. Never read playback data, argv or environment."""
import argparse
import gzip
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

PROC = Path("/proc")
TICKS = os.sysconf("SC_CLK_TCK")


def identity(proc):
    # comm can contain spaces and parentheses. Field 22 is the start tick.
    fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    return int(fields[19]), int(fields[11]) + int(fields[12])


def sample(proc, role):
    started, ticks = identity(proc)
    status = {line.split(":")[0]: int(line.split()[1])
              for line in (proc / "status").read_text().splitlines()
              if line.startswith(("VmRSS:", "VmHWM:", "Threads:", "VmSwap:", "RssAnon:"))}
    if "VmRSS" not in status:
        return None
    try:
        pss = next(int(line.split()[1]) for line in (proc / "smaps_rollup").read_text().splitlines()
                   if line.startswith("Pss:"))
    except (FileNotFoundError, PermissionError, StopIteration):
        pss = None
    try:
        fds = len(list((proc / "fd").iterdir()))
    except PermissionError:
        fds = None
    if identity(proc)[0] != started:
        return None
    return dict(role=role, rss=status["VmRSS"], hwm=status["VmHWM"], pss=pss,
                swap=status.get("VmSwap"), anon=status.get("RssAnon"),
                threads=status["Threads"], fds=fds, cpu_ms=round(ticks * 1000 / TICKS))


def tree(root):
    pending = [root]
    seen = set()
    rows = []
    while pending:
        proc = pending.pop()
        if proc in seen:
            continue
        seen.add(proc)
        try:
            if proc == root:
                role = "core"
            else:
                role = "mpv" if (proc / "comm").read_text().strip() == "mpv" else "helper"
            row = sample(proc, role)
            if row is None:
                continue
            rows.append(row)
            for task in (proc / "task").iterdir():
                try:
                    pending.extend(PROC / pid for pid in (task / "children").read_text().split())
                except (ProcessLookupError, FileNotFoundError):
                    pass
        except (FileNotFoundError, ProcessLookupError):
            continue
    return rows


def find_player(pid, wait):
    deadline = time.monotonic() + wait
    binary = Path("target/release/vibes")
    if not binary.is_file():
        raise SystemExit("Build target/release/vibes first.")
    while True:
        candidates = []
        for proc in [PROC / str(pid)] if pid else PROC.glob("[0-9]*"):
            try:
                if proc.stat().st_uid == os.getuid() and (proc / "exe").samefile(binary):
                    candidates.append(proc)
            except (FileNotFoundError, ProcessLookupError, PermissionError):
                continue
        if len(candidates) == 1:
            return candidates[0]
        if candidates:
            raise SystemExit("Multiple release players. Choose --pid.")
        if time.monotonic() >= deadline:
            raise SystemExit("No matching release player.")
        time.sleep(1)


def record(root, seconds, interval):
    start = time.monotonic()
    try:
        birth = identity(root)[0]
    except (FileNotFoundError, ProcessLookupError):
        raise SystemExit("Player exited before sampling.") from None
    while time.monotonic() - start < seconds:
        try:
            if identity(root)[0] != birth:
                return
            rows = tree(root)
            if not rows or identity(root)[0] != birth:
                return
        except (FileNotFoundError, ProcessLookupError):
            return
        print(json.dumps(dict(ms=round(1000 * (time.monotonic() - start)), processes=rows),
                         separators=(",", ":")), flush=True)
        time.sleep(min(interval, max(0, seconds - (time.monotonic() - start))))


def release_test_binary():
    build = subprocess.run(
        ["cargo", "test", "--offline", "--locked", "--release", "--bin", "vibes",
         "--no-run", "--message-format=json"], check=True, stdout=subprocess.PIPE)
    binary, = [item["executable"] for item in map(json.loads, build.stdout.splitlines())
               if item.get("executable") and item["target"]["kind"] == ["bin"]
               and item["target"]["name"] == "vibes" and item["profile"]["test"]]
    return binary


def synthetic(seconds, track, interval, intros):
    binary = release_test_binary()
    with tempfile.TemporaryDirectory(dir="target") as home:
        root = str(Path(home).resolve())
        env = dict(os.environ, HOME=root, XDG_STATE_HOME=root, XDG_CONFIG_HOME=root, XDG_CACHE_HOME=root,
                   VIBES_TEST_INTROS=str(int(intros)),
                   VIBES_TEST_TRACK_SECONDS=str(track), VIBES_TEST_SESSION_SECONDS=str(seconds))
        test = "youtube::session::tests::soak::measure_session"
        with subprocess.Popen([binary, "--ignored", "--exact", test, "--nocapture"],
                              stdout=sys.stderr, env=env) as proc:
            try:
                record(PROC / str(proc.pid), seconds + 60, interval)
                if proc.wait(timeout=5):
                    raise SystemExit("Synthetic session failed.")
            finally:
                if proc.poll() is None:
                    proc.terminate()


def stats(values):
    values = sorted(values)
    return dict(n=len(values), min=values[0], p50=values[math.ceil(len(values) * .5)-1],
                p95=values[math.ceil(len(values) * .95)-1], max=values[-1])


def summarize(path, settle, until):

    with gzip.open(path, "rt") if path.suffix == ".gz" else path.open() as stream:
        samples = [s for s in map(json.loads, stream)
                   if s["ms"] >= settle * 1000 and (until is None or s["ms"] < until * 1000)]
    if not samples:
        raise SystemExit("No samples after settling.")
    print("Sample window (s)", samples[0]["ms"] / 1000, "to", samples[-1]["ms"] / 1000)
    print("Memory in KiB. Tree RSS counts shared pages more than once.")
    for role in ["core", "mpv", "helper", "tree"]:
        groups = [[p for p in s["processes"] if role in ("tree", p["role"])] for s in samples]
        groups = [g for g in groups if g]
        if not groups:
            continue
        print(role, "max processes", max(map(len, groups)))
        for key in ("rss", "pss", "anon", "swap", "fds", "threads"):
            values = [sum(p[key] for p in g) for g in groups if all(p.get(key) is not None for p in g)]
            if values:
                print(key, stats(values))
        if role != "tree":
            print("highest process HWM", max(p["hwm"] for g in groups for p in g))
        if role == "core" and len(groups) == len(samples) > 1:
            elapsed = samples[-1]["ms"] - samples[0]["ms"]
            cpu = groups[-1][0]["cpu_ms"] - groups[0][0]["cpu_ms"]
            if elapsed > 0:
                print("CPU %", round(100 * cpu / elapsed, 3))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--pid", type=int, help="sample this release player")
    mode.add_argument("--live", action="store_true", help="wait for a single release player")
    mode.add_argument("--synthetic", action="store_true", help="launch the silent session test")
    mode.add_argument("--summary", type=Path, help="read a JSONL recording instead")
    parser.add_argument("--settle", type=int, default=0, help="seconds to omit from summary")
    parser.add_argument("--until", type=int, help="exclude samples at or after this second")
    parser.add_argument("--no-intros", action="store_true", help="disable synthetic queue preparation")
    parser.add_argument("--wait", type=int, default=60)
    parser.add_argument("--seconds", type=int, default=330)
    parser.add_argument("--track", type=int, default=20, help="seconds per synthetic song")
    parser.add_argument("--interval", type=float, default=1)
    args = parser.parse_args()
    if not 0.1 <= args.interval <= 60 or not 1 <= args.seconds <= 28800:
        parser.error("Use a 0.1–60 second interval and a 1–28800 second duration.")
    if args.wait < 0 or args.settle < 0 or (args.pid is not None and args.pid <= 0):
        parser.error("Use nonnegative times and a positive PID.")
    if args.no_intros and not args.synthetic:
        parser.error("--no-intros requires --synthetic.")
    if not args.summary and (args.settle or args.until is not None):
        parser.error("--settle and --until require --summary.")
    if args.summary:
        summarize(args.summary, args.settle, args.until)
    elif args.synthetic:
        if not 10 <= args.track <= 1800 or args.seconds < 15:
            parser.error("Use 10–1800 second songs and at least 15 seconds per session.")
        synthetic(args.seconds, args.track, args.interval, not args.no_intros)
    else:
        record(find_player(args.pid, args.wait), args.seconds, args.interval)
