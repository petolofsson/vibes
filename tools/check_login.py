"""Private PTY and loopback sign-in smoke test. No browser, Google requests or real credentials."""
import argparse
import http.client
import json
import os
from pathlib import Path
import pty
import re
import signal
import subprocess
import sys
import tempfile
import termios
from urllib.parse import parse_qs, urlencode, urlsplit

from baseline import BINARY, ENV, drain, spawn_pty
from check_input import mouse, update_screen


def get(port, path):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        conn.request("GET", path)
        reply = conn.getresponse()
        assert b"CANARY" not in reply.read()
        return reply.status, reply.getheader("Location")
    finally:
        conn.close()


def check_broken_display(root, binary):
    """Keep input open while breaking only the output PTY during a redraw."""
    for mode, key, component in [("--demo", b"s", "terminal"), ("login", b"\t", "youtube")]:
        state = root / component
        env = dict(ENV, HOME=str(root), XDG_CONFIG_HOME=str(root), XDG_STATE_HOME=str(state),
                   XDG_RUNTIME_DIR=str(root))
        for name in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
            env.pop(name, None)
        keys, stdin = pty.openpty()
        display, stdout = pty.openpty()
        try:
            for tty in (stdin, stdout):
                termios.tcsetwinsize(tty, (24, 80))
            initial = termios.tcgetattr(stdin)
            process = subprocess.Popen([binary, "--plain", mode] + (["--browser-player"] if mode == "login" else []), env=env, stdin=stdin,
                                       stdout=stdout, stderr=subprocess.DEVNULL, start_new_session=True)
            try:
                frame = bytearray()
                for _ in range(25):
                    frame.extend(drain(display, 0.06))
                    if b"\x1b[?25l" in frame:
                        break
                assert b"\x1b[?25l" in frame
                os.close(display)
                display = None
                os.write(keys, key)
                assert process.wait(timeout=4) == 1
                assert termios.tcgetattr(stdin) == initial
                logged = (state / "vibes/vibes.log").read_bytes()
                assert re.fullmatch(rb"[\dT.Z:-]+ ERROR component=" + component.encode()
                                    + rb" code=frame_draw version=[\w.+-]+\n", logged)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait()
        finally:
            for fd in (keys, stdin, display, stdout):
                if fd is not None:
                    os.close(fd)


def check_graphics_resize(root, binary):
    """A resize can erase even the corners whose coordinates did not change."""
    env = dict(ENV, HOME=str(root), XDG_CONFIG_HOME=str(root), XDG_RUNTIME_DIR=str(root),
               XDG_STATE_HOME=str(root / "state"), TERM="xterm-kitty")
    for key in ("TMUX", "STY", "SSH_CONNECTION"):
        env.pop(key, None)
    master, tty = pty.openpty()
    termios.tcsetwinsize(tty, (35, 127))
    # Terminal theme intentionally uses text. Exercise the graphics path explicitly.
    process = spawn_pty([binary, "--theme", "rose", "login", "--browser-player"], tty, env)
    try:
        sizes = [(127, 35, 32), (93, 35, 24), (94, 35, 24), (75, 23, 24),
                 (60, 16, 24), (40, 20, 24), (180, 50, 32), (127, 35, 32)]
        for index, (width, height, expected) in enumerate(sizes):
            if index:
                termios.tcsetwinsize(tty, (height, width))
                # The child has no controlling terminal to deliver SIGWINCH.
                process.send_signal(signal.SIGWINCH)
            # Four corners and four edges per button, ribbon and optional logo.
            data = bytearray()
            for _ in range(25):
                data.extend(drain(master, 0.06))
                ids = set(re.findall(rb"\x1b_Ga=T,[^;]*,i=(\d+),", data))
                if len(ids) >= expected:
                    break
            assert len(ids) == expected, (width, len(ids), expected)
            assert b"127.0.0.1" not in data and b"CANARY" not in data
        os.write(master, b"\x1b")
        drain(master, 0.1)
        assert process.wait(timeout=4) == 0
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(tty)


def exercise(root, action, binary, manual):
    env = dict(ENV, HOME=str(root), XDG_CONFIG_HOME=str(root), XDG_RUNTIME_DIR=str(root),
               XDG_STATE_HOME=str(root / "state"), BROWSER="CANARY", NO_COLOR="1")
    # Keep test redirects off the real desktop, including on graphical hosts.
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(key, None)
    master, tty = pty.openpty()
    termios.tcsetwinsize(tty, (24, 80))
    original = termios.tcgetattr(tty)
    comments = action != "read-only"
    args = [binary, "--plain", "login", "--browser-player"]
    if not comments:
        args.append("--read-only")
    elif action == "comments":
        args.append("--comments")
    process = spawn_pty(args, tty, env)
    data = bytearray()

    def frame(keys=b""):
        if keys:
            os.write(master, keys)
        for _ in range(25):
            data.extend(drain(master, 0.06))
            if b"\x1b[?25l" in data or process.poll() is not None:
                break
        assert b"CANARY" not in data
        out = bytes(data)
        data.clear()
        return out

    try:
        screen = [bytearray(b" " * 80) for _ in range(24)]
        first = frame()
        update_screen(screen, first)
        scope = b"youtube.force-ssl" if comments else b"youtube.readonly"
        notice = b"\n".join(screen)
        assert (b"Public comments" if comments else b"Private notes") in notice
        assert b"F4 select" in notice and b"Agree & sign in" in notice
        assert b"owned playlists" in notice and b"stay local" in notice
        assert b"preloads up to 50" in notice and b"7 days" in notice
        assert b"vibes" in screen[0] and b"YouTube Terms & Vibes privacy notice" in notice
        assert first.isascii(), "plain login should use ASCII decorations"
        if manual:
            assert b"displays a track link" in notice and b"local media sessions" not in notice
        else:
            assert b"shares a track link" in notice and b"local media sessions" in notice
        assert (b"Google grants more access than Vibes uses." in notice) == comments
        assert b"127.0.0.1" not in first
        assert b"[ ] Remember me" in notice
        if action == "cancel":
            update_screen(screen, frame(b"\x1b[6~"))
            assert b"Our promise is forever. We never collect telemetry." in b"\n".join(screen)
            update_screen(screen, frame(b"\x1b[5~"))
            y = next(i for i, line in enumerate(screen) if b"Remember me" in line)
            x = screen[y].index(b"Remember me") + 1
            update_screen(screen, frame(mouse(0, x, y + 1) + mouse(0, x, y + 1, release=True)))
            assert b"[x] Remember me" in screen[y] and b"Agree & sign in" in b"\n".join(screen)
            update_screen(screen, frame(b" "))
            assert b"[ ] Remember me" in screen[y]
            row = next(i for i, line in enumerate(screen) if b"Agree & sign in" in line)
            col = screen[row].index(b"Agree & sign in") + 1
            other = screen[row].index(b"Decline & exit") + 1
            assert frame(mouse(35, other - 2, row + 1)), "missing hover on Decline padding"
            assert not frame(mouse(35, other, row + 1)), "redrew within Decline"
            assert frame(mouse(35, col - 1, row + 1)), "missing hover on Agree padding"
            assert not frame(mouse(35, col + 1, row + 1) * 50), "redrew the same target"
            assert frame(mouse(0, col, row + 1)), "missing press"
            assert b"http:" not in frame(mouse(0, 1, 1, release=True))
            y = next(i for i, line in enumerate(screen) if b"privacy notice" in line)
            x = screen[y].index(b"privacy notice") + 1
            update_screen(screen, frame(mouse(0, x, y + 1) + mouse(0, x, y + 1, release=True)))
            notice = b"\n".join(screen)
            for label in (b"04 / Security and Privacy", b"www.youtube.com/t/terms",
                          b"myaccount.google.com/connections", b"Our promise is forever.",
                          b"Vibes never sends", b"vibes logout"):
                assert label in notice, notice
            update_screen(screen, frame(b"\x1b"))
            for number, detail in [(b"01", b"YouTube API Services"),
                                   (b"02", b"browser uses its own account"),
                                   (b"03", b"youtube.force-ssl")]:
                y = next(i for i, line in enumerate(screen) if line.lstrip(b" |").startswith(number))
                x = screen[y].index(number)
                # PTY coordinates start at 1. Press the left padding, release on the description.
                update_screen(screen, frame(mouse(0, x, y + 1) + mouse(0, x + 7, y + 2, release=True)))
                assert detail in b"\n".join(screen)
                if number == b"02":
                    assert b"open source tools" in b"\n".join(screen)
                if number == b"03":
                    assert b"editing and deleting other content" in b"\n".join(screen)
                    assert b"video" not in b"\n".join(screen).lower()
                if number == b"01":
                    assert b"Browse > Account" not in b"\n".join(screen)
                update_screen(screen, frame(b"\x1b"))
                assert b"Agree & sign in" in b"\n".join(screen)
            for keys, expected in [(b"\t", b">|  Decline & exit"),
                                   (b"\t", b">01"),
                                   (b"\x1bOS", b"YouTube API Services"),
                                   (b"s", b"browser uses its own account"),
                                   (b"s", b"youtube.force-ssl"),
                                   (b"s", b"04 / Security and Privacy"),
                                   (b"s", b"01 / Your library"),
                                   (b"w", b"04 / Security and Privacy"),
                                   (b"\x1b", b"Agree & sign in")]:
                update_screen(screen, frame(keys))
                assert expected in b"\n".join(screen)
            # Reflow the existing consent screen. No decision while reading details.
            termios.tcsetwinsize(tty, (20, 40))
            process.send_signal(signal.SIGWINCH)
            screen = [bytearray(b" " * 40) for _ in range(20)]
            update_screen(screen, frame())
            notice = b"\n".join(screen)
            for label in (b"Remember me", b"YouTube Terms", b"F4 select",
                          b"Agree & sign in", b"Decline", b"01  Your library"):
                assert label in notice, notice
            border = b"+" + b"-" * 38 + b"+"
            assert screen.count(border) == 4 and b"-" * 36 in screen[3], notice
            assert screen[-10] == border
            fixed = b"\n".join(screen[-10:])
            for keys, expected in [(mouse(65, 17, 7), False), (b"\x1b[A", True),
                                   (b"s", False), (mouse(64, 17, 7), True)]:
                update_screen(screen, frame(keys))
                assert (b"01  Your library" in b"\n".join(screen)) == expected, screen
                assert fixed == b"\n".join(screen[-10:])
            update_screen(screen, frame(b"\x1b[6~"))
            row = next(i for i, line in enumerate(screen) if b"02  YouTube Music" in line)
            update_screen(screen, frame(mouse(0, 9, row + 1) + mouse(0, 9, row + 1, release=True)))
            assert b"02 / YouTube Music" in screen[1] and screen[0] == border, screen
            update_screen(screen, frame(b"\x1b"))
            assert b"02  YouTube Music" in screen[row], screen
            while b"04  Security and Privacy" not in b"\n".join(screen):
                before = b"\n".join(screen)
                update_screen(screen, frame(b"\x1b[6~"))
                assert before != b"\n".join(screen), screen
                assert fixed == b"\n".join(screen[-10:])
            row = next(i for i, line in enumerate(screen) if b"04  Security and Privacy" in line)
            update_screen(screen, frame(mouse(0, 9, row + 1) + mouse(0, 9, row + 1, release=True)))
            assert b"04 / Security and Privacy" in screen[1], screen
            update_screen(screen, frame(b"\x1b"))
            for keys, expected in [(b"?", b"1/2"), (mouse(65, 17, 7), b"2/2"),
                                   (b"w", b"1/2"), (b"s", b"2/2"),
                                   (b"\x1b", b"Agree & sign in")]:
                update_screen(screen, frame(keys))
                assert expected in b"\n".join(screen), screen
            os.write(master, b"\x1b")
            code = 0
        else:
            assert b"http:" not in frame(b"\x1b[200~\r\x1b[201~")
            if action == "deny":
                update_screen(screen, frame(b" "))
                assert b"[x] Remember me" in b"\n".join(screen)
            if action == "comments":
                row = next(i for i, line in enumerate(screen) if b"Agree & sign in" in line)
                col = screen[row].index(b"Agree & sign in") + 1
                output = frame(mouse(0, col, row + 1) + mouse(0, col, row + 1, release=True))
            else:
                output = frame(b"\x1bOS")  # remapped Open on F4
            update_screen(screen, output)
            link = re.search(rb"http://127\.0\.0\.1:(\d+)(/[\w-]{43})", b"\n".join(screen))
            assert link, "expected a complete local link in the terminal"
            port = int(link[1])
            status, target = get(port, link[2].decode())
            assert status == 303 and "CANARY-secret" not in target
            update_screen(screen, frame())
            waiting = b"\n".join(screen)
            assert b"Finish signing in with Google" in waiting
            assert b"127.0.0.1" not in waiting
            url = urlsplit(target)
            assert (url.scheme, url.netloc) == ("https", "accounts.google.com")
            query = parse_qs(url.query)
            assert query["hl"] == ["en"]
            assert query["redirect_uri"] == [f"http://127.0.0.1:{port}/"]
            assert query["scope"] == ["https://www.googleapis.com/auth/" + scope.decode()]
            assert query["code_challenge_method"] == ["S256"]
            if action == "deny":
                assert query["access_type"] == ["offline"] and query["prompt"] == ["consent select_account"]
            else:
                assert query["access_type"] == ["online"] and query["prompt"] == ["select_account"]
            assert get(port, "/?error=access_denied&state=wrong")[0] == 400
            if action in ("deny", "comments", "read-only"):
                denied = urlencode(dict(error="access_denied", state=query["state"][0],
                                        error_description="CANARY"))
                assert get(port, "/?" + denied)[0] == 200
                update_screen(screen, frame())
                denied_frame = b"\n".join(screen)
                assert b"127.0.0.1" not in denied_frame
                assert b"Google access denied" in denied_frame and b"Retry" in denied_frame
                assert b"CANARY" not in denied_frame
                if action == "deny":
                    fresh = frame(b"\x1bOS")
                    update_screen(screen, fresh)
                    new_link = re.search(rb"http://127\.0\.0\.1:(\d+)(/[\w-]{43})", b"\n".join(screen))
                    assert new_link and link[2] != new_link[2]
                    os.write(master, b"\x1b")
                    code = 0
                else:
                    os.write(master, b"\x1b")
                    code = 4
            else:
                assert b"Quit Vibes?" in frame(b"\x03")
                os.write(master, b"\x1bOS")
                code = 0
        assert process.wait(timeout=4) == code
        last = frame()
        assert b"\x1b[?1049l" in last and termios.tcgetattr(tty) == original
        if action != "cancel":
            assert query["state"][0].encode() not in last
            try:
                get(port, "/")
                raise AssertionError("listener still open")
            except ConnectionRefusedError:
                pass
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(tty)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--manual-link", action="store_true", help="expect a build without D-Bus")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as home:
        root = Path(home).resolve()
        directory = (root / "Library/Application Support" if sys.platform == "darwin" else root) / "vibes"
        directory.mkdir(mode=0o700, parents=True)
        client = directory / "youtube-client.json"
        client.write_text(json.dumps({"installed": {
            "client_id": "CANARY.apps.googleusercontent.com",
            "client_secret": "CANARY-secret",
            "auth_uri": "https://invalid.invalid/",
        }}))
        client.chmod(0o600)
        (directory / "config.toml").write_text('schema_version=1\n[keys]\nopen="F4"\n')
        if sys.platform == "linux":
            check_broken_display(root, args.binary)
        snapshot = {p: p.read_bytes() for p in root.rglob("*") if p.is_file()}
        check_graphics_resize(root, args.binary)
        for action in ("cancel", "deny", "interrupt", "comments", "read-only"):
            exercise(root, action, args.binary, args.manual_link or sys.platform != "linux")
        log = directory / "vibes.log" if sys.platform == "darwin" else root / "state/vibes/vibes.log"
        lines = log.read_bytes().splitlines()
        assert len(lines) == 2
        assert all(re.fullmatch(rb"[\dT.Z:-]+ ERROR component=youtube code=access_denied version=[\w.+-]+",
                                line) for line in lines)
        assert snapshot == {p: p.read_bytes() for p in root.rglob("*") if p.is_file() and p != log}
    print("Login PTY passed. Graphics resize, both scopes, consent, remapping, denial, confirmed quit, cleanup and home verified.")
