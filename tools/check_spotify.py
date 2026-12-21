"""Offline PTY and local callback tests. Never follow the redirect to Spotify."""
import argparse
import os
from pathlib import Path
import pty
import re
import signal
import sys
import tempfile
import termios
from urllib.parse import parse_qs, urlencode, urlsplit

from baseline import ENV, drain, spawn_pty
from check_login import get

CLIENT = b"acbd" * 8
OPEN = b"\x1bOS"  # remapped to F4


def check(root, action, binary):
    master, tty = pty.openpty()
    termios.tcsetwinsize(tty, (24, 80))
    old = termios.tcgetattr(tty)
    env = dict(ENV, HOME=str(root), XDG_CONFIG_HOME=str(root), BROWSER="CANARY", NO_COLOR="1")
    args = [binary] if action == "demo" else [binary, "--check-live"]
    streaming = action in ("connect", "browser")
    accept = b"\r" if streaming else OPEN
    if streaming:
        args = [binary, "--spotify"]
        if action == "browser":
            args.append("--browser-player")
    proc = spawn_pty(args, tty, env)
    # This path uses only single-cell characters. Ratatui changes individual
    # cells even within words. Reconstruct changed rows across draws.
    grid = [[" "] * 80 for _ in range(24)]
    history = bytearray()

    def frame(keys=b"", expect=""):
        if keys:
            os.write(master, keys)
        for _ in range(20):
            update = drain(master, .07)
            history.extend(update)
            assert b"CANARY" not in history and CLIENT not in history
            x = y = 0
            for part in re.findall(r"\x1b\[[\d;?]*[a-zA-Z]|[^\x1b]+", update.decode()):
                if part.startswith("\x1b"):
                    if part.endswith("H"):
                        y, x = [int(n) - 1 for n in part[2:-1].split(";")]
                    if part == "\x1b[2J":
                        grid[:] = [[" "] * 80 for _ in range(24)]
                else:
                    for c in part:
                        if x == 80:
                            x, y = 0, y + 1
                        grid[y][x] = c
                        x += 1
            view = "\n".join("".join(row) for row in grid)
            if expect in view:
                return view
        raise AssertionError(f"Missing {expect!r} in {action}")

    def resize(rows, cols):
        termios.tcsetwinsize(tty, (rows, cols))
        proc.send_signal(signal.SIGWINCH)

    try:
        code = 0
        port = None
        if action == "demo":
            start = frame(expect="Offline simulation")
            assert "F4 Select" in start and "Fictional library" in start
            frame(OPEN, "Blue Hour")
            frame(OPEN, "Playing    Blue Hour")
            frame(b" E", "Paused    Streetlights")
            frame(b"/piano\r", "Glass Piano")
            frame(b"a", "Simulated devices")
            frame(b"ss"+OPEN, "Disconnected")
            frame(OPEN, "Choose a connected device")
            os.write(master, b"\x1bOR")
        else:
            frame(expect="public Client ID")
            frame(b"\x1b[200~CANARY\r\x1b[201~", "Check the input")
            frame(b"\x1b[200~"+CLIENT+b"\x1b[201~", "32 / 32 characters")
            consent = frame(b"\r", "Agree and continue")
            scopes = "playlist-read-private user-read-playback-state"
            if action == "connect":
                scopes = "playlist-read-private user-modify-playback-state user-read-playback-state"
                assert "Spotify Connect" in consent and "sign-in only" in consent
            elif action == "browser":
                scopes = "playlist-read-private streaming user-modify-playback-state user-read-email user-read-private"
                assert "Web Playback SDK" in consent
            else:
                assert "F4 Agree and continue" in consent and scopes in consent
            frame(b"\x1b[200~"+OPEN+b"\r\x1b[201~")
            # The detached PTY has no foreground group. Deliver the key
            # before SIGWINCH to exercise the stale-frame guard.
            termios.tcsetwinsize(tty, (10, 48))
            frame(accept, "Resize to")
            frame(accept)
            resize(24, 80)
            frame(expect="Agree and continue")
            assert b"http://127" not in history
            if action == "cancel":
                os.write(master, b"\x1bOR")
            else:
                view = frame(accept, "http://127.0.0.1")
                link = re.search(r"http://127\.0\.0\.1:(\d+)(/[\w-]{43})", view)
                assert link
                port = int(link[1])
                status, target = get(port, link[2])
                assert status == 303
                url = urlsplit(target)
                assert (url.scheme, url.netloc, url.path) == ("https", "accounts.spotify.com", "/authorize")
                query = parse_qs(url.query)
                assert query["client_id"] == [CLIENT.decode()]
                assert query["scope"] == [scopes]
                assert query["redirect_uri"] == [f"http://127.0.0.1:{port}/callback"]
                assert query["code_challenge_method"] == ["S256"]
                assert "client_secret" not in query and "code_verifier" not in query
                state = query["state"][0]
                denied = "/callback?" + urlencode(dict(error="access_denied", state=state,
                                                       error_description="CANARY"))
                assert get(port, link[2])[0] == 400
                assert get(port, "/callback?error=access_denied&state=wrong")[0] == 400
                assert get(port, denied + "&state=wrong")[0] == 400
                if action == "deny" or streaming:
                    assert get(port, denied)[0] == 200
                    code = 4
                else:
                    os.write(master, b"\x03")
                    code = 130
        assert proc.wait(timeout=4) == code
        history.extend(drain(master, .08))
        assert b"\x1b[?1049l" in history and termios.tcgetattr(tty) == old
        assert b"CANARY" not in history and CLIENT not in history
        if port:
            assert state.encode() not in history
            try:
                get(port, "/")
                raise AssertionError("Listener still open")
            except ConnectionRefusedError:
                pass
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        os.close(master)
        os.close(tty)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/examples/spotify"))
    parser.add_argument("--stream-binary", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as home:
        root = Path(home).resolve()
        directory = (root / "Library/Application Support" if sys.platform == "darwin" else root) / "vibes"
        directory.mkdir(mode=0o700, parents=True)
        config = directory / "config.toml"
        settings = 'schema_version=1\n[keys]\nopen="F4"\nquit="F3"\n'
        config.write_text(settings)
        for case in ("demo", "cancel", "deny", "interrupt"):
            check(root, case, args.binary)
        if args.stream_binary:
            for case in ("connect", "browser"):
                check(root, case, args.stream_binary)
        assert [p for p in root.rglob("*") if p.is_file()] == [config]
        assert config.read_text() == settings
    print("Spotify PTY passed. Simulation, consent, resize, denial, interrupt and cleanup verified.")
