"""Measure the Linux release demo on a fresh pseudo-terminal. Run from the repo root."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import pty
import select
import signal
import statistics
import subprocess
import tempfile
import termios
import time

BINARY = Path("target/release/vibes")
CONFIG = Path("examples/shortcuts.toml")
FRAME_END = b"\x1b[?25l"  # Crossterm hides the cursor at the end of each draw.
ENV = dict(os.environ, TERM="xterm-256color", COLORTERM="truecolor")
# Measure the same text-only terminal regardless of the launching emulator.
# Graphics commands would arrive after FRAME_END and skew the next sample.
for key in ("NO_COLOR", "TERM_PROGRAM", "VIBES_TRACE", "VIBES_TIMINGS"):
    ENV.pop(key, None)


def spawn_pty(args, tty, env):
    # Crossterm checks /dev/tty before stdout for the window size. Detach from
    # the caller's controlling terminal so only this test's PTY is used.
    return subprocess.Popen(args, stdin=tty, stdout=tty, stderr=tty,
                            env=env, start_new_session=True)


def drain(fd, seconds):
    end = time.monotonic() + seconds
    data = bytearray()
    while select.select([fd], [], [], max(0, end - time.monotonic()))[0]:
        data.extend(os.read(fd, 65536))
    return data


class Demo:
    def __init__(self, *, binary=None, env=None):
        self.fd, self.tty = pty.openpty()
        termios.tcsetwinsize(self.tty, (35, 120))
        self.flags = termios.tcgetattr(self.tty)
        # Signal and crash fixtures must never write to the listener's state.
        self.home = tempfile.TemporaryDirectory(dir="target")
        root = str(Path(self.home.name).resolve())
        env = dict(ENV if env is None else env, HOME=root, XDG_STATE_HOME=root)
        self.start = time.monotonic_ns()
        self.process = spawn_pty([binary or BINARY, "--demo", "--config", CONFIG],
                                 self.tty, env)
        self.proc = Path(f"/proc/{self.process.pid}")

    def __enter__(self):
        return self

    def __exit__(self, *unused):
        # Even Ctrl+C during a 30-second sample must reap this isolated child.
        try:
            if self.process.poll() is None:
                self.process.terminate()
                try:
                    self.process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    self.process.wait()
        finally:
            os.close(self.fd)
            os.close(self.tty)
            self.home.cleanup()

    def frame(self, key=None):
        start = self.start
        data = bytearray()
        if key:
            start = time.monotonic_ns()
            os.write(self.fd, key)
        while select.select([self.fd], [], [], 3)[0]:
            data.extend(os.read(self.fd, 65536))
            if data.endswith(FRAME_END) and (key or b"OFFLINE" in data):
                return time.monotonic_ns() - start
        raise TimeoutError(f"Missing frame after {key!r}, read {len(data)} bytes")

    def snapshot(self):
        tasks = list((self.proc / "task").iterdir())
        status = (self.proc / "status").read_text().splitlines()
        memory = {line.split(":")[0]: int(line.split()[1]) for line in status
                  if line.startswith(("VmRSS:", "VmHWM:"))}
        return {
            "cpu_ns": sum(int((t / "schedstat").read_text().split()[0]) for t in tasks),
            "rss_kib": memory["VmRSS"], "peak_rss_kib": memory["VmHWM"],
            "threads": len(tasks), "fds": len(list((self.proc / "fd").iterdir())),
            "children": sum(len((t / "children").read_text().split()) for t in tasks),
        }

    def measure(self):
        drain(self.fd, 30)
        initial = self.snapshot()
        start = time.monotonic_ns()
        output = drain(self.fd, 30)
        wall = time.monotonic_ns() - start
        final = self.snapshot()
        return {
            "before": initial, "after": final, "wall_ns": wall,
            "cpu_one_core_pct": 100 * (final["cpu_ns"] - initial["cpu_ns"]) / wall,
            "frames": output.count(FRAME_END), "tty_bytes": len(output),
        }

    def close(self, action=b"\x03\r", code=0):
        if isinstance(action, bytes):
            os.write(self.fd, action)
        else:
            self.process.send_signal(action)
        # A confirmation frame and cleanup can exceed the PTY buffer. Don't
        # wait for exit while the child is blocked writing to our end.
        output = bytearray()
        deadline = time.monotonic() + 3
        while self.process.poll() is None and time.monotonic() < deadline:
            output.extend(drain(self.fd, .01))
        assert self.process.wait(timeout=.1) == code
        output.extend(drain(self.fd, 0))
        assert b"\x1b[?1049l" in output and b"\x1b[?25h" in output
        assert all(mode in output for mode in (b"\x1b[?1000l", b"\x1b[?1002l", b"\x1b[?1003l", b"\x1b[?1006l"))
        assert self.flags == termios.tcgetattr(self.tty)


def latency(samples):
    ordered = sorted(samples)
    return {
        "n": len(samples), "p50_ns": ordered[math.ceil(0.50 * len(samples)) - 1],
        "p95_ns": ordered[math.ceil(0.95 * len(samples)) - 1], "max_ns": max(samples),
        "stdev_ns": round(statistics.pstdev(samples)), "samples_ns": samples,
    }


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("target/baseline.json"))
    args = parser.parse_args()
    report = {
        "binary_bytes": BINARY.stat().st_size, "binary_sha256": digest(BINARY),
        "lock_sha256": digest(Path("Cargo.lock")),
        "sources": {str(p): digest(p) for p in [Path("Cargo.toml"), CONFIG, *sorted(Path("src").rglob("*.rs"))]},
    }
    starts = []
    for _ in range(55):
        with Demo() as demo:
            starts.append(demo.frame())
            demo.close()
    report["startup"] = latency(starts[5:])
    for action, code in [(b"\x03\r", 0), (signal.SIGINT, 130), (signal.SIGHUP, 129), (signal.SIGTERM, 143)]:
        with Demo() as demo:
            demo.frame()
            demo.close(action, code)
            log = Path(demo.home.name) / "vibes/vibes.log"
            if code in (129, 143):
                reason = "hangup" if code == 129 else "terminated"
                assert f"WARN component=runtime code={reason} " in log.read_text()
            else:
                assert not log.exists()
    with Demo() as demo:
        demo.frame()
        demo.frame(b" ")
        report["navigation"] = latency([demo.frame(k) for _ in range(500) for k in (b"s", b"w")])
        print("Measuring paused demo (60 s). Ctrl+C cancels and cleans up.", flush=True)
        report["paused"] = demo.measure()
        demo.frame(b" ")
        print("Measuring simulated playback (60 s).", flush=True)
        report["simulated"] = demo.measure()
        demo.close()
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    for key in ["startup", "navigation"]:
        del report[key]["samples_ns"]
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
