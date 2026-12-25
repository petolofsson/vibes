"""One isolated Music query. Only opt-in Browse and recommendation reads may use a session."""
import json
import re
import sys
from importlib.metadata import version
from urllib.parse import urlsplit

LANGUAGE = "en"


class InvalidSession(Exception):
    pass


class WrongChannel(Exception):
    pass


def client(*, mood=False, auth=None, search=False):
    if version("ytmusicapi") != "1.12.4":
        raise ImportError
    import requests
    from ytmusicapi import YTMusic

    routes = {("GET", ""), ("GET", "/"), ("POST", "/youtubei/v1/next"),
              ("POST", "/youtubei/v1/browse")}
    if auth is not None:
        routes.add(("POST", "/youtubei/v1/account/account_menu"))
    if auth is None or search:
        routes.add(("POST", "/youtubei/v1/search"))

    class MusicSession(requests.Session):
        remaining = 10

        def request(self, method, url, **kwargs):
            endpoint = urlsplit(url)
            if (self.remaining <= 0 or endpoint.scheme != "https"
                    or endpoint.netloc != "music.youtube.com"
                    or (method.upper(), endpoint.path) not in routes):
                raise ValueError
            self.remaining -= 1
            kwargs.update(allow_redirects=False, stream=True, timeout=(3, 6), verify=True)
            # Keep the visitor bootstrap and API requests in the same language.
            headers = requests.structures.CaseInsensitiveDict(kwargs.get("headers"))
            headers.update({"Accept-Encoding": "identity", "Accept-Language": LANGUAGE})
            kwargs["headers"] = headers
            with super().request(method, url, **kwargs) as response:
                if response.status_code != 200 or response.headers.get("Content-Encoding", "identity") != "identity":
                    raise ValueError
                data = bytearray()
                for chunk in response.iter_content(65536):
                    if len(data) + len(chunk) > (12 if mood else 4) * 1024 * 1024:
                        raise ValueError
                    data.extend(chunk)
                response._content = bytes(data)
                if auth is not None and method.upper() == "POST":
                    context = response.json().get("responseContext", {})
                    if context.get("mainAppWebResponseContext", {}).get("loggedOut"):
                        raise WrongChannel
                return response

    session = MusicSession()
    session.trust_env = False
    return YTMusic(auth=auth, requests_session=session, language=LANGUAGE)


def browser_session(data):
    # Accept only an explicit library configuration, never a path or a token.
    from ytmusicapi.auth.auth_parse import determine_auth_type
    from ytmusicapi.auth.types import AuthType

    if not data or len(data) > 16384:
        raise InvalidSession
    try:
        headers = json.loads(data)
    except (ValueError, RecursionError):
        raise InvalidSession from None
    if not isinstance(headers, dict) or not all(
            isinstance(v, str) and v.isascii() and v.isprintable() for v in headers.values()):
        raise InvalidSession
    # In particular never forward Host, proxy, framing or routing headers.
    allowed = {"cookie", "authorization", "origin", "x-origin", "x-goog-authuser",
               "x-goog-visitor-id", "x-goog-pageid", "user-agent", "accept",
               "content-type", "x-youtube-client-name",
               "x-youtube-client-version"}
    auth = {k.lower(): v for k, v in headers.items() if k.lower() in allowed}
    origins = {auth[k] for k in ("origin", "x-origin") if k in auth}
    if (determine_auth_type(auth) != AuthType.BROWSER or not auth.get("cookie")
            or origins != {"https://music.youtube.com"}):
        raise InvalidSession
    return auth


def verify_channel(yt, expected):
    # The public account-info projection omits the stable channel ID.
    # Require exactly one active user's channel link in the account menu.
    try:
        response = yt._send_request("account/account_menu", {})
        popup = response["actions"][0]["openPopupAction"]["popup"]["multiPageMenuRenderer"]
        if "activeAccountHeaderRenderer" not in popup["header"]:
            raise WrongChannel
        channels = []
        for section in popup["sections"]:
            for item in section.get("multiPageMenuSectionRenderer", {}).get("items", []):
                link = item.get("compactLinkRenderer", {})
                if link.get("icon", {}).get("iconType") != "ACCOUNT_BOX":
                    continue
                target = link["navigationEndpoint"]["browseEndpoint"]
                context = target["browseEndpointContextSupportedConfigs"]
                if context["browseEndpointContextMusicConfig"]["pageType"] == "MUSIC_PAGE_TYPE_USER_CHANNEL":
                    channels.append(target["browseId"])
        if channels != [expected]:
            raise WrongChannel
    except (AttributeError, KeyError, TypeError, IndexError):
        raise WrongChannel from None


FOLDER_KEYS = {
    "album": r"MPRE[a-zA-Z0-9_-]{4,80}",
    "artist": r"UC[a-zA-Z0-9_-]{22}",
    "playlist": r"[a-zA-Z0-9_-]{8,100}",
    "mood": r"[a-zA-Z0-9_=%-]{1,256}",
}


def valid_folder(kind, key):
    return (isinstance(kind, str) and kind in FOLDER_KEYS and isinstance(key, str)
            and re.fullmatch(FOLDER_KEYS[kind], key) is not None)


def valid_refill(request):
    seeds = request.get("seeds")
    return (len(request) == 2 and isinstance(seeds, list) and 1 <= len(seeds) <= 5
            and all(isinstance(key, str) and re.fullmatch(r"[a-zA-Z0-9_-]{11}", key)
                    for key in seeds))


def signed_read(request):
    # Reject unexpected arguments before creating an authenticated client.
    kind = request.get("kind")
    if kind == "sections":
        return len(request) == 2 and request.get("group") in ("home", "explore", "charts")
    if kind == "folder":
        return len(request) == 3 and valid_folder(request.get("folder"), request.get("key"))
    if kind == "search":
        text = request.get("query")
        return (len(request) == 2 and isinstance(text, str) and text.isprintable()
                and 0 < len(text.strip()) <= len(text) <= 1024)
    if kind == "refill":
        return valid_refill(request)
    if kind in ("picks", "radio") and len(request) == 2:
        seed = request.get("seed")
        return isinstance(seed, str) and re.fullmatch(r"[a-zA-Z0-9_-]{11}", seed) is not None
    return len(request) == 1 and kind in ("picks", "discovery", "liked")


def execute(request, channel, data):
    if channel is None:
        if data or request.get("kind") == "liked":
            raise InvalidSession
        return query(client(mood=request.get("folder") == "mood"), request)
    if not isinstance(channel, str) or not re.fullmatch(r"UC[a-zA-Z0-9_-]{22}", channel):
        raise WrongChannel
    if not signed_read(request):
        raise InvalidSession
    yt = client(auth=browser_session(data), mood=request.get("folder") == "mood",
                search=request["kind"] == "search")
    verify_channel(yt, channel)
    if request["kind"] == "liked":
        return list(songs(yt.get_liked_songs(limit=100)["tracks"]))
    return query(yt, request, personal=True)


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


def search_results(items):
    # A mixed search can return profiles with artist-shaped IDs, albums with
    # playlist IDs and the same result in more than one section. Trust the type
    # only after validating the corresponding identifier.
    seen = set()
    for item in items:
        if not isinstance(item, dict):
            continue
        kind = item.get("resultType", "song")
        if kind == "song":
            card = next(songs([item]), None)
            if not card:
                continue
            key = card["id"]
        elif kind in ("album", "artist", "playlist"):
            key = item.get("browseId")
            title = item.get("title")
            detail = None
            if kind == "artist":
                title = item.get("artist") or title
                # A top artist card uses a linked name instead of a browseId.
                artists = item.get("artists")
                if not key and isinstance(artists, list) and artists and isinstance(artists[0], dict):
                    key, title = artists[0].get("id"), artists[0].get("name")
            elif kind == "playlist":
                key = item.get("playlistId") or (key.removeprefix("VL") if isinstance(key, str) else None)
                detail = item.get("author")
                if isinstance(detail, list):
                    detail = ", ".join(a["name"] for a in detail
                                       if isinstance(a, dict) and isinstance(a.get("name"), str))
            else:
                artists = [a["name"] for a in item.get("artists") or []
                           if isinstance(a, dict) and isinstance(a.get("name"), str)]
                artist = item.get("artist") or ", ".join(artists)
                detail = " · ".join(t for t in (artist, item.get("year")) if isinstance(t, str) and t)
            if not valid_folder(kind, key) or not isinstance(title, str) or not title.strip():
                continue
            card = dict(folder=kind, key=key, title=title[:160])
            if isinstance(detail, str) and detail.strip():
                card["detail"] = detail[:160]
        else:
            continue
        if (kind, key) not in seen:
            seen.add((kind, key))
            yield card
        if len(seen) == 100:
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
    if not valid_folder(kind, key):
        raise ValueError
    if kind == "album":
        return list(songs(yt.get_album(key)["tracks"]))
    if kind == "artist":
        artist = yt.get_artist(key)
        return list(cards((artist.get("songs") or {}).get("results") or
                          (artist.get("albums") or {}).get("results") or []))
    if kind == "playlist":
        if key.startswith("RD") and not key.startswith("RDCL"):
            return list(songs(yt.get_watch_playlist(playlistId=key, limit=50)["tracks"]))
        return list(songs(yt.get_playlist(key, limit=100)["tracks"]))
    if kind == "mood":
        return list(cards(yt.get_mood_playlists(key)))
    raise ValueError


def query(yt, request, *, personal=False):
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
        return list(search_results(yt.search(request["query"], limit=100)))
    if kind == "refill":
        if not valid_refill(request):
            raise ValueError
        # Share the bounded session and stop on transport or rate-limit errors.
        unique = dict.fromkeys(request["seeds"])
        stations = []
        for key in unique:
            # In the pinned client the limit is a minimum. Use the first batch
            # per seed for a mix, avoiding extra continuation requests.
            result = yt.get_watch_playlist(videoId=key, radio=True,
                                           limit=1 if len(unique) > 1 else 25)
            stations.append((result.get("tracks") or [])[:25])
        if personal:
            # Keep each station's ranking, starting with the most recent seed.
            from itertools import chain, zip_longest
            return list(songs(chain.from_iterable(zip_longest(*stations))))
        pool = [track for station in stations for track in station]
        if len(unique) > 1:
            import random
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
            if valid_folder("playlist", playlist) and playlist.startswith("RD"):
                picks = folder(yt, "playlist", playlist)
                break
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
        header = json.loads(sys.stdin.buffer.readline(65536))
        rows = execute(header["request"], header["channel"], sys.stdin.buffer.read(16385))
        print(json.dumps(rows, ensure_ascii=False))
    except WrongChannel:
        sys.exit(4)
    except InvalidSession:
        sys.exit(5)
    except ImportError:
        sys.exit(2)
    except Exception:
        sys.exit(3)
