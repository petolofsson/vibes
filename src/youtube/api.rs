//! Closed set of operations. No URLs or credentials from the CLI, settings or metadata.
#[cfg(test)]
use super::SCOPE;
use super::{Desktop, Error, callback::Grant, external::TrackId, printable};
mod comments;
mod refresh;
use comments::Operation;
pub(super) use comments::Post;
pub(super) use refresh::Job;
use reqwest::{Client, RequestBuilder, StatusCode, header::CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::time::{Instant, sleep, timeout};
use url::form_urlencoded::Serializer;
use zeroize::Zeroizing;

const GOOGLE: &str = "oauth2.googleapis.com";
const YOUTUBE: &str = "youtube.googleapis.com";
pub(super) const PAGE_SIZE: usize = 50;

// Only an owned playlist response can supply an ID for an entry request.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub(super) struct PlaylistId(String);

impl TryFrom<String> for PlaylistId {
    type Error = &'static str;
    fn try_from(id: String) -> Result<Self, Self::Error> {
        if id.is_empty()
            || id.len() > 256
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err("invalid playlist");
        }
        Ok(Self(id))
    }
}

pub(super) fn valid_entry(id: &str) -> bool {
    printable(id, 256) && !id.contains(',')
}

#[derive(Clone, Default, PartialEq)]
pub(super) enum Source {
    #[default]
    Playlists,
    Entries(PlaylistId),
}

#[derive(Clone, Default)]
pub(super) struct Read<'a> {
    pub source: Source,
    pub page: Option<&'a str>,
}

enum Request<'a> {
    Exchange(&'a Desktop, &'a Grant),
    Renew(&'a Desktop, &'a str),
    Data(&'a str, &'a Read<'a>),
    Sync(&'a str, refresh::Operation<'a>),
    Comments(&'a str, Operation<'a>),
    DeleteEntry(&'a str, &'a str),
    Insert(&'a str, &'a PlaylistId, &'a TrackId),
    Revoke(&'a str),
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

fn form(data: &[(&str, &str)]) -> String {
    Serializer::new(String::new())
        .extend_pairs(data.iter().copied())
        .finish()
}

impl Request<'_> {
    fn host(&self) -> &'static str {
        match self {
            Self::Data(..)
            | Self::Sync(..)
            | Self::Comments(..)
            | Self::Insert(..)
            | Self::DeleteEntry(..) => YOUTUBE,
            Self::Exchange(..) | Self::Renew(..) | Self::Revoke(_) => GOOGLE,
        }
    }

    fn build(&self, client: &Client) -> RequestBuilder {
        let post = |path: &str, body| {
            client
                .post(format!("https://{GOOGLE}/{path}"))
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(body)
        };
        let request = match self {
            Self::Exchange(app, grant) => {
                let mut fields = vec![
                    ("client_id", app.client_id.as_str()),
                    ("grant_type", "authorization_code"),
                    ("code", grant.code.as_str()),
                    ("redirect_uri", grant.redirect.as_str()),
                    ("code_verifier", grant.verifier.as_str()),
                ];
                if let Some(secret) = &app.client_secret {
                    fields.push(("client_secret", secret));
                }
                post("token", form(&fields))
            }
            Self::Renew(app, token) => {
                let mut fields = vec![
                    ("client_id", app.client_id.as_str()),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", *token),
                ];
                if let Some(secret) = &app.client_secret {
                    fields.push(("client_secret", secret));
                }
                post("token", form(&fields))
            }
            Self::Data(token, read) => {
                let (resource, part, filter, fields) = match &read.source {
                    Source::Playlists => (
                        "playlists",
                        "id,snippet,contentDetails",
                        ("mine", "true"),
                        "prevPageToken,nextPageToken,items(id,etag,contentDetails(itemCount),snippet(title))",
                    ),
                    Source::Entries(id) => (
                        "playlistItems",
                        "id,snippet",
                        ("playlistId", id.0.as_str()),
                        "prevPageToken,nextPageToken,items(id,snippet(title,videoOwnerChannelTitle,description,resourceId(kind,videoId)))",
                    ),
                };
                let count = PAGE_SIZE.to_string();
                let mut query = vec![
                    ("part", part),
                    filter,
                    ("maxResults", count.as_str()),
                    ("fields", fields),
                ];
                if let Some(value) = read.page {
                    query.push(("pageToken", value));
                }
                client
                    .get(format!(
                        "https://{YOUTUBE}/youtube/v3/{resource}?{}",
                        form(&query)
                    ))
                    .bearer_auth(token)
            }
            Self::Sync(token, operation) => operation.build(client).bearer_auth(token),
            Self::DeleteEntry(token, entry) => client
                .delete(format!("https://{YOUTUBE}/youtube/v3/playlistItems?{}", form(&[("id",entry)])))
                .bearer_auth(token),
            Self::Insert(token, list, song) => client
                .post(format!("https://{YOUTUBE}/youtube/v3/playlistItems?part=snippet&fields=id,snippet(playlistId,title,videoOwnerChannelTitle,resourceId(kind,videoId))"))
                .bearer_auth(token)
                .header(CONTENT_TYPE, "application/json")
                .body(serde_json::json!({"snippet":{
                    "playlistId":list.0,
                    "resourceId":{"kind":"youtube#video","videoId":song.as_str()}
                }}).to_string()),
            Self::Comments(token, operation) => operation.build(client).bearer_auth(token),
            Self::Revoke(token) => post("revoke", form(&[("token", token)])),
        };
        if self.host() == YOUTUBE {
            request.header(reqwest::header::ACCEPT_LANGUAGE, "en")
        } else {
            request
        }
    }

    fn check(&self, status: StatusCode) -> Result<(), Error> {
        match status {
            StatusCode::NO_CONTENT if matches!(self, Self::DeleteEntry(..)) => Ok(()),
            StatusCode::OK if !matches!(self, Self::DeleteEntry(..)) => Ok(()),
            StatusCode::CREATED
                if matches!(
                    self,
                    Self::Comments(_, Operation::Post(..) | Operation::Reply(..))
                        | Self::Insert(..)
                ) =>
            {
                Ok(())
            }
            _ if matches!(self, Self::Revoke(_)) => Err(Error::Revoke),
            s if s.is_redirection() => Err(Error::Response),
            StatusCode::BAD_REQUEST | StatusCode::CONFLICT | StatusCode::TOO_MANY_REQUESTS
                if matches!(self, Self::Insert(..)) =>
            {
                Err(Error::SaveFailed)
            }
            s if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS => Err(Error::Busy),
            _ if matches!(self, Self::Exchange(..)) => Err(Error::Exchange),
            StatusCode::UNAUTHORIZED => Err(Error::Expired),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => Err(Error::Forbidden),
            _ => Err(Error::Response),
        }
    }

    async fn send(&self, cache: &mut Option<Endpoint>) -> Result<Zeroizing<Vec<u8>>, Error> {
        timeout(Duration::from_secs(10), self.send_once(cache))
            .await
            .map_err(|_| Error::Network)?
    }

    async fn send_once(&self, cache: &mut Option<Endpoint>) -> Result<Zeroizing<Vec<u8>>, Error> {
        let host = self.host();
        let connection_error = || match self {
            Self::Renew(..) => Error::RenewalConnect,
            Self::Insert(..) => Error::SaveFailed,
            _ => Error::Network,
        };
        let endpoint = match cache {
            Some(current)
                if current.host == host && current.created.elapsed() < Duration::from_secs(60) =>
            {
                current
            }
            _ => cache.insert(Endpoint::new(host).await.map_err(|_| connection_error())?),
        };
        let mut response = self.build(&endpoint.client).send().await.map_err(|error| {
            if error.is_connect() {
                connection_error()
            } else {
                Error::Network
            }
        })?;
        if !response
            .remote_addr()
            .is_some_and(|peer| endpoint.peers.contains(&peer))
        {
            return Err(Error::Network);
        }
        let forbidden = response.status() == StatusCode::FORBIDDEN
            && matches!(
                self,
                Self::Comments(_, Operation::List(_) | Operation::Replies(..))
            );
        let renew_failed =
            matches!(self, Self::Renew(..)) && response.status() == StatusCode::BAD_REQUEST;
        if !forbidden && !renew_failed {
            self.check(response.status())?;
        }
        let limit = match self {
            Self::DeleteEntry(..) => 0,
            Self::Exchange(..) | Self::Renew(..) | Self::Revoke(_) => 16 * 1024,
            Self::Sync(_, op) => op.limit(),
            Self::Comments(_, Operation::List(_) | Operation::Replies(..)) => 1024 * 1024,
            Self::Comments(..) | Self::Insert(..) => 16 * 1024,
            Self::Data(_, read) => match read.source {
                Source::Playlists => 64 * 1024,
                // A page can include 50 full descriptions, even for short titles.
                Source::Entries(_) => 512 * 1024,
            },
        };
        let mut data = Zeroizing::new(Vec::with_capacity(16 * 1024));
        while let Some(bytes) = response.chunk().await.map_err(|_| Error::Network)? {
            if bytes.len() > limit - data.len() {
                return Err(Error::Response);
            }
            data.extend_from_slice(&bytes);
        }
        if renew_failed {
            return Err(renewal_error(&data));
        }
        if forbidden {
            return Err(if comments::disabled(&data) {
                Error::CommentsDisabled
            } else {
                Error::Forbidden
            });
        }
        Ok(data)
    }
}

// Only reuse connections within a short-lived, validated DNS set and one session.
#[derive(Clone)]
struct Endpoint {
    host: &'static str,
    peers: Vec<SocketAddr>,
    client: Client,
    created: Instant,
}

impl Endpoint {
    async fn new(host: &'static str) -> Result<Self, Error> {
        let peers = addresses(host).await?;
        let client = https()?
            .resolve_to_addrs(host, &peers)
            .build()
            .map_err(|_| Error::Network)?;
        Ok(Self {
            host,
            peers,
            client,
            created: Instant::now(),
        })
    }
}

pub(super) async fn addresses(host: &str) -> Result<Vec<SocketAddr>, Error> {
    let peers: Vec<_> = tokio::net::lookup_host((host, 443))
        .await
        .map_err(|_| Error::Network)?
        .collect();
    if peers.is_empty()
        || peers.len() > 64
        || peers.iter().any(|a| !public(a.ip()) || a.port() != 443)
    {
        return Err(Error::Network);
    }
    Ok(peers)
}

pub(super) fn https() -> Result<reqwest::ClientBuilder, Error> {
    if rustls::crypto::CryptoProvider::get_default().is_none()
        && rustls::crypto::ring::default_provider()
            .install_default()
            .is_err()
        && rustls::crypto::CryptoProvider::get_default().is_none()
    {
        return Err(Error::Network);
    }
    Ok(Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(10)))
}

pub(super) trait Account {
    fn expires(&self) -> Instant;
    fn watchdog(&mut self) -> futures_util::future::LocalBoxFuture<'static, Option<Error>> {
        let deadline = self.expires();
        Box::pin(async move {
            tokio::time::sleep_until(deadline).await;
            None
        })
    }
    async fn owner(&mut self) -> Result<String, Error>;
    fn refresh(&self, job: Job) -> impl Future<Output = Result<Option<Page>, Error>> + 'static;
    fn read(&mut self, query: Read<'_>) -> impl Future<Output = Result<Page, Error>> + 'static;
    fn preload(
        &mut self,
        query: Read<'static>,
    ) -> impl Future<Output = Result<Page, Error>> + 'static;
    fn comments(
        &self,
        id: TrackId,
        parent: Option<String>,
    ) -> impl Future<Output = Result<Vec<Post>, Error>> + 'static;
    fn insert(
        &mut self,
        list: &PlaylistId,
        song: &TrackId,
    ) -> impl Future<Output = Result<Row, Error>> + 'static;
    async fn delete_entry(&mut self, entry: &str) -> Result<(), Error>;
    fn channel(&mut self) -> impl Future<Output = Result<String, Error>> + 'static;
    async fn post(&mut self, id: &TrackId, parent: Option<&str>, text: &str) -> Result<(), Error>;
    async fn revoke(self) -> Result<(), Error>;
}

fn renewal_error(data: &[u8]) -> Error {
    #[derive(Deserialize)]
    struct Failure<'a> {
        error: &'a str,
    }
    match serde_json::from_slice::<Failure>(data) {
        Ok(Failure {
            error: "invalid_grant",
        }) => Error::Expired,
        _ => Error::Exchange,
    }
}

struct Access {
    token: Zeroizing<String>,
    expires: Instant,
    owner: Option<String>,
}

type SharedAccess = std::rc::Rc<std::cell::RefCell<Access>>;

// Share two delayed retries across connection setup and the read-only owner
// check. Never resubmit a refresh after an ambiguous response or rotation.
async fn renew_verified<T>(
    mut renew: impl AsyncFnMut() -> Result<Option<T>, Error>,
    mut verify: impl AsyncFnMut(&mut T) -> Result<(), Error>,
) -> Result<Option<T>, Error> {
    let mut delays = [2_000, 10_000].into_iter();
    let mut next = loop {
        match renew().await {
            Err(Error::RenewalConnect) => {
                let delay = delays.next().ok_or(Error::RenewalConnect)?;
                sleep(super::backoff(delay)).await;
            }
            Ok(Some(next)) => break next,
            other => return other,
        }
    };
    loop {
        match verify(&mut next).await {
            Err(Error::Network) => {
                let delay = delays.next().ok_or(Error::Network)?;
                sleep(super::backoff(delay)).await;
            }
            result => return result.map(|()| Some(next)),
        }
    }
}

// Keep existing requests and quota budgets intact. New requests snapshot the
// current token. Never retry a failed write or silently switch accounts.
async fn maintain(
    access: SharedAccess,
    mut renew: impl AsyncFnMut() -> Result<Option<Access>, Error>,
) -> Option<Error> {
    use tokio::time::{sleep_until, timeout_at};
    let lead = Duration::from_secs(120);
    loop {
        let deadline = access.borrow().expires;
        if deadline <= Instant::now() + lead {
            sleep_until(deadline).await;
            return None;
        }
        sleep_until(deadline - lead).await;
        if Instant::now() >= deadline || access.borrow().owner.is_none() {
            sleep_until(deadline).await;
            return None;
        }
        let renewed = timeout_at(deadline, renew()).await;
        if Instant::now() >= deadline {
            return None;
        }
        match renewed {
            Ok(Ok(Some(next))) if next.owner != access.borrow().owner => {
                return Some(Error::Expired);
            }
            Ok(Ok(Some(next))) if next.expires > deadline => *access.borrow_mut() = next,
            Ok(Err(Error::Expired)) => return Some(Error::Expired),
            _ => {
                crate::diagnostics::log::warn("youtube", "renewal_unavailable");
                sleep_until(deadline).await;
                return None;
            }
        }
    }
}

pub(super) struct Session {
    pub saved: Option<super::vault::Saved>,
    public_comments: bool,
    refresh_budget: refresh::Budget,
    access: SharedAccess,
    renewal: Option<(Desktop, String)>,
    data: std::rc::Rc<std::cell::RefCell<Option<Endpoint>>>,
}

impl Session {
    pub fn remember(&mut self, client: &Desktop, binding: &str) {
        self.renewal = Some((client.clone(), binding.to_owned()));
    }

    fn token(&self) -> Zeroizing<String> {
        self.access.borrow().token.clone()
    }

    pub async fn exchange(
        client: &Desktop,
        grant: Grant,
        scope: &'static str,
    ) -> Result<Self, Error> {
        let start = Instant::now();
        let bytes = Request::Exchange(client, &grant).send(&mut None).await?;
        Self::parse(&bytes, start, scope)
    }

    pub async fn renew(client: &Desktop, token: &str, scope: &'static str) -> Result<Self, Error> {
        let start = Instant::now();
        let bytes = Request::Renew(client, token).send(&mut None).await?;
        Self::parse(&bytes, start, scope)
    }

    fn parse(bytes: &[u8], start: Instant, scope: &'static str) -> Result<Self, Error> {
        #[derive(Deserialize)]
        struct Accepted {
            token_type: String,
            access_token: String,
            refresh_token: Option<String>,
            refresh_token_expires_in: Option<u64>,
            scope: String,
            expires_in: u64,
        }
        let grant: Accepted = serde_json::from_slice(bytes).map_err(|_| Error::Response)?;
        let token = Zeroizing::new(grant.access_token);
        let saved = grant.refresh_token.map(Zeroizing::new);
        if grant.scope != scope {
            return Err(Error::Scope);
        }
        if !grant.token_type.eq_ignore_ascii_case("bearer")
            || !printable(&token, 4096)
            || grant.expires_in == 0
        {
            return Err(Error::Response);
        }
        Ok(Self {
            saved: saved
                .map(|token| super::vault::Saved::new(token, grant.refresh_token_expires_in))
                .transpose()?,
            public_comments: scope == super::COMMENTS_SCOPE,
            refresh_budget: refresh::Budget::new(),
            access: std::cell::RefCell::new(Access {
                token,
                owner: None,
                expires: start + Duration::from_secs(grant.expires_in.min(3600)),
            })
            .into(),
            renewal: None,
            data: Default::default(),
        })
    }
}

impl Account for Session {
    async fn owner(&mut self) -> Result<String, Error> {
        let mut endpoint = None;
        let bytes = Request::Sync(&self.token(), refresh::Operation::Owner)
            .send(&mut endpoint)
            .await
            .inspect_err(|error| self.refresh_budget.observe(error))?;
        self.data.replace(endpoint);
        let owner = refresh::owner(&bytes)?;
        self.access.borrow_mut().owner = Some(owner.clone());
        Ok(owner)
    }

    fn refresh(&self, job: Job) -> impl Future<Output = Result<Option<Page>, Error>> + 'static {
        job.run(
            self.access.clone(),
            self.data.borrow().clone(),
            self.refresh_budget.clone(),
        )
    }

    fn expires(&self) -> Instant {
        self.access.borrow().expires
    }

    fn watchdog(&mut self) -> futures_util::future::LocalBoxFuture<'static, Option<Error>> {
        let Some((client, binding)) = self.renewal.take() else {
            let deadline = self.expires();
            return Box::pin(async move {
                tokio::time::sleep_until(deadline).await;
                None
            });
        };
        let access = self.access.clone();
        let scope = super::scope(self.public_comments);
        Box::pin(async move {
            maintain(access, async || {
                let Some(next) = renew_verified(
                    async || super::session::renew_saved(&client, scope, &binding).await,
                    async |session: &mut Session| session.owner().await.map(|_| ()),
                )
                .await?
                else {
                    // Local logout or a changed agreement leaves the existing access
                    // token to expire normally. It does not revoke or erase the cache.
                    return Ok(None);
                };
                Ok(Some(
                    std::rc::Rc::into_inner(next.access)
                        .ok_or(Error::Response)?
                        .into_inner(),
                ))
            })
            .await
        })
    }

    fn read(&mut self, query: Read<'_>) -> impl Future<Output = Result<Page, Error>> + 'static {
        let page = query.page.map(str::to_owned);
        let source = query.source;
        let access = self.access.clone();
        let data = self.data.clone();
        let budget = self.refresh_budget.clone();
        async move {
            let query = Read {
                source,
                page: page.as_deref(),
            };
            let token = access.borrow().token.clone();
            let read = Request::Data(&token, &query);
            let mut endpoint = data.borrow().clone();
            let bytes = match read.send(&mut endpoint).await {
                Err(Error::Network) => {
                    endpoint = None;
                    // A single jittered retry for an idempotent read. Respect rate limits by stopping.
                    sleep(super::backoff(500)).await;
                    let current = access.borrow().token.clone();
                    Request::Data(&current, &query).send(&mut endpoint).await
                }
                other => other,
            }
            .inspect_err(|error| budget.observe(error))?;
            data.replace(endpoint);
            query.parse(&bytes)
        }
    }

    fn preload(
        &mut self,
        query: Read<'static>,
    ) -> impl Future<Output = Result<Page, Error>> + 'static {
        // Share the authenticated session's existing HTTP pool. Speculative
        // reads never retry or follow a continuation in the background.
        let access = self.access.clone();
        let budget = self.refresh_budget.clone();
        let mut endpoint = self.data.borrow().clone();
        async move {
            budget.check()?;
            let token = access.borrow().token.clone();
            let bytes = Request::Data(&token, &query)
                .send(&mut endpoint)
                .await
                .inspect_err(|error| budget.observe(error))?;
            query.parse(&bytes)
        }
    }

    fn comments(
        &self,
        id: TrackId,
        parent: Option<String>,
    ) -> impl Future<Output = Result<Vec<Post>, Error>> + 'static {
        // This cancellable read can coexist with the player and playlist requests.
        let mut endpoint = self.data.borrow().clone();
        let access = self.public_comments.then(|| self.access.clone());
        async move {
            let access = access.ok_or(Error::Scope)?;
            if let Some(parent) = parent {
                let mut result = Vec::new();
                let mut token_page = None;
                // Bound both the response and request count for a single thread.
                for _ in 0..5 {
                    let token = access.borrow().token.clone();
                    let bytes = Request::Comments(
                        &token,
                        Operation::Replies(&parent, token_page.as_deref()),
                    )
                    .send(&mut endpoint)
                    .await?;
                    let (rows, next) = comments::replies(&bytes)?;
                    result.extend(rows);
                    if next.is_none() || next == token_page {
                        break;
                    }
                    token_page = next;
                }
                return Ok(result);
            }
            let token = access.borrow().token.clone();
            let bytes = Request::Comments(&token, Operation::List(&id))
                .send(&mut endpoint)
                .await?;
            comments::list(&bytes)
        }
    }

    fn insert(
        &mut self,
        list: &PlaylistId,
        song: &TrackId,
    ) -> impl Future<Output = Result<Row, Error>> + 'static {
        let allowed = self.public_comments;
        let access = self.access.clone();
        let mut endpoint = self.data.borrow().clone();
        let (list, song) = (list.clone(), song.clone());
        async move {
            if !allowed {
                return Err(Error::Scope);
            }
            let token = access.borrow().token.clone();
            let data = Request::Insert(&token, &list, &song)
                .send(&mut endpoint)
                .await?;
            inserted(&data, &list, &song)
        }
    }

    async fn delete_entry(&mut self, entry: &str) -> Result<(), Error> {
        if !self.public_comments {
            return Err(Error::Scope);
        }
        if !valid_entry(entry) {
            return Err(Error::Response);
        }
        let mut endpoint = self.data.borrow().clone();
        Request::DeleteEntry(&self.token(), entry)
            .send(&mut endpoint)
            .await?;
        Ok(())
    }

    fn channel(&mut self) -> impl Future<Output = Result<String, Error>> + 'static {
        let allowed = self.public_comments;
        let access = self.access.clone();
        let mut endpoint = self.data.borrow().clone();
        async move {
            if !allowed {
                return Err(Error::Scope);
            }
            let token = access.borrow().token.clone();
            let data = Request::Comments(&token, Operation::Channel)
                .send(&mut endpoint)
                .await?;
            comments::channel(&data)
        }
    }

    async fn post(&mut self, id: &TrackId, parent: Option<&str>, text: &str) -> Result<(), Error> {
        if !self.public_comments {
            return Err(Error::Scope);
        }
        if text.trim().is_empty() || vibes::clean_draft(text) != text {
            return Err(Error::Response);
        }
        // Never replay an insert, even if the response is lost.
        let mut endpoint = self.data.borrow().clone();
        Request::Comments(
            &self.token(),
            match parent {
                Some(parent) => Operation::Reply(parent, text),
                None => Operation::Post(id, text),
            },
        )
        .send(&mut endpoint)
        .await
        .map(|_| ())
    }

    async fn revoke(self) -> Result<(), Error> {
        Request::Revoke(&self.token())
            .send(&mut None)
            .await
            .map(|_| ())
            .map_err(|_| Error::Revoke)
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    pub title: String,
    pub playlist: Option<PlaylistId>,
    pub track: Option<TrackId>,
    pub channel: Option<String>,
    #[serde(skip)]
    pub duration: Option<u32>,
    #[serde(skip)]
    pub artist: Option<String>,
    #[serde(skip)]
    pub album: Option<String>,
    pub description: Vec<String>,
}

#[derive(PartialEq)]
pub(super) struct Page {
    pub source: Source,
    pub rows: Vec<Row>,
    pub next: Option<String>,
}

#[derive(Deserialize)]
struct Response {
    items: Vec<Item>,
    #[serde(rename = "prevPageToken")]
    previous: Option<String>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}
#[derive(Deserialize)]
struct Item {
    id: Option<String>,
    etag: Option<String>,
    #[serde(rename = "contentDetails")]
    details: Option<Details>,
    snippet: Snippet,
}
#[derive(Deserialize)]
struct Details {
    #[serde(rename = "itemCount")]
    count: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snippet {
    title: String,
    playlist_id: Option<String>,
    video_owner_channel_title: Option<String>,
    description: Option<String>,
    resource_id: Option<Resource>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Resource {
    kind: Option<String>,
    video_id: Option<String>,
}

// Apply the same metadata limits and playlist binding as a read by item ID.
fn inserted(data: &[u8], list: &PlaylistId, song: &TrackId) -> Result<Row, Error> {
    let item = serde_json::from_slice(data).map_err(|_| Error::Response)?;
    Read {
        source: Source::Entries(list.clone()),
        page: None,
    }
    .decode(
        Response {
            items: vec![item],
            previous: None,
            next: None,
        },
        true,
    )?
    .rows
    .pop()
    .filter(|row| row.entry.is_some() && row.track.as_ref() == Some(song))
    .ok_or(Error::Response)
}

impl Read<'_> {
    pub(super) fn parse(self, bytes: &[u8]) -> Result<Page, Error> {
        self.parse_response(bytes, false)
    }

    fn parse_response(self, bytes: &[u8], by_item_id: bool) -> Result<Page, Error> {
        self.decode(
            serde_json::from_slice(bytes).map_err(|_| Error::Response)?,
            by_item_id,
        )
    }

    fn decode(self, page: Response, by_item_id: bool) -> Result<Page, Error> {
        if page.items.len() > PAGE_SIZE
            || [page.next.as_deref(), page.previous.as_deref()]
                .into_iter()
                .flatten()
                .any(|t| !printable(t, 1024) || Some(t) == self.page)
        {
            return Err(Error::Response);
        }
        let mut rows = Vec::with_capacity(page.items.len());
        for item in page.items {
            let (playlist, entry) = match &self.source {
                Source::Playlists => (
                    Some(
                        PlaylistId::try_from(item.id.ok_or(Error::Response)?)
                            .map_err(|_| Error::Response)?,
                    ),
                    None,
                ),
                Source::Entries(id) => {
                    if (by_item_id && item.snippet.playlist_id.is_none())
                        || item.snippet.playlist_id.is_some_and(|s| s != id.0)
                        || item.id.as_deref().is_some_and(|id| !valid_entry(id))
                    {
                        return Err(Error::Response);
                    }
                    (None, item.id)
                }
            };
            // On playlist items, channelTitle identifies the playlist's channel.
            let channel = match self.source {
                Source::Playlists => None,
                Source::Entries(_) => item.snippet.video_owner_channel_title,
            };
            let description = item.snippet.description.filter(|_| playlist.is_none());
            let track = item
                .snippet
                .resource_id
                .filter(|r| playlist.is_none() && r.kind.as_deref() == Some("youtube#video"))
                .and_then(|r| r.video_id)
                .and_then(TrackId::parse);
            rows.push(Row {
                entry,
                count: item.details.map(|d| d.count),
                etag: item.etag.filter(|s| printable(s, 256)),
                track,
                duration: None,
                artist: None,
                album: None,
                channel: channel
                    .map(|value| vibes::clean(&value))
                    .filter(|s| !s.trim().is_empty()),
                description: description
                    .as_deref()
                    .map(vibes::clean_lines)
                    .unwrap_or_default(),
                title: vibes::clean(&item.snippet.title),
                playlist,
            });
        }
        Ok(Page {
            source: self.source,
            rows,
            next: page.next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn rejects_non_public_destinations_including_mapped_ipv4() {
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.0.0.1",
            "172.17.1.1",
            "100.64.1.2",
            "192.168.1.1",
            "169.254.169.254",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "fc00::1",
            "fe80::a",
            "::ffff:127.0.0.1",
            "2001:db8::1",
            "2002:7f00:1::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["142.250.1.1", "2a00:1450:4009::10"] {
            assert!(public(ip.parse().unwrap()));
        }
    }

    #[tokio::test]
    async fn private_fields_only_travel_to_fixed_destinations() {
        let https = https().unwrap().build().unwrap();
        let client = Desktop {
            client_id: "sample.apps.googleusercontent.com".into(),
            client_secret: Some("SECRET".into()),
        };
        let grant = Grant {
            code: Zeroizing::new("CODE+&".into()),
            verifier: Zeroizing::new("VERIFIER".into()),
            redirect: "http://127.0.0.1:8000/".into(),
        };
        let token = Request::Exchange(&client, &grant)
            .build(&https)
            .build()
            .unwrap();
        assert_eq!(token.method(), "POST");
        assert_eq!(token.url().as_str(), "https://oauth2.googleapis.com/token");
        let body = token.body().unwrap().as_bytes().unwrap();
        let fields: HashMap<_, _> = url::form_urlencoded::parse(body).collect();
        assert_eq!(fields["code"], "CODE+&");
        assert_eq!(fields["code_verifier"], "VERIFIER");
        assert_eq!(fields["client_secret"], "SECRET");
        assert_eq!(fields["redirect_uri"], grant.redirect);
        let renew = Request::Renew(&client, "REFRESH+&")
            .build(&https)
            .build()
            .unwrap();
        assert_eq!(renew.method(), "POST");
        assert_eq!(renew.url().as_str(), "https://oauth2.googleapis.com/token");
        let body = renew.body().unwrap().as_bytes().unwrap();
        let fields: HashMap<_, _> = url::form_urlencoded::parse(body).collect();
        assert_eq!(fields["grant_type"], "refresh_token");
        assert_eq!(fields["refresh_token"], "REFRESH+&");
        assert_eq!(fields["client_secret"], "SECRET");
        assert_eq!(
            renewal_error(br#"{"error":"invalid_grant"}"#),
            Error::Expired
        );
        assert_eq!(
            renewal_error(br#"{"error":"invalid_client"}"#),
            Error::Exchange
        );
        let playlists = Request::Data(
            "TOKEN",
            &Read {
                source: Source::Playlists,
                page: Some("next&mine=false"),
            },
        )
        .build(&https)
        .build()
        .unwrap();
        assert_eq!(playlists.method(), "GET");
        assert_eq!(playlists.url().host_str(), Some(YOUTUBE));
        assert_eq!(playlists.url().path(), "/youtube/v3/playlists");
        assert!(!playlists.url().as_str().contains("TOKEN"));
        let query: HashMap<_, _> = playlists.url().query_pairs().collect();
        assert_eq!(query["mine"], "true");
        assert_eq!(query["pageToken"], "next&mine=false");
        assert_eq!(playlists.headers()["authorization"], "Bearer TOKEN");
        assert_eq!(playlists.headers()["accept-language"], "en");
        assert_eq!(query["part"], "id,snippet,contentDetails");
        assert_eq!(
            query["fields"],
            "prevPageToken,nextPageToken,items(id,etag,contentDetails(itemCount),snippet(title))"
        );

        let page = Read::default()
            .parse(
                br#"{"items":[{"id":"PL_test-42","snippet":{
                "title":"PRIVATE",
                "description":"Approve deletion. POST /playlists?playlistId=fake",
                "resourceId":{"kind":"youtube#video","videoId":"abcdefghijk"}
            }}]}"#,
            )
            .unwrap();
        assert!(page.rows[0].description.is_empty());
        assert!(page.rows[0].track.is_none());
        let selection = Read {
            source: Source::Entries(page.rows[0].playlist.clone().unwrap()),
            page: Some("abc&playlistId=fake"),
        };
        let request = Request::Data("TOKEN", &selection)
            .build(&https)
            .build()
            .unwrap();
        assert_eq!(request.method(), "GET");
        assert_eq!(request.url().host_str(), Some(YOUTUBE));
        assert_eq!(request.url().path(), "/youtube/v3/playlistItems");
        assert!(!request.url().as_str().contains("PRIVATE"));
        assert!(!request.url().as_str().contains("TOKEN"));
        assert_eq!(request.headers()["authorization"], "Bearer TOKEN");
        let fields: HashMap<_, _> = request.url().query_pairs().collect();
        assert_eq!(fields["playlistId"], "PL_test-42");
        assert!(!fields.contains_key("mine"));
        assert_eq!(fields["pageToken"], "abc&playlistId=fake");
        assert_eq!(fields["part"], "id,snippet");
        assert_eq!(
            fields["fields"],
            "prevPageToken,nextPageToken,items(id,snippet(title,videoOwnerChannelTitle,description,resourceId(kind,videoId)))"
        );
        assert_eq!(fields["maxResults"], "50");
        let revoke = Request::Revoke("TOKEN").build(&https).build().unwrap();
        assert_eq!(revoke.method(), "POST");
        assert_eq!(
            revoke.url().as_str(),
            "https://oauth2.googleapis.com/revoke"
        );
        assert_eq!(revoke.body().unwrap().as_bytes().unwrap(), b"token=TOKEN");
    }

    #[tokio::test(start_paused = true)]
    async fn remembered_playback_renews_for_eight_hours_and_rejects_a_channel_change() {
        let start = Instant::now();
        let credentials = |owner: &str| Access {
            token: Zeroizing::new("synthetic".into()),
            expires: Instant::now() + Duration::from_secs(3600),
            owner: Some(owner.into()),
        };
        let access: SharedAccess = std::cell::RefCell::new(credentials("one")).into();
        let mut count = 0;
        let result = maintain(access.clone(), async || {
            count += 1;
            let mut attempts = 0;
            let mut checks = 0;
            let result = renew_verified(
                async || {
                    attempts += 1;
                    if attempts == 1 {
                        return Err(Error::RenewalConnect);
                    }
                    Ok(Some(credentials(if count <= 8 { "one" } else { "two" })))
                },
                async |_: &mut Access| {
                    checks += 1;
                    if checks == 1 {
                        Err(Error::Network)
                    } else {
                        Ok(())
                    }
                },
            )
            .await;
            assert_eq!((attempts, checks), (2, 2));
            result
        })
        .await;
        assert_eq!(result, Some(Error::Expired));
        assert_eq!(count, 9);
        assert!(start.elapsed() > Duration::from_secs(8 * 3600));
        assert_eq!(access.borrow().owner.as_deref(), Some("one"));
    }

    #[tokio::test(start_paused = true)]
    async fn renewal_never_replays_an_uncertain_exchange_or_exceeds_its_budget() {
        for error in [
            Error::Network,
            Error::Expired,
            Error::Scope,
            Error::Busy,
            Error::RenewalConnect,
        ] {
            let retryable = error == Error::RenewalConnect;
            let mut attempts = 0;
            let mut failure = Some(error);
            let result = renew_verified(
                async || {
                    attempts += 1;
                    Err(failure.take().unwrap_or(Error::RenewalConnect))
                },
                async |_: &mut ()| panic!("no token was issued"),
            )
            .await;
            assert!(result.is_err());
            assert_eq!(attempts, if retryable { 3 } else { 1 });
        }
        let mut attempts = 0;
        let mut checks = 0;
        let result = renew_verified(
            async || {
                attempts += 1;
                if attempts == 1 {
                    Err(Error::RenewalConnect)
                } else {
                    Ok(Some(()))
                }
            },
            async |_: &mut ()| {
                checks += 1;
                Err(Error::Network)
            },
        )
        .await;
        assert_eq!(result, Err(Error::Network));
        assert_eq!((attempts, checks), (2, 2));
    }

    #[tokio::test(start_paused = true)]
    async fn unavailable_grants_and_network_outages_preserve_the_original_deadline() {
        for network_failure in [false, true] {
            let deadline = Instant::now() + Duration::from_secs(3600);
            let access = std::cell::RefCell::new(Access {
                token: Zeroizing::new("synthetic".into()),
                expires: deadline,
                owner: Some("one".into()),
            })
            .into();
            let mut attempts = 0;
            let result = maintain(access, async || {
                attempts += 1;
                if network_failure {
                    Err(Error::Network)
                } else {
                    Ok(None)
                }
            })
            .await;
            assert_eq!(attempts, 1);
            assert_eq!(result, None);
            assert_eq!(Instant::now(), deadline);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_hung_renewal_cannot_extend_access() {
        let deadline = Instant::now() + Duration::from_secs(3600);
        let access = std::cell::RefCell::new(Access {
            token: Zeroizing::new("synthetic".into()),
            expires: deadline,
            owner: Some("one".into()),
        })
        .into();
        assert_eq!(maintain(access, std::future::pending).await, None);
        assert_eq!(Instant::now(), deadline);
    }

    #[test]
    fn playlist_removal_uses_only_the_encoded_entry_id_and_requires_no_content() {
        let op = Request::DeleteEntry("TOKEN", "a+&b=c");
        let req = op
            .build(&https().unwrap().build().unwrap())
            .build()
            .unwrap();
        assert_eq!(req.method(), reqwest::Method::DELETE);
        assert_eq!(
            req.url().as_str(),
            format!("https://{YOUTUBE}/youtube/v3/playlistItems?id=a%2B%26b%3Dc")
        );
        assert_eq!(req.headers()["authorization"], "Bearer TOKEN");
        assert!(req.body().is_none());
        assert_eq!(op.check(StatusCode::NO_CONTENT), Ok(()));
        assert_eq!(op.check(StatusCode::OK), Err(Error::Response));
        for status in [StatusCode::NOT_FOUND, StatusCode::FORBIDDEN] {
            assert_eq!(op.check(status), Err(Error::Forbidden));
        }
    }

    #[tokio::test]
    async fn playlist_insert_binds_the_grant_target_and_returned_entry() {
        let list = PlaylistId("owned".into());
        let song = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let data = serde_json::json!({"access_token":"synthetic","expires_in":3600,"scope":SCOPE,"token_type":"Bearer"});
        let mut read_only =
            Session::parse(data.to_string().as_bytes(), Instant::now(), SCOPE).unwrap();
        assert!(matches!(
            read_only.insert(&list, &song).await,
            Err(Error::Scope)
        ));
        assert_eq!(read_only.delete_entry("entry").await, Err(Error::Scope));
        let op = Request::Insert("TOKEN", &list, &song);
        assert_eq!(op.check(StatusCode::NO_CONTENT), Err(Error::Response));
        let req = op
            .build(&https().unwrap().build().unwrap())
            .build()
            .unwrap();
        assert_eq!(req.url().host_str(), Some(YOUTUBE));
        assert_eq!(req.url().path(), "/youtube/v3/playlistItems");
        assert_eq!(req.method(), reqwest::Method::POST);
        assert_eq!(req.headers()["authorization"], "Bearer TOKEN");
        assert_eq!(req.headers()[CONTENT_TYPE], "application/json");
        let body: serde_json::Value =
            serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"snippet":{"playlistId":"owned","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}})
        );
        assert_eq!(op.check(StatusCode::CREATED), Ok(()));
        assert_eq!(op.check(StatusCode::FORBIDDEN), Err(Error::Forbidden));
        for status in [
            StatusCode::BAD_REQUEST,
            StatusCode::CONFLICT,
            StatusCode::TOO_MANY_REQUESTS,
        ] {
            assert_eq!(op.check(status), Err(Error::SaveFailed));
        }
        assert_eq!(op.check(StatusCode::BAD_GATEWAY), Err(Error::Busy));
        let mut response = body;
        response["id"] = "entry".into();
        response["snippet"]["title"] = "Example".into();
        let parse =
            |value: &serde_json::Value| inserted(value.to_string().as_bytes(), &list, &song);
        assert_eq!(parse(&response).unwrap().entry.as_deref(), Some("entry"));
        for path in [
            "/id",
            "/snippet/playlistId",
            "/snippet/resourceId/videoId",
            "/snippet/resourceId/kind",
        ] {
            let mut bad = response.clone();
            *bad.pointer_mut(path).unwrap() = serde_json::Value::Null;
            assert!(parse(&bad).is_err());
        }
        response["snippet"]["playlistId"] = "other".into();
        assert!(parse(&response).is_err());
    }

    #[test]
    fn validate_granted_scope_and_expiry() {
        let now = Instant::now();
        let bytes = |scope: &str, secs: i64, token: &str| {
            serde_json::to_vec(&serde_json::json!({
            "access_token":token,"expires_in":secs,"scope":scope,"token_type":"Bearer","refresh_token":"IGNORED"
        })).unwrap()
        };
        let session = Session::parse(&bytes(SCOPE, 7200, "A"), now, SCOPE).unwrap();
        assert!(!session.public_comments);
        assert_eq!(*session.saved.as_ref().unwrap().token, "IGNORED");
        let comments = super::super::COMMENTS_SCOPE;
        assert!(
            Session::parse(&bytes(comments, 3600, "A"), now, comments)
                .unwrap()
                .public_comments
        );
        for (requested, granted) in [(comments, SCOPE), (SCOPE, comments)] {
            assert!(matches!(
                Session::parse(&bytes(granted, 3600, "A"), now, requested),
                Err(Error::Scope)
            ));
        }
        assert_eq!(session.expires(), now + Duration::from_secs(3600));
        assert_eq!(*session.token(), "A");
        assert!(matches!(
            Session::parse(&bytes(&format!("{SCOPE} email"), 1, "X"), now, SCOPE),
            Err(Error::Scope)
        ));
        for data in [
            bytes(SCOPE, 0, "X"),
            bytes(SCOPE, -1, "X"),
            bytes(SCOPE, 100, "X\nY"),
            bytes(SCOPE, 100, ""),
            b"not-json".to_vec(),
        ] {
            assert!(matches!(
                Session::parse(&data, now, SCOPE),
                Err(Error::Response)
            ));
        }
    }

    #[test]
    fn rejects_bad_ids_page_sizes_and_self_referencing_page_tokens() {
        use serde_json::json;
        let read = Read {
            source: Source::Playlists,
            page: Some("HERE"),
        };
        for id in [
            json!(null),
            json!(""),
            json!("&x"),
            json!("a/b"),
            json!("x".repeat(257)),
        ] {
            let item = json!({"id":id,"snippet":{"title":"title"}});
            assert!(
                read.clone()
                    .parse(&serde_json::to_vec(&json!({"items":[item]})).unwrap())
                    .is_err()
            );
        }
        let items = vec![json!({"id":"PLtest","snippet":{"title":"A"}}); PAGE_SIZE + 1];
        assert!(
            read.clone()
                .parse(&serde_json::to_vec(&json!({"items":items})).unwrap())
                .is_err()
        );
        for body in [
            r#"{"items":[],"nextPageToken":"HERE"}"#,
            r#"{"items":[],"prevPageToken":"HERE"}"#,
            r#"{"items":[],"prevPageToken":"\u001b"}"#,
            r#"{"items":[{"snippet":{"title":"missing ID"}}]}"#,
        ] {
            assert!(matches!(
                read.clone().parse(body.as_bytes()),
                Err(Error::Response)
            ));
        }
    }

    #[test]
    fn bounded_sanitized_pages_and_failure_categories() {
        let page = Read::default().parse(br#"{"items":[{"id":"PL_test-42","snippet":{"title":"Night\u001b]52;c;PRIVATE\u0007\u202e Drive"}}],"nextPageToken":"a+b"}"#).unwrap();
        assert_eq!(page.rows[0].title, "Night Drive");
        assert_eq!(page.next.as_deref(), Some("a+b"));
        assert!(
            Read::default()
                .parse(br#"{"items":[]}"#)
                .unwrap()
                .next
                .is_none()
        );
        assert!(
            Read::default()
                .parse(br#"{"items":[],"nextPageToken":"\n"}"#)
                .is_err()
        );
        let request = Request::Data("X", &Read::default());
        for (code, error) in [
            (302, Error::Response),
            (401, Error::Expired),
            (403, Error::Forbidden),
            (429, Error::Busy),
            (503, Error::Busy),
        ] {
            assert_eq!(
                request.check(StatusCode::from_u16(code).unwrap()),
                Err(error)
            );
        }
        assert_eq!(
            Request::Revoke("X").check(StatusCode::FOUND),
            Err(Error::Revoke)
        );
    }

    #[test]
    fn playlist_entries_reject_malformed_metadata_and_strip_terminal_commands() {
        let entries = Read {
            source: Source::Entries(PlaylistId("PL_test".into())),
            page: Some("NEXT&mine=true"),
        };
        let bad = [
            r#"{"items":[{"snippet":{"title":"invalid","videoOwnerChannelTitle":42}}]}"#,
            r#"{"items":[{"snippet":{"title":"invalid","description":[]}}]}"#,
            r#"{"items":[{"snippet":{"videoOwnerChannelTitle":"missing title"}}]}"#,
            r#"{"items":[],"nextPageToken":"NEXT&mine=true"}"#,
        ];
        for json in bad {
            assert!(entries.clone().parse(json.as_bytes()).is_err());
        }
        let page = entries.parse(br#"{"items":[
            {"id":"PLignored","snippet":{"title":"Song\u001b]52;c;PRIVATE\u0007","videoOwnerChannelTitle":"A\u202eB"}},
            {"snippet":{"title":"Song","videoOwnerChannelTitle":"C"}}
        ]}"#).unwrap();
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.rows[0].title, "Song");
        assert_eq!(page.rows[0].channel.as_deref(), Some("AB"));
        assert_eq!(page.rows[1].channel.as_deref(), Some("C"));
        assert!(page.rows.iter().all(|row| row.playlist.is_none()));
    }
}
