//! Short-lived grants. The read-only session never exposes playback capabilities.
pub mod catalog;
pub mod connect;
pub mod stream;
use super::{Error, Result, oauth::Grant};
use reqwest::{Client, RequestBuilder, StatusCode, header::CONTENT_TYPE};
use serde::Deserialize;
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::time::{Instant, timeout};
use url::form_urlencoded::Serializer;
use zeroize::Zeroizing;

pub const SCOPE: &str = "playlist-read-private user-read-playback-state";
const INACTIVE: &str = "No active device";
const NETWORK: Error = Error("Could not reach Spotify securely. Check the connection.");
const BAD: Error = Error("Unexpected Spotify response. Session closed.");
const AUTH: Error = Error("Authorization failed. Check the Client ID and sign in again.");
const LIMITED: Error = Error("Spotify rate limit reached. Try again later.");
pub const EXPIRED: Error = Error("Session expired. Run the check again to reconnect.");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Check {
    Playlists,
    Search,
    Playback,
}
pub struct Session {
    token: Zeroizing<String>,
    expires: Instant,
    api: Option<Endpoint>,
}

#[derive(Deserialize)]
struct Identity {
    id: String,
}
#[derive(Deserialize)]
struct Page<T> {
    items: Vec<T>,
}
impl<T> Page<T> {
    fn first(self) -> Result<Option<T>> {
        if self.items.len() > 1 {
            return Err(BAD);
        }
        Ok(self.items.into_iter().next())
    }
}
#[derive(Deserialize)]
struct Entry {
    #[serde(alias = "track", deserialize_with = "Deserialize::deserialize")]
    item: Option<IdentityOrLocal>,
}
#[derive(Deserialize)]
struct IdentityOrLocal {
    id: Option<String>,
}
#[derive(Deserialize)]
struct SearchResult {
    tracks: Page<Identity>,
}
#[derive(Deserialize)]
struct Device {
    is_active: bool,
    is_restricted: bool,
    is_private_session: bool,
}
#[derive(Deserialize)]
struct Player {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    device: Option<Device>,
    is_playing: bool,
}

fn parse<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T> {
    serde_json::from_slice(data).map_err(|_| BAD)
}

fn valid_id(id: &str) -> bool {
    id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn playlist(data: &[u8]) -> Result<Option<String>> {
    let Some(list) = parse::<Page<Identity>>(data)?.first()? else {
        return Ok(None);
    };
    if !valid_id(&list.id) {
        return Err(BAD);
    }
    Ok(Some(list.id))
}

fn entry(data: &[u8]) -> Result<&'static str> {
    let Some(row) = parse::<Page<Entry>>(data)?.first()? else {
        return Ok("Read OK, first list empty");
    };
    match row.item.and_then(|item| item.id) {
        None => Ok("Read OK, first item unavailable"),
        Some(id) if valid_id(&id) => Ok("List and first item read OK"),
        Some(_) => Err(BAD),
    }
}
fn search(data: &[u8]) -> Result<&'static str> {
    match parse::<SearchResult>(data)?.tracks.first()? {
        None => Ok("Read OK, no matches"),
        Some(t) if valid_id(&t.id) => Ok("Track match found"),
        Some(_) => Err(BAD),
    }
}

fn playback(data: &[u8]) -> Result<&'static str> {
    let p = parse::<Player>(data)?;
    Ok(match p.device {
        Some(d) if d.is_private_session => "Private session",
        Some(d) if d.is_restricted => "Restricted device",
        Some(d) if d.is_active => {
            if p.is_playing {
                "Playing"
            } else {
                "Paused"
            }
        }
        _ => INACTIVE,
    })
}

enum Request<'a> {
    Exchange(&'a str, &'a Grant),
    Read(Check, &'a str),
    Entry(&'a str, &'a str),
    Catalog(&'a str, &'a str),
    Control(connect::Control<'a>, &'a str, &'a str),
}

enum Reply {
    Data(Zeroizing<Vec<u8>>),
    Notice(&'static str),
}

impl Request<'_> {
    fn host(&self) -> &'static str {
        match self {
            Self::Exchange(..) => "accounts.spotify.com",
            _ => "api.spotify.com",
        }
    }
    fn build(&self, client: &Client) -> Result<RequestBuilder> {
        let host = self.host();
        let (path, token) = match self {
            Self::Exchange(client_id, grant) => {
                let body = Serializer::new(String::new())
                    .extend_pairs([
                        ("grant_type", "authorization_code"),
                        ("code", grant.code.as_str()),
                        ("redirect_uri", grant.redirect.as_str()),
                        ("client_id", *client_id),
                        ("code_verifier", grant.verifier.as_str()),
                    ])
                    .finish();
                return Ok(client
                    .post(format!("https://{host}/api/token"))
                    .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(body));
            }
            Self::Read(check, token) => (
                match check {
                    Check::Playlists => "me/playlists?limit=1",
                    Check::Search => "search?q=piano&type=track&limit=1",
                    Check::Playback => "me/player",
                }
                .to_owned(),
                token,
            ),
            Self::Entry(id, token) if valid_id(id) => {
                (format!("playlists/{id}/items?limit=1"), token)
            }
            Self::Entry(..) => return Err(BAD),
            Self::Control(action, device, token) => return action.build(client, device, token),
            Self::Catalog(path, token) => (path.to_string(), token),
        };
        Ok(client
            .get(format!("https://{host}/v1/{path}"))
            .bearer_auth(token))
    }

    fn status(&self, status: StatusCode) -> Result<Option<&'static str>> {
        use StatusCode as S;
        match (self, status) {
            (Self::Control(..), S::NO_CONTENT) => Ok(None),
            (Self::Control(..), S::NOT_FOUND) => Err(connect::UNAVAILABLE),
            (_, S::OK) => Ok(None),
            (_, S::TOO_MANY_REQUESTS) => Err(LIMITED),
            (_, S::UNAUTHORIZED) | (Self::Exchange(..), S::BAD_REQUEST | S::FORBIDDEN) => Err(AUTH),
            (Self::Read(Check::Playback, _), S::NO_CONTENT) => Ok(Some(INACTIVE)),
            (Self::Entry(..), S::NOT_FOUND | S::FORBIDDEN) => {
                Ok(Some("List OK, first entry inaccessible"))
            }
            (_, S::FORBIDDEN) => Ok(Some("Access denied for this account")),
            (_, s) if s.is_server_error() => Err(NETWORK),
            _ => Err(BAD),
        }
    }

    async fn send(&self, cache: &mut Option<Endpoint>) -> Result<Reply> {
        timeout(Duration::from_secs(12), self.fetch(cache))
            .await
            .map_err(|_| NETWORK)?
    }

    async fn fetch(&self, cache: &mut Option<Endpoint>) -> Result<Reply> {
        let host = self.host();
        let endpoint = match cache {
            Some(current)
                if current.host == host && current.created.elapsed() < Duration::from_secs(60) =>
            {
                current
            }
            _ => cache.insert(Endpoint::new(host).await?),
        };
        let mut response = self
            .build(&endpoint.client)?
            .send()
            .await
            .map_err(|_| NETWORK)?;
        if !response
            .remote_addr()
            .is_some_and(|peer| endpoint.peers.contains(&peer))
        {
            return Err(NETWORK);
        }
        if let Some(notice) = self.status(response.status())? {
            return Ok(Reply::Notice(notice));
        }
        let limit = if matches!(self, Self::Exchange(..)) {
            16 * 1024
        } else {
            256 * 1024
        };
        let mut data = Zeroizing::new(Vec::new());
        while let Some(bytes) = response.chunk().await.map_err(|_| NETWORK)? {
            append(&mut data, &bytes, limit)?;
        }
        Ok(Reply::Data(data))
    }
}

// Short-lived connection pool restricted to one validated DNS set and grant.
struct Endpoint {
    host: &'static str,
    peers: Vec<SocketAddr>,
    client: Client,
    created: Instant,
}
impl Endpoint {
    async fn new(host: &'static str) -> Result<Self> {
        let peers: Vec<_> = tokio::net::lookup_host((host, 443))
            .await
            .map_err(|_| NETWORK)?
            .take(65)
            .collect();
        if peers.is_empty()
            || peers.len() > 64
            || peers.iter().any(|a| !public(a.ip()) || a.port() != 443)
        {
            return Err(NETWORK);
        }
        let client = https()?
            .resolve_to_addrs(host, &peers)
            .build()
            .map_err(|_| NETWORK)?;
        Ok(Self {
            host,
            peers,
            client,
            created: Instant::now(),
        })
    }
}

fn append(data: &mut Vec<u8>, bytes: &[u8], limit: usize) -> Result<()> {
    if data.len().saturating_add(bytes.len()) > limit {
        return Err(BAD);
    }
    data.extend_from_slice(bytes);
    Ok(())
}

impl Session {
    pub fn expires(&self) -> Instant {
        self.expires
    }

    pub async fn exchange(id: &str, grant: Grant) -> Result<Self> {
        let start = Instant::now();
        let Reply::Data(data) = Request::Exchange(id, &grant).send(&mut None).await? else {
            return Err(AUTH);
        };
        Self::accept(&data, start)
    }

    fn accept(data: &[u8], start: Instant) -> Result<Self> {
        Self::accept_scopes(data, start, SCOPE)
    }
    fn accept_scopes(data: &[u8], start: Instant, expected: &str) -> Result<Self> {
        #[derive(Deserialize)]
        struct Accepted {
            token_type: String,
            access_token: String,
            scope: String,
            expires_in: u64,
        }
        let grant: Accepted = parse(data)?;
        let token = Zeroizing::new(grant.access_token);
        let mut scopes: Vec<_> = grant.scope.split_ascii_whitespace().collect();
        scopes.sort_unstable();
        if !scopes.into_iter().eq(expected.split_ascii_whitespace()) {
            return Err(Error(
                "Unexpected access granted. Remove the app in Spotify settings.",
            ));
        }
        if !grant.token_type.eq_ignore_ascii_case("bearer")
            || token.is_empty()
            || token.len() > 4096
            || !token.bytes().all(|b| b.is_ascii_graphic())
            || grant.expires_in == 0
        {
            return Err(AUTH);
        }
        let expires = start + Duration::from_secs(grant.expires_in.min(600));
        if expires <= Instant::now() {
            return Err(EXPIRED);
        }
        Ok(Self {
            token,
            expires,
            api: None,
        })
    }

    pub async fn check(&mut self, check: Check) -> Result<&'static str> {
        if self.expires <= Instant::now() {
            return Err(EXPIRED);
        }
        let data = match Request::Read(check, &self.token)
            .send(&mut self.api)
            .await?
        {
            Reply::Notice(notice) => return Ok(notice),
            Reply::Data(bytes) => bytes,
        };
        match check {
            Check::Search => search(&data),
            Check::Playback => playback(&data),
            Check::Playlists => {
                let Some(id) = playlist(&data)? else {
                    return Ok("Read OK, no playlists");
                };
                match Request::Entry(&id, &self.token).send(&mut self.api).await? {
                    Reply::Data(bytes) => entry(&bytes),
                    Reply::Notice(notice) => Ok(notice),
                }
            }
        }
    }
}
fn public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_documentation()
                || v4.octets()[0] >= 224
                || matches!(
                    v4.octets(),
                    [0, ..]
                        | [100, 64..=127, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                        | [198, 18..=19, ..]
                ))
        }
        IpAddr::V6(v6) => {
            matches!(v6.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    v6.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..]
                )
        }
    }
}

fn https() -> Result<reqwest::ClientBuilder> {
    if rustls::crypto::CryptoProvider::get_default().is_none()
        && rustls::crypto::ring::default_provider()
            .install_default()
            .is_err()
        && rustls::crypto::CryptoProvider::get_default().is_none()
    {
        return Err(NETWORK);
    }
    Ok(Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(10)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: &str = "0123456789ABCDEFGHIJKL";

    #[tokio::test]
    async fn only_pkce_and_read_only_requests_are_built() {
        let client = https().unwrap().build().unwrap();
        let grant = Grant {
            code: Zeroizing::new("one+time".into()),
            redirect: "http://127.0.0.1:8000/callback".into(),
            verifier: Zeroizing::new("PRIVATE".into()),
        };
        let exchange = Request::Exchange("id", &grant)
            .build(&client)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(exchange.method(), "POST");
        assert_eq!(
            exchange.url().as_str(),
            "https://accounts.spotify.com/api/token"
        );
        assert!(!exchange.headers().contains_key("authorization"));
        assert_eq!(exchange.body().unwrap().as_bytes().unwrap(),b"grant_type=authorization_code&code=one%2Btime&redirect_uri=http%3A%2F%2F127.0.0.1%3A8000%2Fcallback&client_id=id&code_verifier=PRIVATE");
        for (request, path) in [
            (
                Request::Read(Check::Playlists, "PRIVATE"),
                "me/playlists?limit=1",
            ),
            (
                Request::Read(Check::Search, "PRIVATE"),
                "search?q=piano&type=track&limit=1",
            ),
            (Request::Read(Check::Playback, "PRIVATE"), "me/player"),
            (
                Request::Entry(ID, "PRIVATE"),
                "playlists/0123456789ABCDEFGHIJKL/items?limit=1",
            ),
        ] {
            let get = request.build(&client).unwrap().build().unwrap();
            assert_eq!(get.method(), "GET");
            assert_eq!(
                get.url().as_str(),
                format!("https://api.spotify.com/v1/{path}")
            );
            assert!(get.headers()["authorization"].is_sensitive());
            assert!(get.body().is_none());
        }
        assert!(Request::Entry("../me", "PRIVATE").build(&client).is_err());
    }

    #[tokio::test]
    async fn grants_are_short_lived_and_exactly_scoped() {
        let start = Instant::now();
        let mut grant = json!({"access_token":"PRIVATE","token_type":"Bearer","expires_in":3600,"scope":"user-read-playback-state playlist-read-private","refresh_token":"IGNORED"});
        let accept = |g: &serde_json::Value| Session::accept(g.to_string().as_bytes(), start);
        let mut ok = accept(&grant).unwrap();
        assert_eq!(ok.expires, start + Duration::from_secs(600));
        ok.expires = start;
        assert_eq!(ok.check(Check::Search).await, Err(EXPIRED));
        for scope in [
            "playlist-read-private",
            "playlist-read-private user-modify-playback-state",
            "playlist-read-private user-read-playback-state extra",
            "",
        ] {
            grant["scope"] = scope.into();
            assert!(accept(&grant).is_err())
        }
        grant["scope"] = SCOPE.into();
        grant["expires_in"] = 0.into();
        assert!(accept(&grant).is_err());
        grant["expires_in"] = 60.into();
        grant["access_token"] = "PRIVATE\n".into();
        assert!(accept(&grant).is_err());
        assert!(Session::accept(b"{}", start).is_err());
    }

    #[test]
    fn only_a_valid_playlist_id_can_drive_an_item_read() {
        let list = json!({"next":"https://bad.invalid","items":[{"name":"PRIVATE","id":ID}]});
        assert_eq!(
            playlist(list.to_string().as_bytes()).unwrap().as_deref(),
            Some(ID)
        );
        assert_eq!(playlist(br#"{"items":[]}"#), Ok(None));
        for data in [
            r#"{"items":[{"id":"../private"}]}"#,
            r#"{"items":[{},{}]}"#,
            r#"{"items":[null]}"#,
            r#"{}"#,
        ] {
            assert_eq!(playlist(data.as_bytes()), Err(BAD));
        }
        assert_eq!(
            entry(br#"{"items":[{"item":null}]}"#),
            Ok("Read OK, first item unavailable")
        );
        assert_eq!(entry(br#"{"items":[{}]}"#), Err(BAD));
        for field in ["track", "item"] {
            let data = json!({"items":[{(field):{"id":ID,"name":"PRIVATE"}}]});
            assert_eq!(
                entry(data.to_string().as_bytes()),
                Ok("List and first item read OK")
            );
        }
        let result = json!({"tracks":list});
        assert_eq!(
            search(result.to_string().as_bytes()),
            Ok("Track match found")
        );
        assert_eq!(
            search(br#"{"tracks":{"items":[]}}"#),
            Ok("Read OK, no matches")
        );
        assert_eq!(
            search(br#"{"tracks":{"items":[{"id":"\u001b[0m"}]}}"#),
            Err(BAD)
        );
    }

    #[test]
    fn private_and_restricted_devices_hide_transport_state() {
        let mut state = json!({"device":{"name":"PRIVATE","is_private_session":true,"is_restricted":true,"is_active":true},"is_playing":true});
        let read = |s: &serde_json::Value| playback(s.to_string().as_bytes()).unwrap();
        assert_eq!(read(&state), "Private session");
        state["device"]["is_private_session"] = false.into();
        assert_eq!(read(&state), "Restricted device");
        state["device"]["is_restricted"] = false.into();
        assert_eq!(read(&state), "Playing");
        state["is_playing"] = false.into();
        assert_eq!(read(&state), "Paused");
        state["device"]["is_active"] = false.into();
        assert_eq!(read(&state), "No active device");
        assert_eq!(playback(br#"{"is_playing":true}"#), Err(BAD));
    }

    #[test]
    fn no_redirects_retries_or_unbounded_bodies() {
        let player = Request::Read(Check::Playback, "secret");
        assert_eq!(player.status(StatusCode::UNAUTHORIZED), Err(AUTH));
        assert_eq!(player.status(StatusCode::TEMPORARY_REDIRECT), Err(BAD));
        assert_eq!(player.status(StatusCode::TOO_MANY_REQUESTS), Err(LIMITED));
        assert_eq!(
            player.status(StatusCode::NO_CONTENT),
            Ok(Some("No active device"))
        );
        assert_eq!(
            Request::Entry(ID, "secret").status(StatusCode::NOT_FOUND),
            Ok(Some("List OK, first entry inaccessible"))
        );
        let mut data = vec![0; 7];
        append(&mut data, b"x", 8).unwrap();
        assert_eq!(append(&mut data, b"x", 8), Err(BAD));
        assert_eq!(data.len(), 8);
        for addr in [
            "127.0.0.1",
            "::1",
            "::ffff:10.0.0.1",
            "169.254.169.254",
            "fe80::1",
        ] {
            assert!(!public(addr.parse().unwrap()));
        }
    }
}
