"""Exercise source selection and relaunch in isolated terminals, without signing in."""
import json
import os
from pathlib import Path
import pty
import subprocess
import sys
import tempfile
import termios

from baseline import BINARY, ENV, drain, spawn_pty
from check_input import click, update_screen
from check_playback import sample


def run(env, args, steps, width=80, height=24):
    master, tty = pty.openpty()
    termios.tcsetwinsize(tty, (height, width))
    original = termios.tcgetattr(tty)
    process = spawn_pty([BINARY, "--plain", *args], tty, env)
    try:
        screen = [bytearray(b" " * width) for _ in range(height)]
        x = y = 0
        for keys, expected in steps:
            if keys:
                os.write(master, keys)
            if expected is None:
                break
            for _ in range(25):
                data = drain(master, .08)
                if b"\x1b[?1049h" in data:
                    # Interactive setup prints a theme report before entering the TUI.
                    data = data.rsplit(b"\x1b[?1049h", 1)[1]
                    screen = [bytearray(b" " * width) for _ in range(height)]
                    x = y = 0
                if data:
                    x, y = update_screen(screen, data, x, y)
                if expected in b"\n".join(screen):
                    break
            else:
                raise AssertionError((args, expected, screen))
        assert process.wait(timeout=4) == 0
        assert original == termios.tcgetattr(tty)
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(tty)


def check_single_player(env):
    """Reserve the player before source selection. A hard exit releases it."""
    master, tty = pty.openpty()
    termios.tcsetwinsize(tty, (24, 80))
    owner = spawn_pty([BINARY, "--plain"], tty, env)
    try:
        screen = bytearray()
        for _ in range(25):
            screen.extend(drain(master, .08))
            if b"Choose your music source" in screen:
                break
        assert b"Choose your music source" in screen
        for args in ([], ["--youtube"], ["login", "--browser-player"], ["play", "./missing.wav"]):
            result = subprocess.run([BINARY, *args], env=env, stdin=tty, stdout=tty,
                                    stderr=subprocess.PIPE, timeout=3, start_new_session=True)
            assert result.returncode == 5 and b"already running" in result.stderr, args
        # A picker has no active command listener. The client must still try.
        for args in (["now"], ["volume", "5"]):
            result = subprocess.run([BINARY, "--json", *args], env=env, capture_output=True, timeout=4)
            assert json.loads(result.stdout)["error"]["code"] == "no_session"
        assert owner.poll() is None
    finally:
        if owner.poll() is None:
            owner.kill()
        owner.wait()
        os.close(master)
        os.close(tty)
    run(env, [], [(b"", b"Choose your music source"), (b"\x1b", None)])


def check(root):
    # Sharing directories also checks the initial config watch on macOS.
    env = dict(ENV, HOME=str(root), XDG_CONFIG_HOME=str(root), XDG_STATE_HOME=str(root),
               XDG_CACHE_HOME=str(root), XDG_RUNTIME_DIR=str(root), NO_COLOR="1")
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(key, None)
    directory = (root / "Library/Application Support" if sys.platform == "darwin" else root) / "vibes"
    saved = directory / "last-source"
    welcome = (b"", b"Choose your music source")
    demo = (b"", b"OFFLINE DEMO")
    cancel = (b"\x1b", None)
    quit_player = (b"\x03\r", None)
    if sys.platform == "linux":
        check_single_player(env)
    run(env, [], [welcome, (b"\r", b"vibes login --check"), cancel], 40, 10)
    assert not saved.exists()
    run(env, [], [welcome, (b"s", b"> Local music"), (b"s\r", b"OFFLINE DEMO"),
                  (b"", b"WASD nav"), quit_player])
    assert saved.read_bytes() == b"demo\n"
    run(env, [], [demo, quit_player])
    assert not (directory / "vibes.log").exists()
    run(env, ["setup"], [(b"", b"> Demo"), (b"w", b"> Local music"), cancel])
    run(env, ["--no-config"], [(b"", b"Source preferences are off"), cancel])
    assert saved.read_bytes() == b"demo\n"

    fake = directory / "youtube-client.json"
    fake.write_text(json.dumps({"installed": {"client_id": "TEST.apps.googleusercontent.com"}}))
    fake.chmod(0o600)
    run(env, ["--youtube", "--browser-player"], [(b"", b"YouTube Music in your browser"), cancel])
    consent = (b"", b"In-app audio & lyrics")
    run(env, ["--youtube"], [consent, (b"", b"I have provider permission"), cancel])
    run(env, ["login", "--read-only"], [consent, (b"", b"Private notes"), cancel])
    run(env, ["setup"], [welcome, (b"\x1b[H\r", consent[1]), cancel])
    assert saved.read_bytes() == b"demo\n"
    saved.write_bytes(b"youtube\n")
    run(env, [], [consent, cancel])
    run(env, ["--no-config", "--demo"], [demo, quit_player])
    assert saved.read_bytes() == b"youtube\n"

    saved.write_bytes(b"local\n")
    run(env, [], [(b"", b"> Local music"), (click(6, 5), b"DEMO"), quit_player], 40, 10)
    assert saved.read_bytes() == b"demo\n"
    if sys.platform == "linux":
        song = root / "example.wav"
        sample(song, 10)
        run(env, ["play", "--library", "--silent", song], [(b"", b"example.wav"), quit_player])
        assert saved.read_bytes() == b"local\n"
        run(env, [], [(b"", b"example.wav"), quit_player])
        run(env, ["--demo"], [demo, quit_player])
        assert saved.read_bytes() == b"demo\n"
        run(env, ["play", "--silent", song], [(b"", b"example.wav"), quit_player])
        assert saved.read_bytes() == b"demo\n"
    print("Source picker, shortcuts, cancellation, local recovery and relaunch passed.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        check(Path(tmp).resolve())
