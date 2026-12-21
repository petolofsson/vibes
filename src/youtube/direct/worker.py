"""Anonymous, per-login yt-dlp worker. Only fixed responses or a single link leave this pipe."""
import re
import sys

out = sys.stdout
sys.stdout = sys.stderr
import yt_dlp
from yt_dlp.globals import plugin_dirs
from yt_dlp.version import __version__

if __version__ != sys.argv[1]:
    sys.exit(1)
plugin_dirs.value = []
opts = yt_dlp.parse_options(sys.argv[2:]).ydl_opts
opts.update(quiet=True, simulate=True, skip_download=True, check_formats=False)


def resolve(ydl, song, selector):
    ydl.format_selector = ydl.build_format_selector(selector)
    try:
        info = ydl.extract_info('https://music.youtube.com/watch?v=' + song, download=False)
    except yt_dlp.utils.DownloadError as error:
        # Never forward exception text (it may contain a private link).
        message = str(error).lower()
        if '429' in message or 'too many requests' in message:
            return 'limited'
        if 'requested format is not available' in message or 'video unavailable' in message:
            return 'unavailable'
        if any(reason in message for reason in ('timed out', 'connection reset', 'temporary failure in name resolution')):
            return 'transient'
        return 'failed'
    if not info or info.get('acodec') in (None, 'none') or info.get('is_live'):
        return 'unavailable'
    url = info['url']
    if any(c in url for c in '\r\n\t'):
        return 'failed'
    return f"{info.get('available_at') or 0}\t{url}"


with yt_dlp.YoutubeDL(opts) as ydl:
    print('ready', file=out, flush=True)
    for line in sys.stdin:
        song, selector = line.rstrip('\n').split('\t')
        if not re.fullmatch(r'[A-Za-z0-9_-]{11}', song):
            break
        try:
            answer = resolve(ydl, song, selector)
        except Exception:
            answer = 'failed'
        ydl.cookiejar.clear()
        print(answer, file=out, flush=True)
        del answer, line, song, selector
