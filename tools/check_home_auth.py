"""Offline Browse transport and account isolation tests. Synthetic inputs only."""
import io
import json
import runpy
import sys
from importlib.metadata import version
from pathlib import Path
from unittest.mock import patch
from urllib.parse import urlsplit

HELPER = Path(__file__).resolve().parents[1] / "src/youtube/catalog.py"


def through_pipe(request, channel=None, data=b"", expected_exit=0):
    header = json.dumps({"request": request, "channel": channel}).encode()
    stream = io.TextIOWrapper(io.BytesIO(header + b"\n" + data))
    output = io.StringIO()
    with patch.object(sys, "stdin", stream), patch.object(sys, "stdout", output):
        try:
            runpy.run_path(str(HELPER), run_name="__main__")
        except SystemExit as error:
            assert error.code == expected_exit and not output.getvalue()
            return
    assert not expected_exit and "offline-test" not in output.getvalue()
    return json.loads(output.getvalue())


def block_network(event, args):
    if event.startswith("socket."):
        raise AssertionError("Unexpected socket operation")


def check_english(request):
    assert request.headers["Accept-Language"] == "en"
    if request.method == "POST":
        assert json.loads(request.body)["context"]["client"]["hl"] == "en"


def main():
    if not __debug__ or len(sys.argv) != 1 or version("ytmusicapi") != "1.12.4":
        raise SystemExit("Use the pinned catalog interpreter with -I -B and no arguments.")
    sys.addaudithook(block_network)
    import requests
    from ytmusicapi import YTMusic

    catalog = runpy.run_path(str(HELPER))
    fixture = "Bearer offline-fixture"
    mix = "RDAMVM00000000000"
    card = {"title": {"runs": [{"text": "Test mix"}]},
            "navigationEndpoint": {"watchPlaylistEndpoint": {"playlistId": mix}}}
    header = {"title": {"runs": [{"text": "Listen again"}]}}
    shelf = {"header": {"musicCarouselShelfBasicHeaderRenderer": header},
             "contents": [{"musicTwoRowItemRenderer": card}]}
    content = {"sectionListRenderer": {"contents": [{"musicCarouselShelfRenderer": shelf}]}}
    home = {"contents": {"singleColumnBrowseResultsRenderer": {
        "tabs": [{"tabRenderer": {"content": content}}]}}}
    calls = []
    standalone = True

    def respond(adapter, request, **kwargs):
        if not standalone:
            check_english(request)
        url = urlsplit(request.url)
        assert (url.scheme, url.netloc) == ("https", "music.youtube.com")
        assert not kwargs["proxies"]
        auth = request.headers.get("Authorization")
        assert auth in (None, fixture)
        calls.append((request.method, url.path, auth is not None))
        response = requests.Response()
        response.status_code = 200
        if url.path == "/":
            response._content = b'ytcfg.set({"VISITOR_DATA":"dummy"});'
        elif url.path == "/youtubei/v1/browse":
            assert json.loads(request.body)["browseId"] == "FEmusic_home"
            response._content = json.dumps(home).encode()
        elif url.path == "/youtubei/v1/next":
            assert json.loads(request.body)["playlistId"] == mix
            raise MixRequested
        else:
            raise AssertionError("Unexpected request")
        response._content_consumed = True
        return response

    class MixRequested(Exception):
        """Stop at the prepared request. No assumptions about the mix response."""

    with patch.object(requests.adapters.HTTPAdapter, "send", respond), requests.Session() as session:
        session.trust_env = False
        custom = YTMusic(auth={"Authorization": fixture}, requests_session=session)
        assert custom.auth_type.name == "OAUTH_CUSTOM_FULL"
        custom_rows = custom.get_home(limit=18)
        standalone = False
        assert calls == [("GET", "/", False), ("POST", "/youtubei/v1/browse", True)]
        calls.clear()
        public = catalog["client"]()
        assert public.get_home(limit=18) == custom_rows
        assert calls == [("GET", "/", False), ("POST", "/youtubei/v1/browse", False)]
        calls.clear()
        rows = through_pipe({"kind": "sections", "group": "home"})
        assert calls == [("GET", "/", False), ("POST", "/youtubei/v1/browse", False)]
        assert rows == [{"title": "Listen again", "cards": [
            {"folder": "playlist", "key": mix, "title": "Test mix"}]}]
        calls.clear()
        try:
            catalog["folder"](catalog["client"](), "playlist", rows[0]["cards"][0]["key"])
        except MixRequested:
            assert calls == [("GET", "/", False), ("POST", "/youtubei/v1/next", False)]
        else:
            raise AssertionError("Expected a separate mix lookup")
    print("Public Home and mixes stayed anonymous. Standalone bearer check passed.")
    check_personal(catalog, home, rows, mix)


def check_personal(catalog, home, rows, mix):
    import requests

    from ytmusicapi.helpers import initialize_headers

    owner = "UC" + "A" * 22
    config = {"Cookie": "__Secure-3PAPISID=offline-test", "Authorization": "SAPISIDHASH dummy",
              "Accept-Language": "sv-SE,sv;q=0.9",
              "Origin": "https://music.youtube.com", "X-Goog-Visitor-Id": "test",
              "Host": "invalid.example", "Proxy-Authorization": "never sent"}
    data = json.dumps(config).encode()
    channel = {"browseId": owner, "browseEndpointContextSupportedConfigs": {
        "browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_USER_CHANNEL"}}}
    item = {"compactLinkRenderer": {"icon": {"iconType": "ACCOUNT_BOX"},
                                   "navigationEndpoint": {"browseEndpoint": channel}}}
    items = [item]
    menu = {"header": {"activeAccountHeaderRenderer": {}},
            "sections": [{"multiPageMenuSectionRenderer": {"items": items}}]}
    account = {"actions": [{"openPopupAction": {"popup": {"multiPageMenuRenderer": menu}}}]}
    entry = {"videoId": "aZ03x-_9876", "title": {"runs": [{"text": "Test song"}]},
             "menu": {"menuRenderer": {"items": []}},
             "longBylineText": {"runs": [{"text": "Band"}]}}
    panel = {"contents": [{"playlistPanelVideoRenderer": entry}]}
    queue = {"musicQueueRenderer": {"content": {"playlistPanelRenderer": panel}}}
    tabs = {"tabs": [{"tabRenderer": {"content": queue}}]}
    tabbed = {"tabbedRenderer": {"watchNextTabbedResultsRenderer": tabs}}
    songs = {"contents": {"singleColumnMusicWatchNextResultsRenderer": tabbed}}
    replies = {"account/account_menu": account, "browse": home, "next": songs, "search": {}}
    calls = []
    stop_after_check = False

    class Prepared(Exception):
        """Stop when the signed-in lookup reaches the transport."""

    def respond(adapter, request, **kwargs):
        check_english(request)
        url = urlsplit(request.url)
        assert url.scheme == "https" and url.netloc == "music.youtube.com"
        assert not kwargs["proxies"] and kwargs["verify"]
        assert "Host" not in request.headers and "Proxy-Authorization" not in request.headers
        if request.method == "GET":
            assert url.path == "/"
            calls.append("visitor")
            response = requests.Response()
            response.status_code = 200
            response._content = b'ytcfg.set({"VISITOR_DATA":"dummy"});'
            response._content_consumed = True
            return response
        assert request.headers["Cookie"] == config["Cookie"]
        assert request.headers["Authorization"].startswith("SAPISIDHASH ")
        assert request.method == "POST"
        route = url.path.removeprefix("/youtubei/v1/")
        calls.append(route)
        if stop_after_check and route != "account/account_menu":
            raise Prepared
        body = json.loads(request.body)
        if route == "next":
            assert body.get("videoId") in ("00000000000", "11111111111") or body.get("playlistId") == mix
        if route == "search":
            assert body["query"] == "Test song"
        response = requests.Response()
        response.status_code = 200
        response._content = json.dumps(replies[route]).encode()
        response._content_consumed = True
        return response

    execute = catalog["execute"]
    request = {"kind": "sections", "group": "home"}
    playlist = {"kind": "folder", "folder": "playlist", "key": mix}

    def denied(query, expected, raw, error):
        try:
            execute(query, expected, raw)
        except catalog[error]:
            return
        raise AssertionError("Unexpected session access")

    with patch.object(requests.adapters.HTTPAdapter, "send", respond):
        for invalid in [b"", b"{}", b"null", b"x" * 16385,
                        json.dumps(dict(config, Origin="https://invalid.example")).encode(),
                        json.dumps(dict(config, Authorization="Bearer fixture")).encode()]:
            denied(request, owner, invalid, "InvalidSession")
        for other in [dict(request, group="unexpected"), dict(request, extra=True),
                      {"kind": "search"}, {"kind": "search", "query": " "},
                      {"kind": "picks", "seed": "bad"}, {"kind": "radio"},
                      {"kind": "refill"}, {"kind": "refill", "seeds": []},
                      {"kind": "refill", "seeds": ["00000000000"] * 6},
                      {"kind": "refill", "seeds": ["00000000000", "bad"]},
                      {"kind": "refill", "seeds": ["00000000000"], "extra": True},
                      {"kind": "lyrics", "seed": "00000000000"},
                      dict(playlist, folder="artist"), dict(playlist, key="../outside")]:
            denied(other, owner, data, "InvalidSession")
        through_pipe({"kind": "liked"}, None, expected_exit=5)
        through_pipe(request, None, data, expected_exit=5)
        assert not calls
        through_pipe(request, "UC" + "B" * 22, data, expected_exit=4)
        items.append(item)
        denied(playlist, owner, data, "WrongChannel")
        items.clear()
        denied(request, owner, data, "WrongChannel")
        items.append(item)
        assert calls == ["account/account_menu"] * 3
        calls.clear()
        assert through_pipe(request, owner, data) == rows
        tracks = through_pipe(playlist, owner, data)
        assert len(tracks) == 1 and tracks[0]["title"] == "Test song"
        assert calls == ["account/account_menu", "browse", "account/account_menu", "next"]
        calls.clear()
        # The default client headers can lack a visitor ID.
        defaults = dict(initialize_headers(), cookie=config["Cookie"],
                        authorization=config["Authorization"])
        assert through_pipe(request, owner, json.dumps(defaults).encode()) == rows
        assert calls == ["visitor", "account/account_menu", "browse"], calls
        calls.clear()
        assert through_pipe({"kind": "picks"}, owner, data) == tracks
        assert calls == ["account/account_menu", "browse", "next"]
        for kind in ("radio", "picks"):
            calls.clear()
            assert through_pipe({"kind": kind, "seed": "00000000000"}, owner, data) == tracks
            assert calls == ["account/account_menu", "next"]
        calls.clear()
        refill = {"kind": "refill", "seeds": ["00000000000", "11111111111", "00000000000"]}
        assert through_pipe(refill, owner, data) == tracks
        assert calls == ["account/account_menu", "next", "next"]
        for lookup in [refill, {"kind": "picks", "seed": "00000000000"}]:
            calls.clear()
            through_pipe(lookup, "UC" + "B" * 22, data, expected_exit=4)
            assert calls == ["account/account_menu"]
            calls.clear()
            replies["next"] = dict(songs, responseContext={"mainAppWebResponseContext": {"loggedOut": True}})
            through_pipe(lookup, owner, data, expected_exit=4)
            assert calls == ["account/account_menu", "next"]
            replies["next"] = songs
        calls.clear()
        search = {"kind": "search", "query": "Test song"}
        assert through_pipe(search, owner, data) == []
        assert calls == ["account/account_menu", "search"]
        stop_after_check = True
        for lookup in [{"kind": "liked"}, dict(request, group="explore"), dict(request, group="charts"),
                       {"kind": "discovery"}, dict(playlist, key="PL0123456789"),
                       dict(playlist, folder="artist", key=owner),
                       dict(playlist, folder="album", key="MPRE01234567"),
                       dict(playlist, folder="mood", key="mood")]:
            calls.clear()
            try:
                execute(lookup, owner, data)
            except Prepared:
                assert calls == ["account/account_menu", "browse"], calls
            else:
                raise AssertionError("Expected a signed-in Browse request")
        stop_after_check = False
        calls.clear()
        denied(search, "UC" + "B" * 22, data, "WrongChannel")
        assert calls == ["account/account_menu"]
        replies["browse"] = dict(home, responseContext={"mainAppWebResponseContext": {"loggedOut": True}})
        denied(request, owner, data, "WrongChannel")
    print("Signed-in Browse sections, folders, mixes, search, picks, Related, radio, refill, discovery and Liked Songs passed. Rejected invalid sessions, unrelated reads and wrong channels.")


if __name__ == "__main__":
    main()
