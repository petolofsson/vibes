//! Credential-free, bounded media reads. Only verified contiguous bytes reach mpv.
use super::{LIMIT, MAX_AUDIO, Preferred, api};
use reqwest::{
    Client, Response,
    header::{
        ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderValue,
        IF_RANGE, LOCATION, RANGE,
    },
};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{
    net::unix::pipe::Sender,
    sync::watch,
    time::{sleep, timeout},
};
use url::Url;

const WINDOW: u64 = 10 * 1024 * 1024;
pub(super) const MAX_PREFIX: u64 = 512 * 1024;

// Estimate fifteen seconds of encoded bytes. The response headers, never these
// optional URL hints, determine the actual representation and its size.
fn prefix_size(url: &Url) -> u64 {
    let duration = u64::from(super::duration_hint(url));
    let mut sizes = url.query_pairs().filter(|(k, _)| k == "clen");
    let size = sizes.next().and_then(|(_, v)| v.parse::<u64>().ok());
    if let Some(size @ 1..=MAX_AUDIO) = size
        && sizes.next().is_none()
        && duration > 0
    {
        (size * 15).div_ceil(duration).min(size).min(MAX_PREFIX)
    } else {
        300_000 // 160 kbit/s
    }
}

const READ_LIMIT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Error {
    Retry(&'static str, &'static str),
    Refresh(&'static str, &'static str, Preferred),
    Denied(Preferred, Option<u16>),
    Stop(&'static str, &'static str),
}
use Error::*;

#[derive(Default)]
pub(super) struct Retries {
    attempts: u8,
    redirected: bool,
}

impl Retries {
    pub(super) async fn retry(&mut self, error: Error) -> Result<(), Error> {
        // Give a short outage time to clear without adding requests.
        let delays = [250, 1_000, 4_000];
        match (error, delays.get(usize::from(self.attempts))) {
            (Retry(code, _), Some(&base_ms)) => {
                crate::diagnostics::log::warn("stream_resume", code);
                self.attempts += 1;
                sleep(super::super::backoff(base_ms)).await;
                Ok(())
            }
            _ => Err(error),
        }
    }
}

impl Error {
    // The first field is a fixed log identifier. Only the second is shown
    // to the listener. Neither field accepts data from the HTTP response.
    pub(super) fn details(self) -> super::PlayError {
        match self {
            Denied(..) => ("link_denied", "Audio link denied (403)"),
            Retry(code, message) | Refresh(code, message, _) | Stop(code, message) => {
                (code, message)
            }
        }
    }
}

fn moved(code: u16) -> bool {
    matches!(code, 301 | 302 | 303 | 307 | 308)
}

// Only the first foreground request may move. Never splice bytes from
// different URLs or send a credential, referrer or previous request header.
fn redirect_target(original: &Url, headers: &reqwest::header::HeaderMap) -> Option<Url> {
    let mut locations = headers.get_all(LOCATION).iter();
    let target = super::media_url(locations.next()?.to_str().ok()?).ok()?;
    if locations.next().is_some() || &target == original || super::streams::expired(&target) {
        return None;
    }
    // Both URLs must identify the same representation. Reject duplicates,
    // including encoded aliases. Routing parameters may legitimately change.
    fn field<'a>(url: &'a Url, name: &str) -> Option<Option<std::borrow::Cow<'a, str>>> {
        let mut values = url.query_pairs().filter(|(k, _)| k == name);
        let value = values.next().map(|(_, v)| v);
        if values.next().is_some()
            || value
                .as_ref()
                .is_some_and(|v| !super::super::printable(v, super::MAX_LINK))
        {
            return None;
        }
        Some(value)
    }
    for key in [
        "id", "itag", "expire", "mime", "clen", "lmt", "dur", "source",
    ] {
        let value = field(original, key)?;
        if value != field(&target, key)? {
            return None;
        }
        match key {
            "id" => {
                value?;
            }
            "itag" | "expire" => {
                value?.parse::<u64>().ok()?;
            }
            "mime"
                if !matches!(
                    value.as_deref(),
                    None | Some("audio/webm" | "audio/mp4" | "video/webm" | "video/mp4")
                ) =>
            {
                return None;
            }
            _ => {}
        }
    }
    Some(target)
}

// Only an unambiguous numeric format hint can influence a later lookup.
fn audio_format(url: &Url) -> Option<u16> {
    let mut tags = url.query_pairs().filter(|(key, _)| key == "itag");
    let value = tags.next()?.1;
    if tags.next().is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|&tag| tag != 0)
}

// A combined stream must have an explicit, matching signed MIME hint.
// The format selector requires an audio track and mpv never enables video.
fn media_format(url: &Url, mime: &str) -> Option<&'static str> {
    let mut hints = url.query_pairs().filter(|(k, _)| k == "mime");
    match hints.next() {
        Some((_, hint)) if hint != mime || hints.next().is_some() => return None,
        None if mime.starts_with("video/") => return None,
        _ => {}
    }
    match mime {
        "audio/webm" | "video/webm" => Some("matroska"),
        "audio/mp4" | "video/mp4" => Some("mov"),
        _ => None,
    }
}

fn check_status(code: u16, url: &Url) -> Result<(), Error> {
    match code {
        200 | 206 => Ok(()),
        // A chain, an unverified destination or a mid-song move can only
        // use the existing independent resolution of the original song.
        code if moved(code) => Err(Refresh(
            "link_moved",
            "Audio redirected. Try another track",
            Preferred::alternate(url),
        )),
        403 | 410 if super::streams::expired(url) => Err(Refresh(
            "link_expired",
            "Audio link expired. Retry track",
            Preferred::Webm,
        )),
        403 => Err(Denied(Preferred::alternate(url), audio_format(url))),
        410 => Err(Refresh(
            "link_gone",
            "Audio link gone (410). Try another track",
            Preferred::alternate(url),
        )),
        408 | 500 | 502..=504 => Err(Retry("server_unavailable", "Audio server unavailable")),
        429 => Err(Stop("rate_limited", "Audio rate limited. Try later")),
        300..=399 => Err(Stop("redirect_refused", "Audio redirect refused")),
        _ => Err(Stop("request_rejected", "Audio request rejected")),
    }
}

// The signed link can be bound to the resolver's outgoing IP family. The
// query never supplies a destination. Only filter the validated DNS answers.
fn match_family(url: &Url, peers: &mut Vec<SocketAddr>) {
    let mut values = url.query_pairs().filter(|(key, _)| key == "ip");
    if let Some(ip) = values.next().and_then(|(_, v)| v.parse::<IpAddr>().ok())
        && values.next().is_none()
    {
        peers.retain(|p| p.ip().to_canonical().is_ipv4() == ip.to_canonical().is_ipv4());
    }
}

struct Source {
    url: Url,
    peers: Vec<SocketAddr>,
    client: Option<Client>,
}

struct Audio {
    format: &'static str,
    total: u64,
    etag: Option<HeaderValue>,
}

struct Part {
    response: Response,
    end: u64, // exclusive
}

impl Part {
    async fn read(&mut self, mut offset: u64, mut append: impl FnMut(&[u8])) -> Result<(), Error> {
        while offset < self.end {
            let bytes = timeout(READ_LIMIT, self.response.chunk())
                .await
                .map_err(|_| Retry("read_timeout", "Audio read timed out"))?
                .map_err(|_| Retry("connection_lost", "Audio connection lost"))?
                .ok_or(Retry("early_eof", "Audio transfer ended early"))?;
            if bytes.is_empty() || bytes.len() as u64 > self.end - offset {
                return Err(BAD_RANGE);
            }
            append(&bytes);
            offset += bytes.len() as u64;
        }
        Ok(())
    }
}

pub(super) struct Stream {
    source: Source,
    audio: Audio,
    first: Option<Part>,
    prefix: Vec<u8>,
}

// A single growing buffer for this play. The HTTP producer never waits for
// mpv's pipe, including during pause and when replaying a prefix for a seek.
pub(super) struct Buffered {
    pub format: &'static str,
    pub duration: u32,
    pub bytes: watch::Receiver<Vec<u8>>,
}

impl Buffered {
    pub async fn feed(&self, writer: Sender) -> Result<(), Error> {
        let closed = Stop("decoder_closed", "Audio decoder closed");
        let mut bytes = self.bytes.clone();
        let mut offset = 0;
        loop {
            if bytes.borrow_and_update().len() == offset {
                if bytes.changed().await.is_err() {
                    // The owner checks the transfer result before accepting EOF.
                    return Ok(());
                }
                continue;
            }
            writer.writable().await.map_err(|_| closed)?;
            // Never hold the watch read lock across an await.
            match writer.try_write(&bytes.borrow()[offset..]) {
                Ok(0) => return Err(closed),
                Ok(n) => offset += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => return Err(closed),
            }
        }
    }
}

const BAD_RANGE: Error = Stop("invalid_range", "Invalid audio range");

fn range_total(value: &str, start: u64, length: u64, window: u64) -> Result<u64, Error> {
    let (interval, size) = value
        .strip_prefix("bytes ")
        .and_then(|s| s.split_once('/'))
        .ok_or(BAD_RANGE)?;
    let total = size.parse::<u64>().map_err(|_| BAD_RANGE)?;
    if total > MAX_AUDIO || total <= start {
        return Err(BAD_RANGE);
    }
    let end = (start + window).min(total);
    if length != end - start || interval != format!("{start}-{}", end - 1) {
        return Err(BAD_RANGE);
    }
    Ok(total)
}

impl Source {
    async fn connect(url: Url) -> Result<Self, Error> {
        #[cfg(test)]
        if url.scheme() == "http" && url.host_str() == Some("127.0.0.1") {
            return Ok(Self {
                peers: vec![SocketAddr::from(([127, 0, 0, 1], url.port().unwrap()))],
                url,
                client: Some(api::https().unwrap().https_only(false).build().unwrap()),
            });
        }
        let host = url
            .domain()
            .ok_or(Stop("invalid_host", "Invalid audio host"))?;
        let mut peers = api::addresses(host)
            .await
            .map_err(|_| Retry("host_unavailable", "Audio host unavailable"))?;
        match_family(&url, &mut peers);
        if peers.is_empty() {
            return Err(Refresh(
                "network_changed",
                "Audio network changed",
                Preferred::Webm,
            ));
        }
        let client = api::https()
            .map_err(|_| Stop("tls_setup", "Audio TLS unavailable"))?
            .timeout(Duration::from_secs(3600))
            .resolve_to_addrs(host, &peers)
            .build()
            .map_err(|_| Stop("client_setup", "Audio client unavailable"))?;
        Ok(Self {
            url,
            peers,
            client: Some(client),
        })
    }

    async fn request(
        &self,
        start: u64,
        window: u64,
        expected: Option<&Audio>,
    ) -> Result<(Part, Audio), Error> {
        let response = self.send(start, window, expected).await?;
        self.validate(response, start, window, expected)
    }

    async fn send(
        &self,
        start: u64,
        window: u64,
        expected: Option<&Audio>,
    ) -> Result<Response, Error> {
        let end = (start + window).min(expected.map_or(MAX_AUDIO, |a| a.total));
        let mut request = self
            .client
            .as_ref()
            .ok_or(Stop("client_setup", "Audio client unavailable"))?
            .get(self.url.clone())
            .header(RANGE, format!("bytes={start}-{}", end - 1))
            .header(ACCEPT_ENCODING, "identity");
        if let Some(tag) = expected.and_then(|a| a.etag.as_ref()) {
            request = request.header(IF_RANGE, tag);
        }
        let response = timeout(LIMIT, request.send())
            .await
            .map_err(|_| Retry("connect_timeout", "Audio connection timed out"))?
            .map_err(|_| Retry("connect_failed", "Audio connection failed"))?;
        if !response
            .remote_addr()
            .is_some_and(|peer| self.peers.contains(&peer))
        {
            return Err(Stop("unexpected_peer", "Unexpected audio server"));
        }
        Ok(response)
    }

    fn validate(
        &self,
        response: Response,
        start: u64,
        window: u64,
        expected: Option<&Audio>,
    ) -> Result<(Part, Audio), Error> {
        let code = response.status().as_u16();
        check_status(code, &self.url)?;
        let length = response
            .content_length()
            .filter(|n| (1..=MAX_AUDIO).contains(n))
            .ok_or(Stop("invalid_size", "Invalid audio size"))?;
        let headers = response.headers();
        if headers
            .get(CONTENT_ENCODING)
            .is_some_and(|v| v != "identity")
        {
            return Err(Stop("unsupported_encoding", "Unsupported audio encoding"));
        }
        let mut types = headers.get_all(CONTENT_TYPE).iter();
        let mime = types
            .next()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .map(str::trim)
            .unwrap_or_default();
        let unsupported = Stop("unsupported_type", "Unsupported audio type");
        if types.next().is_some() {
            return Err(unsupported);
        }
        let format = media_format(&self.url, mime).ok_or(unsupported)?;
        let total = if code == 206 {
            let mut ranges = headers.get_all(CONTENT_RANGE).iter();
            let range = ranges
                .next()
                .and_then(|v| v.to_str().ok())
                .ok_or(BAD_RANGE)?;
            if ranges.next().is_some() {
                return Err(BAD_RANGE);
            }
            range_total(range, start, length, window)?
        } else if headers.contains_key(CONTENT_RANGE) {
            return Err(BAD_RANGE);
        } else if start != 0 {
            // A server ignoring Range or rejecting If-Range sent a whole new
            // representation. Never append its header to the middle of a file.
            return Err(Refresh(
                "range_ignored",
                "Audio source needs restarting",
                Preferred::Webm,
            ));
        } else {
            length
        };
        let etag = headers
            .get(ETAG)
            .filter(|tag| tag.as_bytes().starts_with(b"\"") && tag.as_bytes().ends_with(b"\""))
            .cloned();
        if let Some(old) = expected
            && (old.format != format
                || old.total != total
                || (old.etag.is_some() && old.etag != etag))
        {
            return Err(Refresh(
                "source_changed",
                "Audio source changed",
                Preferred::Webm,
            ));
        }
        Ok((
            Part {
                response,
                end: start + length,
            },
            Audio {
                format,
                total,
                etag,
            },
        ))
    }

    async fn open(self) -> Result<Stream, Error> {
        let response = self.send(0, WINDOW, None).await?;
        self.start(response)
    }

    fn start(self, response: Response) -> Result<Stream, Error> {
        let (first, audio) = self.validate(response, 0, WINDOW, None)?;
        Ok(Stream {
            source: self,
            audio,
            first: Some(first),
            prefix: Vec::new(),
        })
    }

    async fn preload(self, promote: impl Future) -> Result<Stream, Error> {
        let limit = prefix_size(&self.url);
        let (mut part, audio) = self.request(0, limit, None).await?;
        if part.end > limit {
            // The server ignored Range. Never read a full song speculatively.
            return Err(BAD_RANGE);
        }
        let mut prefix = Vec::with_capacity(part.end as usize);
        // Each chunk is validated and appended before the next await. At
        // promotion hand off the remaining response with the bytes so far.
        let partial = tokio::select! {
            biased;
            result = part.read(0, |bytes| prefix.extend_from_slice(bytes)) => {
                result?;
                false
            }
            _ = promote => true,
        };
        Ok(Stream {
            source: self,
            audio,
            first: partial.then_some(part),
            prefix,
        })
    }
}

pub(super) async fn preload(
    url: Url,
    promote: tokio::sync::oneshot::Receiver<()>,
) -> Result<Stream, Error> {
    timeout(LIMIT, async {
        let mut stream = Source::connect(url).await?.preload(promote).await?;
        // Never keep a connection pool per song. A promoted partial response
        // still needs its live connection, a finished intro only needs bytes.
        if stream.first.is_none() {
            stream.source.client = None;
            stream.source.peers = Vec::new();
        }
        Ok::<_, Error>(stream)
    })
    .await
    .unwrap_or(Err(Retry("preload_timeout", "Audio preload timed out")))
    .inspect_err(|error| crate::diagnostics::log::warn("stream_preload", error.details().0))
}

pub(super) async fn open(url: Url, retries: &mut Retries) -> Result<Stream, Error> {
    open_with(url, retries, Source::connect).await
}

async fn open_with(
    mut url: Url,
    retries: &mut Retries,
    connect: impl AsyncFn(Url) -> Result<Source, Error>,
) -> Result<Stream, Error> {
    loop {
        let connection = timeout(LIMIT, async {
            let source = connect(url.clone()).await?;
            let response = source.send(0, WINDOW, None).await?;
            if !retries.redirected
                && moved(response.status().as_u16())
                && let Some(target) = redirect_target(&url, response.headers())
            {
                drop(response);
                drop(source);
                retries.redirected = true;
                url = target;
                // Re-pin DNS and validate the TLS peer with a new anonymous
                // client. A transport retry stays on this destination.
                return connect(url.clone()).await?.open().await;
            }
            source.start(response)
        })
        .await
        .unwrap_or(Err(Retry("connect_timeout", "Audio connection timed out")));
        match connection {
            Ok(stream) => return Ok(stream),
            Err(error) => retries.retry(error).await?,
        }
    }
}

impl Stream {
    #[cfg(test)]
    pub(super) fn cached_intro(url: Url, len: usize) -> Self {
        Self {
            source: Source {
                url,
                peers: Vec::new(),
                client: None,
            },
            audio: Audio {
                format: "matroska",
                total: len as u64,
                etag: None,
            },
            first: None,
            prefix: vec![0; len],
        }
    }

    pub(super) fn prefix_capacity(&self) -> usize {
        self.prefix.capacity()
    }

    pub(super) fn url(&self) -> &Url {
        &self.source.url
    }

    pub(super) fn buffer(self) -> Result<(Buffered, Download), Error> {
        // Promote the validated prefix into the one playback buffer. The
        // allocator can grow it in place, and a complete intro needs no copy.
        let mut data = self.prefix;
        data.try_reserve_exact(self.audio.total as usize - data.len())
            .map_err(|_| Stop("buffer_alloc", "Not enough memory to buffer song"))?;
        let (data, bytes) = watch::channel(data);
        let track = Buffered {
            format: self.audio.format,
            duration: super::duration_hint(&self.source.url),
            bytes,
        };
        let download = Download {
            source: self.source,
            audio: self.audio,
            first: self.first,
            data,
        };
        Ok((track, download))
    }
}

// The response and its writer move together. Dropping this side signals EOF.
pub(super) struct Download {
    source: Source,
    audio: Audio,
    first: Option<Part>,
    data: watch::Sender<Vec<u8>>,
}

impl Download {
    pub(super) async fn fill(
        self,
        retries: &mut Retries,
        mut progress: impl FnMut(u8),
    ) -> Result<(), Error> {
        let Self {
            mut source,
            audio,
            first: mut initial,
            data,
        } = self;
        let mut offset = data.borrow().len() as u64;
        let mut percent = (offset * 100 / audio.total) as u8;
        progress(percent);
        while offset < audio.total {
            let result = async {
                let mut part = match initial.take() {
                    Some(part) => part,
                    None => {
                        if source.client.is_none() {
                            source = timeout(LIMIT, Source::connect(source.url.clone()))
                                .await
                                .map_err(|_| {
                                Retry("connect_timeout", "Audio connection timed out")
                            })??;
                        }
                        source.request(offset, WINDOW, Some(&audio)).await?.0
                    }
                };
                part.read(offset, |bytes| {
                    data.send_modify(|track| track.extend_from_slice(bytes));
                    offset += bytes.len() as u64;
                    let next = (offset * 100 / audio.total) as u8;
                    if next / 5 > percent / 5 {
                        percent = next;
                        progress(percent);
                    }
                })
                .await
            }
            .await;
            if let Err(error) = result {
                retries.retry(error).await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
