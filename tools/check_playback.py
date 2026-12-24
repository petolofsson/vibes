"""Linux release tests using only generated local audio, an isolated PTY and owned processes."""
import argparse
import json
import os
from pathlib import Path
import pty
import re
import signal
import subprocess
import tempfile
import termios
import time
import wave

from baseline import BINARY, ENV, FRAME_END, digest, drain, spawn_pty
from check_input import mouse


def sample(path, seconds):
    with wave.open(str(path), "wb") as w:
        w.setparams((1, 2, 16000, 0, "NONE", ""))
        w.writeframes(bytes(32000 * seconds))


class Player:
    def __init__(self, *files, width=120, height=35, fixture=False, device=False, state=None, home=None, no_config=True):
        self.fd, self.tty = pty.openpty()
        self.grid = [bytearray(b" " * width) for _ in range(height)]
        self.width = width
        self.x = self.y = 0
        termios.tcsetwinsize(self.tty, (height, width))
        self.old = termios.tcgetattr(self.tty)
        args = [BINARY]
        if no_config:
            args.append("--no-config")
        args.extend(["--plain", "play"])
        if not device:
            args.append("--silent")
        if fixture:
            args.append("--fixture")
        env = dict(ENV, VIBES_CANARY="secret-canary", MPV_HOME="/bad-canary")
        if home is not None:
            base = str(home.resolve())
            env.update(HOME=base, XDG_CONFIG_HOME=base, XDG_STATE_HOME=base, XDG_CACHE_HOME=base)
        if state is not None:
            env["XDG_STATE_HOME"] = str(state.resolve())
            args.append("--library")
        self.proc = spawn_pty([*args, *files], self.tty, env)

    def __enter__(self):
        return self

    def __exit__(self, *unused):
        if self.proc.poll() is None:
            self.proc.terminate()
            self.proc.wait(timeout=4)
        os.close(self.fd)
        os.close(self.tty)

    def read(self, delay):
        data = drain(self.fd, delay)
        for part in re.findall(rb"\x1b\[[0-9;?]*[a-zA-Z]|[^\x1b]+", data):
            if part.startswith(b"\x1b"):
                if part.endswith(b"H"):
                    self.y, self.x = [int(i) - 1 for i in part[2:-1].split(b";")]
            else:
                for char in part:
                    if self.x == self.width:
                        self.x = 0
                        self.y += 1
                    self.grid[self.y][self.x] = char
                    self.x += 1
        return b"\n".join(self.grid).decode("ascii")

    def send(self, keys=b"", expect="", limit=6):
        if keys:
            os.write(self.fd, keys)
        end = time.monotonic() + limit
        matches = expect if callable(expect) else lambda screen: expect in screen
        while True:
            screen = self.read(.08)
            if matches(screen):
                return screen
            if time.monotonic() > end or self.proc.poll() is not None:
                raise AssertionError((keys, expect, self.proc.poll(), screen.splitlines()[-8:]))

    def track(self, title, keys=b"", *, paused=False):
        # The transport icon carries play state. Match only the centered song,
        # since the same file can appear in both the list and the queue.
        step = 7 if self.width >= 120 else 6
        icon = ">" if paused else "II"
        start = 5 + step - int(not paused)

        def ready(screen):
            row = screen.splitlines()[-5]
            center = (self.width - len(title)) // 2
            # Leave room for [+], the volume control, Repeat and Shuffle.
            center = min(center, self.width - 5 - 8 - 15 - 6 - len(title))
            return row.startswith(icon, start) and row.startswith(f" {title} ", center - 1)

        return self.send(keys, ready)

    def timeline(self, elapsed, remaining):
        def shown(screen):
            line = screen.splitlines()[-7]
            return line[5:].startswith(elapsed) and line[:-5].endswith("-" + remaining)

        return self.send(expect=shown)

    def seconds(self):
        stamp = re.search(rb"(\d+):(\d+)", self.grid[-7])
        return int(stamp[1]) * 60 + int(stamp[2])

    def child(self):
        tasks = Path(f"/proc/{self.proc.pid}/task")
        pids = [int(pid) for task in tasks.iterdir()
                for pid in (task / "children").read_text().split()]
        assert len(pids) == 1, pids
        mpv = Path(f"/proc/{pids[0]}")
        assert (mpv / "exe").resolve() == Path("/usr/bin/mpv")
        args = (mpv / "cmdline").read_bytes()
        assert b"canary" not in args and b".wav" not in args
        assert b"canary" not in (mpv / "environ").read_bytes()
        assert b"--input-ipc-client=fd://0" in args
        assert os.getpgid(pids[0]) == pids[0]
        return pids[0]

    def close(self, action=b"\x03\r", code=0):
        child = self.child()
        if isinstance(action, bytes):
            os.write(self.fd, action)
        else:
            self.proc.send_signal(action)
        assert self.proc.wait(timeout=4) == code
        assert termios.tcgetattr(self.tty) == self.old
        assert not Path(f"/proc/{child}").exists()


def headless(first, short):
    args = [BINARY, "--no-config", "play", "--background", "--silent"]
    env = dict(ENV, DBUS_SESSION_BUS_ADDRESS="disabled")
    for extra, code in [([short], 0), ([short.with_name("CANARY.wav")], 1),
                        (["--mpris", short], 4)]:
        result = subprocess.run([*args, *extra], stdin=subprocess.DEVNULL,
                                capture_output=True, env=env, timeout=9)
        assert result.returncode == code, result
        assert not result.stdout and b"CANARY" not in result.stderr
        if not code:
            assert not result.stderr

    with subprocess.Popen([*args, first], stdin=subprocess.DEVNULL, env=env,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        try:
            tasks = Path(f"/proc/{proc.pid}/task")
            deadline = time.monotonic() + 6
            while True:
                assert proc.poll() is None and time.monotonic() < deadline
                try:
                    children = [Path(f"/proc/{pid}") for task in tasks.iterdir()
                                for pid in (task / "children").read_text().split()]
                    if len(children) == 1 and (children[0] / "exe").resolve() == Path("/usr/bin/mpv"):
                        break
                except FileNotFoundError:
                    pass  # A worker thread exited during enumeration.
                time.sleep(.04)
            proc.send_signal(signal.SIGHUP)
            time.sleep(.2)
            assert proc.poll() is None
            proc.terminate()
            assert proc.communicate(timeout=5) == (b"", b"")
            assert proc.returncode == 143 and not children[0].exists()
        finally:
            if proc.poll() is None:
                proc.kill()


def meter_resume(root, first):
    home = root / "meter-home"
    home.mkdir(mode=0o700)
    saved = home / "vibes/audio-meter"
    for style in ("spectrum", "echo", "tide", "off", "spectrum"):
        with Player(first, home=home, no_config=False) as p:
            p.track("first.wav")
            p.send(b"e")
            p.close()
        assert saved.read_text() == style + "\n", style
        if style == "echo":
            with Player(first, home=home) as p:
                p.track("first.wav")
                p.send(b"e")
                p.close()
            assert saved.read_text() == "echo\n"
    print("meter cycle across launches, off and --no-config passed")


def library_resume(root, first, second):
    state = root / "state"
    with Player(first, second, state=state) as p:
        p.track("first.wav", paused=True)
        p.timeline("00:00", "01:00")
        p.track("second.wav", b"E")
        p.track("second.wav", b" ", paused=True)
        p.send(b"D")
        p.read(.35)
        base = p.seconds()
        assert base >= 5
        p.send(b"\x1b[21~", "SONG")
        p.send(b"\x1b")
        p.close()
    saved = json.loads((state / "vibes/library/local.json").read_text())[1]
    assert saved["seconds"] == base and not saved["history"]
    with Player(state=state) as p:
        p.track("second.wav", paused=True)
        p.send(expect=lambda _: p.seconds() == base)
        p.read(.65)
        assert p.seconds() == base
        p.close()
    print("library import, menu, private history and paused recovery passed")


def controls(first, second):
    with Player(first, second, first) as p:
        p.track("first.wav")
        child = p.child()
        p.timeline("00:01", "00:59")
        p.track("first.wav", b" ", paused=True)
        base = p.seconds()
        p.send(b"D")
        p.read(.25)
        assert abs(p.seconds() - base - 5) <= 1
        p.send(b"A")
        p.read(.25)
        assert abs(p.seconds() - base) <= 1
        bar = len(p.grid) - 6
        p.send(mouse(0, 13, bar) + mouse(32, 51, bar), "00:24")
        p.track("first.wav", mouse(0, 51, bar, release=True), paused=True)
        p.read(.3)
        assert p.seconds() == 24, p.seconds()
        for key, expected in [(b"A", 19), (b"A", 14), (b"D", 19)]:
            p.send(key)
            p.read(.25)
            assert p.seconds() == expected, (key, p.seconds())
        p.send(b"+", "########.-  83%")
        p.send(b"m", "MUTED  83%")
        p.send(mouse(65, p.width - 13, len(p.grid) - 4), "MUTED  80%")
        p.send(b"m", "########--  80%")
        p.send(mouse(64, p.width - 13, len(p.grid) - 4), "########.-  83%")
        p.send(b"-", "########--  80%")
        p.send(b"-" * 24, "----------   0%")
        p.send(b"+", ".---------   3%")
        p.send(b"+" * 29, "########## 100%")
        p.send(b"-" * 6, "########--  80%")
        p.track("first.wav", b" ")
        p.track("second.wav", b"E")
        p.track("first.wav", b"Q")
        assert child == p.child()
        p.track("first.wav", b" ", paused=True)
        p.send(b"DDDD")
        p.read(.4)
        start = p.seconds()
        assert abs(start - 20) <= 1, start
        os.kill(child, signal.SIGKILL)
        p.read(.45)
        p.track("first.wav", paused=True)
        assert abs(p.seconds() - start) <= 1, (p.seconds(), start)
        assert child != p.child() and not Path(f"/proc/{child}").exists()
        p.track("first.wav", b" ")
        os.kill(p.child(), signal.SIGKILL)
        p.send(expect="Playback failed")
        p.track("first.wav", b" ")
        p.close()
    print("transport, position, private IPC, one restart, retry and quit passed")


def journey(first):
    for w, h in [(120, 35), (80, 24)]:
        with Player(first, width=w, height=h, fixture=True) as p:
            p.track("Window Seat")
            p.send(b"/signal\r", "Signal Lights")
            p.send(b"/" + b"\x7f" * 6 + b"\r", "01 / 24")
            p.send(b"/signal\r\x0e", "06 / 24")
            p.send(b"s\x0e", "07 / 24")
            before = p.send(b"w")
            p.send(b"z", "Twin Rivers")
            p.send(b"\x1b")
            p.send(b"\t\x1b[C", "Glass catches the sky")
            after = p.send(b"\x1b", "Signal Lights")
            for a, b in zip(before.splitlines()[:-8], after.splitlines()[:-8]):
                assert a == b, (a, b)
            p.timeline("00:01", "00:59")
            p.close()
        print(f"{w}x{h} exact return with playback passed")


def concurrent(first, second):
    with Player(first) as a, Player(second) as b:
        a.track("first.wav")
        b.track("second.wav")
        child = a.child()
        assert child != b.child()
        b.track("second.wav", b" ", paused=True)
        b.close()
        a.timeline("00:01", "00:59")
        assert child == a.child()
        a.close()
    print("two isolated sessions with independent playback and shutdown passed")


def source_errors(root):
    clip = Path("examples/first-light.ogg")
    link = root / "link.ogg"
    link.symlink_to(clip.absolute())
    with Player(root / "song.flac", link, clip, width=80, height=24) as p:
        screen = p.send(expect="File not found. Check path")
        footer = screen.splitlines()[-2]
        assert all(hint in footer for hint in ("Space retry", "S-E skip", "^C quit"))
        assert "canary" not in screen
        p.send(b"E", "Use a path without links")
        p.track("first-light.ogg", b"E")
        p.timeline("00:01", "00:16")
        p.close()
    print("missing file, link rejection and checkout sample passed at 80x24")


def resize_with_lyrics():
    with Player("--lyrics", "examples/first-light.lrc", "examples/first-light.ogg") as p:
        p.track("first-light.ogg")
        p.track("first-light.ogg", b" ", paused=True)
        p.send(expect="First Light")
        decoder = p.child()
        for width, height in [(160, 50), (100, 30), (80, 24), (60, 15), (1, 1), (120, 35)]:
            termios.tcsetwinsize(p.tty, (height, width))
            # The isolated child has no controlling terminal to forward SIGWINCH.
            p.proc.send_signal(signal.SIGWINCH)
            frame = bytearray()
            deadline = time.monotonic() + 3
            while FRAME_END not in frame and time.monotonic() < deadline:
                frame.extend(drain(p.fd, .08))
            assert FRAME_END in frame and p.proc.poll() is None, (width, height)
        assert b"First Light" in frame and b"first-light.ogg" in frame
        p.track("first-light.ogg", paused=True)
        p.track("first-light.ogg", b" ")
        p.timeline("00:01", "00:16")
        assert p.child() == decoder
        p.close()
    print("Synchronized lyrics, 160x50 to 1x1 and back, resume on same decoder passed")


def formats(root):
    # This optional, separate test uses FFmpeg only to generate original synthetic signals.
    files = [root / f"tone.{ext}" for ext in ["wav", "flac", "ogg", "mp3"]]
    for path in files:
        subprocess.run(["/usr/bin/ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi",
                        "-i", "sine=frequency=440:duration=5", path], check=True)
    with Player(*files) as p:
        for i, path in enumerate(files):
            p.track(path.name, b"E" if i else b"")
            p.send(expect="00:01")
            assert p.seconds() >= 1
        p.close()
    print("WAV, FLAC, Ogg and MP3 synthetic signals passed on null output")


def snapshot(pid):
    proc = Path(f"/proc/{pid}")
    tasks = list((proc / "task").iterdir())
    memory = {line.split(":")[0]: int(line.split()[1])
              for source in ["status", "smaps_rollup"]
              for line in (proc / source).read_text().splitlines()
              if line.startswith(("VmRSS:", "VmHWM:", "Pss:"))}
    return {
        "cpu_ns": sum(int((t / "schedstat").read_text().split()[0]) for t in tasks),
        "rss_kib": memory["VmRSS"], "peak_rss_kib": memory["VmHWM"],
        "pss_kib": memory["Pss"], "threads": len(tasks), "fds": len(list((proc / "fd").iterdir())),
    }


def measure(root, output):
    path = root / "steady.wav"
    sample(path, 180)
    report = {"binary_sha256": digest(BINARY), "binary_bytes": BINARY.stat().st_size,
              "mpv_sha256": digest(Path("/usr/bin/mpv")), "audio": "null", "wav_bytes": path.stat().st_size}
    with Player(path) as p:
        p.track("steady.wav")
        pids = {"core": p.proc.pid, "mpv": p.child()}
        for name in ["Paused", "Playing"]:
            p.track("steady.wav", b" ", paused=name == "Paused")
            p.read(30)
            before = {k: snapshot(pid) for k, pid in pids.items()}
            start = time.monotonic_ns()
            frames = drain(p.fd, 30)
            elapsed = time.monotonic_ns() - start
            after = {k: snapshot(pid) for k, pid in pids.items()}
            cpu = {k: 100 * (after[k]["cpu_ns"] - before[k]["cpu_ns"]) / elapsed for k in pids}
            report[name.lower()] = {
                "before": before, "after": after, "wall_ns": elapsed, "frames": frames.count(FRAME_END),
                "tty_bytes": len(frames), "cpu_one_core_pct": cpu, "total_cpu_pct": sum(cpu.values()),
                "summed_rss_kib": sum(m["rss_kib"] for m in after.values()),
                "total_pss_kib": sum(m["pss_kib"] for m in after.values()),
            }
            assert p.child() == pids["mpv"]
        p.close()
    output.write_text(json.dumps(report, indent=2) + "\n")
    print("wrote", output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--device", action="store_true", help="also open the audio device with digital silence")
    parser.add_argument("--formats", action="store_true", help="generate signals with system FFmpeg")
    parser.add_argument("--measure", type=Path, help="write Linux resource samples to a JSON file")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="audio-canary-", dir="target") as folder:
        root = Path(folder)
        first, second, short = [root / f"{stem}.wav" for stem in ("first", "second", "short")]
        sample(first, 60)
        sample(second, 45)
        sample(short, 1)
        meter_resume(root, first)
        headless(first, short)
        source_errors(root)
        resize_with_lyrics()
        controls(first, second)
        library_resume(root, first, second)
        journey(first)
        concurrent(first, second)
        with Player(first) as p:
            p.track("first.wav")
            child = p.child()
            os.kill(child, signal.SIGSTOP)
            p.send(expect="Recovering", limit=7)
            p.track("first.wav", b" ", paused=True)
            assert child != p.child()
            paused = p.seconds()
            p.read(1.2)
            assert paused == p.seconds()
            p.close()
        print("pause during recovery passed")
        late = root / "late.wav"
        with Player(first, late) as p:
            p.track("first.wav")
            sample(late, 5)
            p.track("late.wav", b"E")
            late.unlink()
            p.track("first.wav", b"Q")
            p.send(b"E", "File not found. Check path")
            sample(late, 5)
            p.track("late.wav", b" ")
            p.close()
        print("just-in-time resolution, removal and explicit retry passed")
        bad = root / "bad.m3u"
        bad.write_text("#EXTM3U\nsecond.wav\n")
        with Player(bad, short, second) as p:
            p.send(expect="Invalid or unsupported audio")
            p.track("short.wav", b"E")
            p.track("second.wav")
            p.send(b"E", "Ended  /  second.wav")
            p.track("second.wav", b" ")
            p.close(b"\x03\r")
        with Player(first) as p:
            p.track("first.wav")
            os.kill(p.child(), signal.SIGSTOP)
            p.close(signal.SIGTERM, 143)
        with Player(first) as p:
            p.track("first.wav")
            child = p.child()
            p.proc.kill()
            p.proc.wait(timeout=2)
            stat = Path(f"/proc/{child}/stat")
            for _ in range(40):
                if not stat.exists() or stat.read_text().split()[2] == "Z":
                    break
                time.sleep(.05)
            else:
                os.kill(child, signal.SIGKILL)
                raise AssertionError("mpv survived loss of parent")
        print("rejected playlist, EOF, Ctrl+C, stopped child, SIGTERM and parent death passed")
        if args.formats:
            formats(root)
        if args.measure:
            measure(root, args.measure)
        if args.device:
            with Player(first, device=True) as p:
                p.timeline("00:01", "00:59")
                p.close()
            print("native audio output advanced with digital silence")


if __name__ == "__main__":
    main()
