"""Offline catalog checks. Run under the optional venv to also test the real client."""
import json
from pathlib import Path
import runpy
from unittest.mock import patch
from urllib.parse import urlsplit


catalog = runpy.run_path(str(Path(__file__).resolve().parents[1] / "src/youtube/catalog.py"))
query = catalog["query"]
song = dict(videoId="aZ03x-_9876", title="海 (Live)", artists=[{"name": "Band"}],
            album={"name": "Tour"}, videoType="MUSIC_VIDEO_TYPE_ATV")
other = dict(song, videoId="bZ03x-_9876", title="Next", album="Tour", length="3:41")
video = dict(song, videoId="cZ03x-_9876", videoType="MUSIC_VIDEO_TYPE_OMV")


class Music:
    home = [song]
    trending = [song]

    def search(self, text, *, limit):
        assert (text, limit) == ("海", 100)
        return [None, song, video, dict(video, videoType=None, views="300K"),
                dict(song, videoId="bad"), dict(other, isAvailable=False),
                dict(other, resultType="podcast"), song]

    def get_watch_playlist(self, *, videoId, radio, limit):
        assert videoId == song["videoId"] and limit == (50 if radio else 25)
        return {"tracks": [song, dict(video, counterpart=other)]}

    def get_liked_songs(self, *, limit):
        assert limit == 100
        return {"tracks": [song, video, song, other]}

    def get_home(self, *, limit):
        assert limit == 6
        return [{"contents": self.home}]

    def get_playlist(self, playlist, *, limit):
        assert playlist == "PL0123456789" and limit == 50
        return {"tracks": [other]}

    def get_explore(self):
        return {"trending": {"items": self.trending}, "new_releases": [{"browseId": "MPRE1234"}]}

    def get_album(self, key):
        assert key == "MPRE1234"
        return {"tracks": [other]}


def fixtures():
    class Lyrics:
        key = "MPLYdemo"

        def get_watch_playlist(self, *, videoId, limit):
            assert videoId == song["videoId"] and limit == 1
            return {"lyrics": self.key}

        def get_lyrics(self, key, *, timestamps):
            assert key == self.key
            if not timestamps:
                return {"hasTimestamps": False, "lyrics": "One\n海"}

    lyrics = Lyrics()
    request = dict(kind="lyrics", seed=song["videoId"])
    assert query(lyrics, request) == [[None, "One"], [None, "海"]]
    lyrics.key = None
    assert query(lyrics, request) == []
    try:
        query(lyrics, dict(kind="lyrics", seed="bad"))
    except ValueError:
        pass
    else:
        raise AssertionError("invalid song ID accepted")

    assert catalog["duration"]({"length": "1:03:02"}) == 3782
    assert catalog["duration"]({"length": "0:60"}) is None
    assert catalog["duration"]({"duration_seconds": 93}) == 93
    music = Music()
    a = dict(id=song["videoId"], title="海 (Live)", artist="Band", album="Tour", duration=None)
    b = dict(a, id=other["videoId"], title="Next", duration=221)
    execute = catalog["execute"]
    with patch.dict(execute.__globals__, client=lambda **kwargs: music,
                    browser_session=lambda _: {}, verify_channel=lambda yt, channel: None):
        assert execute({"kind": "liked"}, "UC" + "A" * 22, b"fixture") == [a, b]
        for request, channel in [({"kind": "liked"}, None),
                                 ({"kind": "liked", "key": "other"}, "UC" + "A" * 22)]:
            try:
                execute(request, channel, b"")
            except catalog["InvalidSession"]:
                continue
            raise AssertionError("unscoped Liked Songs accepted")
    assert query(music, dict(kind="search", query="海")) == [a]
    album = dict(resultType="album", title="Tour", browseId="MPRE1234", playlistId="OLAK12345678",
                 artists=[{"name": "Band"}], year="1995")
    artist = dict(resultType="artist", artist="Band", browseId="UC" + "A" * 22)
    playlist = dict(resultType="playlist", title="Mix", browseId="VLPL0123456789")
    top = dict(resultType="artist", artists=[{"id": artist["browseId"], "name": "Band"}])
    mixed = [top, dict(song, resultType="song"), album, playlist, song, artist,
             dict(playlist, playlistId="PL0123456789"), dict(artist, resultType="profile", title="Fan"),
             dict(album, browseId="bad"), dict(video, resultType="video"), dict(other, resultType="episode")]
    assert list(catalog["search_results"](mixed)) == [
        dict(folder="artist", key=artist["browseId"], title="Band"), a,
        dict(folder="album", key="MPRE1234", title="Tour", detail="Band · 1995"),
        dict(folder="playlist", key="PL0123456789", title="Mix")]
    assert list(catalog["search_results"]([artist])) == [dict(folder="artist", key=artist["browseId"], title="Band")]
    assert len(list(catalog["search_results"](dict(song, videoId=f"{i:011d}") for i in range(120)))) == 100
    assert query(music, dict(kind="picks", seed=a["id"])) == [b]
    assert query(music, dict(kind="radio", seed=a["id"])) == [a, b]
    assert query(music, dict(kind="picks")) == [a]

    class Station:
        def __init__(self):
            self.seeds = []

        def get_watch_playlist(self, *, videoId, radio, limit):
            assert radio and limit == 1
            self.seeds.append(videoId)
            return {"tracks": [song, video, other, song]}

    station = Station()
    mix = query(station, dict(kind="refill", seeds=[a["id"], b["id"], a["id"]]))
    assert station.seeds == [a["id"], b["id"]]
    assert len(mix) == 2 and {item["id"] for item in mix} == {a["id"], b["id"]}
    class RankedStation:
        def get_watch_playlist(self, *, videoId, radio, limit):
            assert radio and limit == 1
            if videoId == a["id"]:
                return {"tracks": [song, dict(song, videoId="00000000000"), other]}
            return {"tracks": [other, dict(song, videoId="11111111111"), dict(song, videoId="22222222222")]}

    with patch.dict(execute.__globals__, client=lambda **kwargs: RankedStation(),
                    browser_session=lambda _: {}, verify_channel=lambda yt, channel: None):
        ranked = execute(dict(kind="refill", seeds=[a["id"], b["id"]]), "UC" + "A" * 22, b"fixture")
        assert [item["id"] for item in ranked] == [a["id"], b["id"], "00000000000", "11111111111", "22222222222"]
    music.home = [video, {"playlistId": "PL0123456789"}]
    assert query(music, dict(kind="picks")) == [b]
    music.home = [{"browseId": "MPRE1234"}]
    assert query(music, dict(kind="picks")) == [b]
    assert query(music, dict(kind="discovery")) == [a]
    music.trending = [video]
    assert query(music, dict(kind="discovery")) == [b]
    many = (dict(song, videoId=f"{i:011d}") for i in range(120))
    assert len(list(catalog["songs"](many))) == 100
    class Browse(Music):
        def get_home(self, *, limit):
            assert limit == 18
            return [None, {"title": "Videos", "contents": [video]},
                    {"title": "Today's music", "contents": [song, song, video, None,
                     {"title": "New", "browseId": "MPRE1234"}]}]

        def get_charts(self):
            return {"artists": [{"title": "Band", "browseId": "UC" + "A" * 22}],
                    "videos": [video]}

    browse = Browse()
    home = query(browse, dict(kind="sections", group="home"))
    assert home == [{"title": "Today's music", "cards": [
        a, {"folder": "album", "key": "MPRE1234", "title": "New"}]}]
    assert query(browse, dict(kind="folder", folder="album", key="MPRE1234")) == [b]
    assert query(browse, dict(kind="sections", group="charts"))[0]["cards"][0]["folder"] == "artist"
    assert query(browse, dict(kind="sections", group="explore")) == [{"title": "Trending", "cards": [a]}]
    for bad in [dict(kind="sections", group="unknown"),
                dict(kind="folder", folder="album", key="https://example.org")]:
        try:
            query(browse, bad)
        except ValueError:
            continue
        raise AssertionError("invalid browse request accepted")
    print("Catalog fixtures passed. Search, picks, radio, discovery and music filtering verified.")


def client_check():
    try:
        import requests
        import ytmusicapi  # noqa: F401
    except ImportError:
        print("Optional client absent. Run in the catalog environment for transport checks.")
        return

    calls = []

    # Exercise the pinned parser too. An artist at the top uses a linked
    # title run, while collection rows have their own navigation endpoints.
    def endpoint(key):
        return {"browseEndpoint": {"browseId": key}}

    def collection(key, title, byline):
        def column(text):
            return {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": text}]}}}
        return {"musicResponsiveListItemRenderer": {
            "navigationEndpoint": endpoint(key), "flexColumns": [column(title), column(byline)]}}

    artist = "UC" + "A" * 22
    top = {"musicCardShelfRenderer": {
        "title": {"runs": [{"text": "Band", "navigationEndpoint": endpoint(artist)}]},
        "subtitle": {"runs": [{"text": "Artist"}]}}}
    shelf = {"musicShelfRenderer": {"contents": [
        collection("MPRE1234", "Tour", "Band"), collection("VLPL0123456789", "Mix", "8 songs")]}}
    search_response = {"contents": {"sectionListRenderer": {"contents": [top, shelf]}}}

    def respond(adapter, request, **kwargs):
        url = urlsplit(request.url)
        assert url.netloc == "music.youtube.com" and url.scheme == "https"
        assert not kwargs["proxies"] and kwargs["verify"] and kwargs["stream"]
        assert kwargs["timeout"] == (3, 6)
        assert "Authorization" not in request.headers
        assert request.headers["Accept-Encoding"] == "identity"
        calls.append((request.method, url.path))
        response = requests.Response()
        response.status_code = 200
        if url.path == "/youtubei/v1/next":
            body = json.loads(request.body)
            assert body["videoId"] in (song["videoId"], other["videoId"])
            assert body["isAudioOnly"]
            if "params" in body:
                assert body["params"] == "wAEB"
            entry = dict(videoId=other["videoId"], title={"runs": [{"text": "Next"}]},
                         menu={"menuRenderer": {"items": []}},
                         longBylineText={"runs": [{"text": "Band"}]})
            panel = {"contents": [{"playlistPanelVideoRenderer": entry}],
                     "continuations": [{"nextRadioContinuationData": {"continuation": "unused"}}]}
            queue = {"musicQueueRenderer": {"content": {"playlistPanelRenderer": panel}}}
            tabs = {"tabs": [{"tabRenderer": {"content": queue}}]}
            lyrics = {"browseId": "MPLYdemo", "browseEndpointContextSupportedConfigs": {
                "browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_TRACK_LYRICS"}}}
            tabs["tabs"].append({"tabRenderer": {"endpoint": {"browseEndpoint": lyrics}}})
            tabbed = {"tabbedRenderer": {"watchNextTabbedResultsRenderer": tabs}}
            response._content = json.dumps({"contents": {
                "singleColumnMusicWatchNextResultsRenderer": tabbed}}).encode()
        elif url.path == "/youtubei/v1/browse":
            assert json.loads(request.body)["browseId"] == "MPLYdemo"
            line = {"lyricLine": "Test", "cueRange": {"startTimeMilliseconds": "2250",
                    "endTimeMilliseconds": "3212", "metadata": {"id": "1"}}}
            node = {"timedLyricsData": [line]}
            for name in reversed("contents elementRenderer newElement type componentType model timedLyricsModel lyricsData".split()):
                node = {name: node}
            response._content = json.dumps(node).encode()
        elif request.method == "POST":
            body = json.loads(request.body)
            assert body["query"] == "海" and "params" not in body
            response._content = json.dumps(search_response).encode()
        else:
            response._content = b'ytcfg.set({"VISITOR_DATA":"dummy"});'
        response._content_consumed = True
        return response

    with patch.object(requests.adapters.HTTPAdapter, "send", respond):
        yt = catalog["client"]()
        assert query(yt, dict(kind="search", query="海")) == [
            dict(folder="artist", key=artist, title="Band"),
            dict(folder="album", key="MPRE1234", title="Tour", detail="Band"),
            dict(folder="playlist", key="PL0123456789", title="Mix")]
        assert calls == [("GET", "/"), ("POST", "/youtubei/v1/search")]
        mix = query(yt, dict(kind="refill", seeds=[song["videoId"], other["videoId"]]))
        assert len(mix) == 1 and mix[0]["title"] == "Next"
        assert calls[2:] == [("POST", "/youtubei/v1/next")] * 2
        assert query(yt, dict(kind="lyrics", seed=song["videoId"])) == [[2, "Test"]]
        for url in ["https://example.org/", "http://music.youtube.com/",
                    "https://music.youtube.com/youtubei/v1/player"]:
            try:
                yt._session.get(url)
            except ValueError:
                continue
            raise AssertionError("unexpected route allowed")
    print("Client transport passed with simulated HTTP responses. No service contacted.")


if __name__ == "__main__":
    fixtures()
    client_check()
