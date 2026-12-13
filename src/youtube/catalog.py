"""One anonymous YouTube Music query per isolated process. No account inputs."""
import json
import re
import sys
from importlib.metadata import version
from urllib.parse import urlsplit


def client(*, mood=False):
    if version("ytmusicapi") != "1.12.4":
        raise ImportError
    import requests
    from ytmusicapi import YTMusic

    class MusicSession(requests.Session):
        remaining = 10

        def request(self, method, url, **kwargs):
            endpoint = urlsplit(url)
            if (self.remaining <= 0 or endpoint.scheme != "https"
                    or endpoint.netloc != "music.youtube.com"
                    or (method.upper(), endpoint.path) not in {
                        ("GET", ""), ("GET", "/"),
                        ("POST", "/youtubei/v1/search"),
                        ("POST", "/youtubei/v1/next"),
                        ("POST", "/youtubei/v1/browse"),
                    }):
                raise ValueError
            self.remaining -= 1
            kwargs.update(allow_redirects=False, stream=True, timeout=(3, 6), verify=True)
            kwargs["headers"] = {**(kwargs.get("headers") or {}), "Accept-Encoding": "identity"}
            with super().request(method, url, **kwargs) as response:
                if response.status_code != 200 or response.headers.get("Content-Encoding", "identity") != "identity":
                    raise ValueError
                data = bytearray()
                for chunk in response.iter_content(65536):
                    if len(data) + len(chunk) > (12 if mood else 4) * 1024 * 1024:
                        raise ValueError
                    data.extend(chunk)
                response._content = bytes(data)
                return response

    session = MusicSession()
    session.trust_env = False
    return YTMusic(requests_session=session)


def duration(item):
    seconds = item.get("duration_seconds")
    if type(seconds) is int and 0 < seconds < 86400:
        return seconds
    stamp = item.get("length") or item.get("duration")
    if isinstance(stamp, str) and re.fullmatch(r"[0-9]{1,3}(?::[0-5][0-9]){1,2}", stamp):
        seconds = 0
        for part in stamp.split(":"):
            seconds = seconds * 60 + int(part)
        if 0 < seconds < 86400:
            return seconds
    return None


def songs(items, exclude=None):
    seen = {exclude}
    for item in items:
        if not isinstance(item, dict):
            continue
        # A radio card may offer a separate audio recording of a music video.
        if item.get("videoType") == "MUSIC_VIDEO_TYPE_OMV":
            audio = item.get("counterpart")
            if isinstance(audio, dict) and audio.get("videoType") == "MUSIC_VIDEO_TYPE_ATV":
                item = audio
        if (item.get("resultType", "song") != "song"
                or item.get("videoType") not in (None, "MUSIC_VIDEO_TYPE_ATV")
                or (not item.get("videoType") and (item.get("views") or item.get("podcast")))
                or item.get("isAvailable") is False):
            continue
        key = item.get("videoId")
        title = item.get("title")
        if not (isinstance(key, str) and re.fullmatch(r"[a-zA-Z0-9_-]{11}", key)
                and key not in seen and isinstance(title, str) and title.strip()):
            continue
        artists = [a["name"] for a in item.get("artists") or []
                   if isinstance(a, dict) and isinstance(a.get("name"), str)]
        if not artists:
            continue  # Exclude non-song cards such as podcasts and playlists.
        seen.add(key)
        album = item.get("album")
        name = album.get("name") if isinstance(album, dict) else album
        yield dict(id=key, duration=duration(item), title=title[:160], artist=", ".join(artists)[:160],
                   album=name[:160] if isinstance(name, str) else "")
        if len(seen) > 100:
            break


def releases(yt, cards):
    tracks = []
    keys = set()
    for card in cards:
        key = card.get("browseId") if isinstance(card, dict) else None
        if (isinstance(key, str) and re.fullmatch(r"MPRE[a-zA-Z0-9_-]{4,80}", key)
                and key not in keys):
            keys.add(key)
            tracks.extend(yt.get_album(key)["tracks"][:5])
            if len(keys) == 4:
                break
    return list(songs(tracks))


# Keep provider identifiers here and in the host. A shelf is a snapshot, so
# opening it never re-fetches Home by an index that may already have moved.
def cards(items):
    seen = set()
    for item in items:
        if not isinstance(item, dict):
            continue
        title = item.get("title")
        if not isinstance(title, str) or not title.strip():
            continue
        if item.get("videoId"):
            song = next(songs([item]), None)
            if not song:
                continue
            card = song
            identity = ("song", song["id"])
        else:
            browse = item.get("browseId") or ""
            playlist = item.get("playlistId") or ""
            params = item.get("params") or ""
            if isinstance(browse, str) and re.fullmatch(r"MPRE[a-zA-Z0-9_-]{4,80}", browse):
                identity = ("album", browse)
            elif isinstance(browse, str) and re.fullmatch(r"UC[a-zA-Z0-9_-]{22}", browse):
                identity = ("artist", browse)
            elif isinstance(playlist, str) and re.fullmatch(r"[a-zA-Z0-9_-]{8,100}", playlist):
                identity = ("playlist", playlist)
            elif isinstance(params, str) and re.fullmatch(r"[a-zA-Z0-9_=%-]{1,256}", params):
                identity = ("mood", params)
            else:
                continue
            card = dict(title=title[:160], folder=identity[0], key=identity[1])
        if identity not in seen:
            seen.add(identity)
            yield card
        if len(seen) == 100:
            break


def sections(yt, group):
    if group == "home":
        shelves = [(s.get("title"), s.get("contents")) for s in yt.get_home(limit=18)
                   if isinstance(s, dict)]
    elif group == "explore":
        labels = {"new_releases": "New albums & singles", "top_songs": "Top songs",
                  "moods_and_genres": "Moods & genres", "trending": "Trending"}
        shelves = [(labels[k], v.get("items") if isinstance(v, dict) else v)
                   for k, v in yt.get_explore().items() if k in labels]
    elif group == "charts":
        labels = {"artists": "Top artists", "daily": "Daily charts", "weekly": "Weekly charts"}
        shelves = [(labels[k], v) for k, v in yt.get_charts().items() if k in labels]
    else:
        raise ValueError
    result = []
    remaining = 240 * 1024
    for title, items in shelves[:32]:
        if not isinstance(title, str) or not title.strip() or not isinstance(items, list):
            continue
        shelf = dict(title=title[:160], cards=list(cards(items)))
        size = len(json.dumps(shelf, ensure_ascii=False).encode()) + 2
        if shelf["cards"] and size <= remaining:
            result.append(shelf)
            remaining -= size
    return result


def folder(yt, kind, key):
    if not isinstance(key, str):
        raise ValueError
    if kind == "album" and re.fullmatch(r"MPRE[a-zA-Z0-9_-]{4,80}", key):
        return list(songs(yt.get_album(key)["tracks"]))
    if kind == "artist" and re.fullmatch(r"UC[a-zA-Z0-9_-]{22}", key):
        artist = yt.get_artist(key)
        return list(cards((artist.get("songs") or {}).get("results") or
                          (artist.get("albums") or {}).get("results") or []))
    if kind == "playlist" and re.fullmatch(r"[a-zA-Z0-9_-]{8,100}", key):
        if key.startswith("RD") and not key.startswith("RDCL"):
            return list(songs(yt.get_watch_playlist(playlistId=key, limit=50)["tracks"]))
        return list(songs(yt.get_playlist(key, limit=100)["tracks"]))
    if kind == "mood" and re.fullmatch(r"[a-zA-Z0-9_=%-]{1,256}", key):
        return list(cards(yt.get_mood_playlists(key)))
    raise ValueError


def query(yt, request):
    kind = request["kind"]
    if kind == "sections":
        return sections(yt, request["group"])
    if kind == "folder":
        return folder(yt, request["folder"], request["key"])
    seed = request.get("seed")
    if kind == "lyrics":
        if not isinstance(seed, str) or not re.fullmatch(r"[a-zA-Z0-9_-]{11}", seed):
            raise ValueError
        key = yt.get_watch_playlist(videoId=seed, limit=1).get("lyrics")
        if not key:
            return []
        result = yt.get_lyrics(key, timestamps=True)
        if result is None:
            result = yt.get_lyrics(key, timestamps=False)
        if not result:
            return []
        if result["hasTimestamps"]:
            return [[line.start_time // 1000, line.text] for line in result["lyrics"]]
        return [[None, line] for line in result["lyrics"].splitlines()]
    if kind == "search":
        return list(songs(yt.search(request["query"], filter="songs", limit=100)))
    if kind == "refill":
        import random

        seeds = request["seeds"]
        if not isinstance(seeds, list) or not 1 <= len(seeds) <= 5 or any(
                not isinstance(key, str) or not re.fullmatch(r"[a-zA-Z0-9_-]{11}", key)
                for key in seeds):
            raise ValueError
        # Share the bounded session and stop on transport or rate-limit errors.
        unique = dict.fromkeys(seeds)
        pool = []
        for key in unique:
            # In the pinned client the limit is a minimum. Use the first batch
            # per seed for a mix, avoiding extra continuation requests.
            result = yt.get_watch_playlist(videoId=key, radio=True,
                                           limit=1 if len(unique) > 1 else 25)
            pool.extend((result.get("tracks") or [])[:25])
        if len(unique) > 1:
            random.SystemRandom().shuffle(pool)
        return list(songs(pool))
    if kind == "radio" or (kind == "picks" and seed):
        radio = kind == "radio"
        queue = yt.get_watch_playlist(videoId=seed, radio=radio, limit=50 if radio else 25)
        return list(songs(queue["tracks"], None if radio else seed))
    if kind == "picks":
        cards = [entry for shelf in yt.get_home(limit=6) for entry in shelf.get("contents", [])
                 if isinstance(entry, dict)]
        picks = list(songs(cards))
        if picks:
            return picks
        for card in cards:
            playlist = card.get("playlistId")
            if isinstance(playlist, str) and re.fullmatch(r"PL[a-zA-Z0-9_-]{8,80}", playlist):
                picks = list(songs(yt.get_playlist(playlist, limit=50)["tracks"]))
                break
        return picks or releases(yt, cards)
    if kind == "discovery":
        explore = yt.get_explore()
        tracks = list(songs((explore.get("trending") or {}).get("items", [])))
        # Some regions return albums instead of a trending songs shelf.
        return tracks or releases(yt, explore.get("new_releases") or [])
    raise ValueError


if __name__ == "__main__":
    try:
        request = json.load(sys.stdin)
        yt = client(mood=request.get("folder") == "mood")
        print(json.dumps(query(yt, request), ensure_ascii=False))
    except ImportError:
        sys.exit(2)
    except Exception:
        sys.exit(3)
