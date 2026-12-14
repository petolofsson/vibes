"""Install into a temporary prefix and exercise the Linux TUI in private tmux sessions."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def journey(binary, env, socket, width, height):
    def tmux(*args, check=True):
        return subprocess.run(
            ["tmux", "-S", socket, "-f", "/dev/null", *args],
            env=env, check=check, capture_output=True, text=True, timeout=5,
        ).stdout

    def see(label, *keys, size=None):
        if keys:
            tmux("send-keys", *keys)
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            screen = tmux("capture-pane", "-p")
            if label in screen and (size is None or len(screen.splitlines()) == size):
                return screen
            time.sleep(.025)
        raise AssertionError((label, keys, screen))

    try:
        tmux("new-session", "-d", "-x", str(width), "-y", str(height), "--",
             binary, "--no-config", "--demo", "--no-mouse", "--plain")
        tmux("set-option", "-p", "remain-on-exit", "on")
        initial = see("OFFLINE DEMO")
        assert "Night Lines" in initial and initial.isascii()
        original = see("night   |", "gl", "/night", "Enter")
        assert "Night Lines" in original
        see("01 / 24", "Enter")
        preview = see("APPEND TO QUEUE", "5sVsV", "C-q")
        assert "Signal Lights" in preview and "Twin Rivers" in preview
        see("Added 2", "s", "Enter")
        queue = see("5 tracks", "z")
        assert "Lyrics | Comments | Related | Queue" in queue
        # The wide view still shows the album on the left. Inspect only the queue.
        column = next(row.index("Lyrics |") for row in queue.splitlines() if "Lyrics |" in row)
        entries = "\n".join(row[column:] for row in queue.splitlines())
        assert entries.index("Signal Lights") < entries.index("Twin Rivers")
        see("07 / 24", "Escape")
        see("Count every window", "L")
        see("07 / 24", "Escape")
        expected = original.replace("Queue (3)", "Queue (5)").replace("Queue     3", "Queue     5")
        for visit in range(2):
            restored = see("night   |", "Escape")
            # Ignore progress, playback clock and transient notices.
            assert restored.splitlines()[:-5] == expected.splitlines()[:-5], (expected, restored)
            if visit == 0:
                see("01 / 24", "Enter")

        see("FILTER", "/draft")
        for w, h in [(160, 50), (120, 35), (100, 30), (80, 24), (60, 15), (1, 1), (width, height)]:
            tmux("resize-window", "-x", str(w), "-y", str(h))
            see("E" if h == 1 else "draft", size=h)
        see("night   |", "Escape")
        see("QUIT VIBES?", "C-c")
        tmux("send-keys", "Enter")
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            if tmux("display-message", "-p", "#{pane_dead}:#{pane_dead_status}").strip() == "1:0":
                print(f"{width}x{height} tmux journey, parent list, resizing and clean exit passed")
                return
            time.sleep(.025)
        raise AssertionError("player did not exit cleanly")
    finally:
        tmux("kill-server", check=False)


def check(root):
    prefix = root / "install"
    home = root / "home"
    home.mkdir(mode=0o700)
    env = dict(PATH=os.environ["PATH"], HOME=str(home), XDG_CONFIG_HOME=str(home / ".config"),
               NO_COLOR="1", TERM="xterm-256color", LANG="C.UTF-8")
    config = home / ".config/vibes/config.toml"
    binary = prefix / "bin/vibes"

    def cli(*args, code=0):
        result = subprocess.run([binary, "--json", *args], env=env, capture_output=True, timeout=5)
        assert result.returncode == code and not result.stderr, result
        assert b"CANARY" not in result.stdout
        data = json.loads(result.stdout)
        assert data["ok"] == (code == 0)
        return data

    def install(*flags):
        subprocess.run(["cargo", "install", "--quiet", "--frozen", "--path", ".", "--bin", "vibes",
                        "--root", prefix, *flags], check=True)

    install("--no-default-features")
    assert cli("--no-config", "doctor")["data"]["network"] == "skipped"
    assert cli("setup", "--check")["data"]["terminal_themes"] is None
    assert cli("setup")["data"]["terminal_themes"]["installed"] == 12
    assert cli("setup")["data"]["terminal_themes"]["current"] == 12
    assert not config.exists()
    cli("config", "init")
    original = config.read_bytes()
    assert config.stat().st_mode & 0o077 == 0
    cli("config", "init", code=2)
    assert config.read_bytes() == original
    config.write_text('schema_version=999\nprivate="CANARY"\n')
    assert cli("config", "check", code=2)["error"]["code"] == "invalid_config"
    cli("--no-config", "search", "night")
    config.write_bytes(original)
    journey(binary, env, root / "small", 80, 24)
    install("--force")
    cli("config", "check")
    journey(binary, env, root / "large", 120, 35)
    subprocess.run(["cargo", "uninstall", "--quiet", "--root", prefix, "vibes"], check=True)
    assert not binary.exists() and config.read_bytes() == original
    print("Private install, invalid configuration, reinstall and removal passed")


if __name__ == "__main__":
    Path("target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir="target") as folder:
        check(Path(folder).resolve())
