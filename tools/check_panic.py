"""Helper for terminal::tests::panic_restores_terminal. Only runs a test binary."""
import os
import pty
import re
import time
import sys
import termios

from baseline import drain, spawn_pty


for mode in ("ui", "worker"):
    fd, tty = pty.openpty()
    try:
        before = termios.tcgetattr(tty)
        env = dict(os.environ, VIBES_TEST_CHILD=mode, TERM="xterm-kitty")
        for key in ("TMUX", "STY", "SSH_CONNECTION", "NO_COLOR"):
            env.pop(key, None)
        process = spawn_pty([sys.argv[1], "--exact", "terminal::tests::panic_restores_terminal",
                             "--nocapture"], tty, env)
        try:
            data = bytearray()
            end = time.monotonic() + 5
            while process.poll() is None and time.monotonic() < end:
                data.extend(drain(fd, .02))
            assert (process.wait(timeout=1) == 0) == (mode == "worker")
            data.extend(drain(fd, 0))
            before_leave, after = data.split(b"?1049l", 1)
            sent = set(re.findall(rb"Ga=T,[^;]*?i=(\d+),", before_leave))
            deleted = set(re.findall(rb"Ga=d,d=I,i=(\d+),", before_leave))
            assert sent and sent <= deleted, (len(sent), len(deleted))
            assert all(0x56494201 <= int(i) <= 0x56494240 for i in deleted)
            assert b"\x1b_G" not in after
            assert b"private canary" not in data
            error = data.index(b"vibes: unexpected failure")
            for token in (b"?1049h", b"?1000h", b"?1002h", b"?1003h", b"?1006h", b"?1006l", b"?1003l", b"?1002l", b"?1000l", b"?2004l", b"?25h", b"?1049l"):
                assert data.count(token) == 1 and data.index(token) < error, token
            assert before == termios.tcgetattr(tty)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
    finally:
        os.close(fd)
        os.close(tty)
