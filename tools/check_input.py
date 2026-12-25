"""Smoke-test terminal mouse reporting and default keys on a Unix PTY."""
import os
import pty
import re
import signal
import subprocess
import sys
import tempfile
import termios
from pathlib import Path

from baseline import BINARY, ENV, drain, spawn_pty


def mouse(button, column, row, release=False):
    # SGR mouse coordinates are one-based.
    end = "m" if release else "M"
    return f"\x1b[<{button};{column};{row}{end}".encode()


def click(column, row):
    return mouse(0, column, row) + mouse(0, column, row, release=True)


def update_screen(screen, update, x=0, y=0):
    """Apply Ratatui's cell differences to a fixed-size, plain ASCII screen."""
    width = len(screen[0])
    for token in re.findall(rb"\x1b\[[0-9;?]*[a-zA-Z]|[^\x1b]+", update):
        if token.startswith(b"\x1b"):
            if token.endswith(b"H"):
                y, x = [int(n) - 1 for n in token[2:-1].split(b";")]
            continue
        for c in token:
            if x == width:
                x, y = 0, y + 1
            screen[y][x] = c
            x += 1
    return x, y


def check(width, height, no_mouse, root, late_init=False):
    master, tty = pty.openpty()
    termios.tcsetwinsize(tty, (height, width))
    original = termios.tcgetattr(tty)
    env = dict(ENV, HOME=str(root), XDG_CONFIG_HOME=str(root),
               XDG_STATE_HOME=str(root / "state"))
    args = [BINARY, "--demo", "--plain"]
    if late_init:
        base = root / "Library/Application Support" if sys.platform == "darwin" else root
        config = base / "vibes/config.toml"
    else:
        config = root / "config.toml"
        config.write_text("schema_version=1\n[ui]\nplain=true\nmouse=true\n")
        args.extend(["--config", config])
    if no_mouse:
        args.append("--no-mouse")
    proc = spawn_pty(args, tty, env)

    screen = [bytearray(b" " * width) for _ in range(height)]

    def send(keys=b"", expected=b""):
        if keys:
            os.write(master, keys)
        data = bytearray()
        # Ratatui sends cell differences, even in the middle of a single word.
        # All fixtures used here are ASCII.
        x = y = 0
        for _ in range(12):
            update = drain(master, 0.1)
            data.extend(update)
            x, y = update_screen(screen, update, x, y)
            if expected in b"\n".join(screen):
                return data
        raise AssertionError(f"Missing {expected!r} in {screen!r}")

    def resize(cols, rows, expected):
        screen[:] = [bytearray(b" " * cols) for _ in range(rows)]
        termios.tcsetwinsize(tty, (rows, cols))
        # The isolated child has no controlling terminal to forward SIGWINCH.
        proc.send_signal(signal.SIGWINCH)
        send(expected=expected)

    def position(label):
        for row, line in enumerate(screen, 1):
            if label in line:
                return line.index(label) + 1, row
        raise AssertionError(f"Missing control {label!r}")

    def capture(data, suffix):
        for mode in (b"1000", b"1002", b"1003", b"1006"):
            assert (b"\x1b[?" + mode + suffix in data) == (not no_mouse), data[-300:]

    try:
        initial = send(expected=b"OFFLINE DEMO")
        assert b"WASD nav   Space play/pause   Enter select" in screen[-2] and b"^C" in initial
        capture(initial, b"h")
        if late_init:
            assert not config.parent.exists()
            subprocess.run([BINARY, "config", "init"],
                           env=env, check=True, stdout=subprocess.PIPE)
            assert config.is_file()
            config.write_text('schema_version=1\n[keys]\nfilter="e"\n')
            send(expected=b"E filter")
            config.write_text('schema_version=1\n')
            send(expected=b"/ filter")
        assert not screen[0].strip() and not screen[-1].strip()
        assert all(line[0] == line[-1] == 32 for line in screen)
        if width >= 100:
            # The divider sits below the junction before the tab titles.
            title, _ = position(b"Lyrics | Comments")
            column = title - 3
            row = (height - 7) // 2 + 1
            assert screen[row - 1][column - 1] == ord(">")
            send(click(column, row))
            if not no_mouse:
                assert b"Lyrics | Comments" not in b"".join(screen)
                assert screen[row - 1][-2] == ord("<")
                send(b"d", b"Lyrics | Comments")
                assert screen[row - 1][column - 1] == ord("<")
                send(b"a")
                assert b"Lyrics | Comments" not in b"".join(screen)
                send(b"d", b"Lyrics | Comments")
                send(click(column, row))
                send(b"a")
                assert b"Lyrics | Comments" in b"".join(screen)
            assert screen[row - 1][column - 1] == ord(">")
        if not no_mouse:
            send(mouse(0, *position(b"Queue")), b"3 tracks")
            assert b"Lyrics | Comments | Related | Queue" in b"".join(screen)
            send(mouse(0, *position(b"Info")), b"TRACKS")
            assert b"3 tracks" in b"".join(screen)
            send(mouse(0, *position(b"Info")), b"3 tracks")
            send(mouse(0, *position(b"02 Snow in May")), b"Up next")
            dest = position(b"03 Semaphore")
            send(mouse(32, *dest) + mouse(0, *dest, release=True), b"03 Snow in May")
            send(b"u", b"02 Snow in May")
            send(mouse(0, *position(b"Lyrics")), b"Count every window")
            send(b"\x1b", b"TRACKS")
        # Clicking shortcut text or volume has no effect.
        send(mouse(0, *position(b"quit")))
        step = 7 if width == 120 else 6
        gap = b" " * (step - 1)
        paused = b"<" + gap + b">" + gap + b">"
        send(mouse(0, *position(b"80%")))
        assert b"########--  80%   RP SH" in screen[-5] and b"II " in screen[-5]
        send(mouse(64, *position(b"########--")) * 3, b"80%" if no_mouse else b"########.-  83%")
        send(mouse(65, *position(b"%")), b"########--  80%")
        if no_mouse:
            send(mouse(0, *position(b"II ")))
            assert b"II " in screen[-5]
            send(b" ", paused)
        else:
            send(mouse(0, *position(b"II ")), paused)
            x, y = position(b"Info")
            assert send(mouse(35, x, y)), "missing player hover"
            assert not send(mouse(35, x + 1, y) * 100), "redrew within Info"
            assert send(mouse(35, *position(b"quit"))), "hover did not clear"
            assert not send(mouse(35, *position(b"quit"))), "shortcut hint responded"
            bar = height - 6
            dot = screen[-7].index(ord("|"), 12) + 1
            send(mouse(0, dot, bar))
            send(mouse(32, 13, bar), b"-04:18")
            assert screen[-7][12] == ord("|") and b"00:00" in screen[-7]
            send(mouse(0, 13, bar, release=True), b"-04:18")
            last = width - 12
            send(mouse(0, last, bar) + mouse(0, last, bar, release=True), b"04:17")
            assert b"-00:01" in screen[-7]
            send(b"A", b"04:12")
            send(b"D", b"04:17")
            separator = b"  /" if width == 120 else b" /"
            send(mouse(0, 6 + 2 * step, height - 4), b"Snow in May" + separator)
            send(mouse(0, 6, height - 4), b"Window Seat" + separator)
            send(mouse(65, 36, 8), b"02 / 24")
            send(mouse(0, *position(b"[+ Playlist]")), b"ADD TO PLAYLIST")
            send(b"\x1b", b"WASD")
            send(b"\x01", b"Now playing")
            send(b"\t", b"Tab Playing")
            send(b"\t", b"Now playing")
            send(b"\x1b", b"WASD")
            send(mouse(0, *position(b"[+]")), b"Now playing")
            send(b"\x1b", b"WASD")
            send(b"\x11", b"Play next")
            send(b"u", b"Queue edit undone")
            send(b"\x0e", b"Added 1")
            send(b"u", b"Queue edit undone")
            # SGR modifier bits for Ctrl and Shift, then a filtered queue edit.
            for modifier, song, expected in [(16, b"East Platform", b"1 marked"),
                                              (4, b"Railway Glass", b"4 marked")]:
                pos = position(song)
                send(mouse(modifier, *pos) + mouse(modifier, *pos, release=True), expected)
            send(b"\x1b", b"05 / 24")
            send(b"/east\r", b"01 / 01")
            send(b"\x0e", b"02 / 24")
            send(b"u", b"Queue edit undone")
            repeat = position(b"RP")
            for mode in [b"Repeat All", b"Repeat One", b"Repeat Off"]:
                send(click(*repeat), mode)
            shuffle = position(b"SH")
            send(click(*shuffle), b"Shuffle on")
            assert b"80%   RP S*" in screen[-5]
            resize(40, 20, b"80%")
            send(b"?", b"Find")
            send(b"\x1b", b"WASD")
            send(b"\x03", b"Keep listening")
            send(click(*position(b"Keep listening")), b"WASD")
            resize(40, 10, b"80%")
            assert b"RP" not in b"".join(screen) and b"S*" not in b"".join(screen)
            send(b"\x15", b"Repeat All")
            resize(80, 23, b"VOL 80%   RA S*")
            resize(width, height, b"80%   RA S*")
            send(click(*repeat), b"80%   R1 S*")
            send(click(*repeat), b"80%   RP S*")
            send(click(*shuffle), b"Shuffle off")
            assert b"80%   RP SH" in screen[-5]
        send(b"?", b"Keybindings")
        send(b"\x1b", b"WASD")
        send(b"/", b"Filter | Type to filter")
        send(b"qws", b"qws")
        send(b"\x1b", b"WASD")
        for value, suffix in (("false", b"l"), ("true", b"h")):
            marker = "F6" if value == "true" else "F7"
            config.write_text(f'schema_version=1\n[ui]\nplain=true\nmouse={value}\npadding={value}\n[keys]\nhelp="{marker}"\n')
            capture(send(expected=marker.encode() + b" help"), suffix)
            assert position(b"vibes") == ((3, 2) if value == "true" else (2, 1))
            send(b"w", b"WASD")
        # Automatic updates must redraw hints immediately, even when paused.
        if b"II " in screen[-5]:
            send(b" ", paused)
        shortcuts = 'schema_version=1\n[keys]\nhelp="Ctrl+E"\nfilter="e"\n'
        logging = "" if not no_mouse else ('level="error"' if width == 120 else 'enabled=false')
        shortcuts = shortcuts.replace("[keys]", f"[logging]\n{logging}\n[keys]")
        config.write_text(shortcuts)
        send(expected=b"^E help")
        assert b"E filter" in screen[-2]
        send(b"?", b"^E help")
        send(b"\x05", b"Keybindings")
        # Save via rename while a menu is open. The next edit must still be watched.
        replacement = config.with_suffix(".tmp")
        replacement.write_text(shortcuts + 'append="Alt+Y"\n')
        replacement.replace(config)
        send(expected=b"Alt+Y")
        send(b"\x1b", b"^E help")
        config.write_text('schema_version=1\n[keys]\nfilter="w"\n')
        send(expected=b"Key conflict")
        send(b"e", b"Filter | Type to filter")
        send(b"e", b"Filter e_")
        config.write_text('schema_version=1\n[keys]\nfilter="x"\n')
        # An in-progress edit survives a valid reload.
        send(b"e", b"Filter ee_")
        send(b"\x1b", b"X filter")
        send(b"x", b"Filter | Type to filter")
        send(b"\x1b", b"X filter")
        assert not drain(master, 0.25), "Unexpected redraw while paused"
        # Ratatui still resets colors and hides the cursor on an unchanged frame.
        def painted_cells(update):
            return re.sub(rb"\x1b\[[0-9;?]*[a-zA-Z]", b"", update)

        for outward, inward in [(b"a", b"d"), (b"d", b"a")]:
            assert painted_cells(send(outward)), "Missing focus change from the main list"
            assert not painted_cells(send(outward)), "Moved past the outer sidebar"
            assert painted_cells(send(inward, b"X filter")), "Missing return to the main list"
        # A Unix terminal sends NUL for Ctrl+Space. Exercise it without a live account.
        config.write_text('schema_version=1\n[keys]\nmusic_search=[]\nfilter="Ctrl+Space"\n')
        send(expected=b"^Space filter")
        send(b"\x00", b"Filter | Type to filter")
        send(b"\x1b", b"^Space filter")
        relaunch = width == 120 and not no_mouse
        if relaunch:
            # Hide both panels and quit while visiting Browse temporarily.
            send(click(screen[row - 1].index(b"<") + 1, row))
            send(click(column, row))
            assert screen[row - 1][1] == ord(">") and screen[row - 1][-2] == ord("<")
            send(b"a")
            assert screen[row - 1][1] != ord(">")
        send(b"\x03", b"QUIT VIBES?")
        send(b"\x1b", b"WASD")
        os.write(master, b"\x03\r")
        assert proc.wait(timeout=3) == 0
        final = drain(master, 0)
        capture(final, b"l")
        assert b"\x1b[?25h" in final and b"\x1b[?1049l" in final
        assert original == termios.tcgetattr(tty)
        state = root / "Library/Application Support" if sys.platform == "darwin" else root / "state"
        log = state / "vibes/vibes.log"
        if logging:
            assert not log.exists()
        else:
            assert re.fullmatch(rb"[\dT.Z:-]+ WARN component=config code=reload_failed version=[\w.+-]+\n",
                                log.read_bytes())
        if relaunch:
            screen = [bytearray(b" " * width) for _ in range(height)]
            proc = spawn_pty(args, tty, env)
            send(expected=b"OFFLINE DEMO")
            assert screen[row - 1][1] == ord(">") and screen[row - 1][-2] == ord("<")
            send(b"d", b"Lyrics | Comments")
            send(b"a")
            assert b"Lyrics | Comments" not in b"".join(screen)
            os.write(master, b"\x03\r")
            assert proc.wait(timeout=3) == 0
            assert original == termios.tcgetattr(tty)
        print(f"{width}x{height} mouse={not no_mouse} passed")
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        os.close(master)
        os.close(tty)


if __name__ == "__main__":
    for w, h in [(120, 35), (80, 24)]:
        for disabled in [False, True]:
            with tempfile.TemporaryDirectory() as tmp:
                check(w, h, disabled, Path(tmp).resolve(), late_init=(w == 80 and disabled))
