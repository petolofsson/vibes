"""Verify offline trace boundaries after building debug and release binaries."""
from pathlib import Path
import signal
import tempfile

from baseline import Demo, ENV


def check(directory, profile, action, code):
    path = directory / f"{profile}-{code}.trace"
    env = dict(ENV, VIBES_TRACE=str(path))
    with Demo(binary=Path("target", profile, "vibes"), env=env) as demo:
        demo.frame()
        for key in b"/PRIVATE\r":
            demo.frame(bytes([key]))
        assert not path.exists(), "Trace written while the terminal was active"
        demo.close(action, code)
    if profile == "debug" and code == 0:
        data = path.read_text()
        assert data.startswith("v1 overwritten 0\n")
        assert " Edit " in data and "PRIVATE" not in data
        assert not path.stat().st_mode & 0o077
    else:
        assert not path.exists()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        root = Path(tmp).resolve()
        check(root, "debug", b"\x03\r", 0)
        check(root, "debug", signal.SIGTERM, 143)
        check(root, "release", b"\x03\r", 0)
    print("Demo trace passed for normal exit, interruption and release.")
