//! Credential-free, bounded media reads. Only verified contiguous bytes reach mpv.
use super::{LIMIT, MAX_AUDIO, api};
use reqwest::{
    Client, Response,
    header::{
        ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderValue,
        IF_RANGE, RANGE,
    },
};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    net::unix::pipe::Sender,
    time::{sleep, timeout},
};
use url::Url;

const WINDOW: u64 = 10 * 1024 * 1024;
const READ_LIMIT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Error {
    Retry(&'static str, &'static str),
    Refresh(&'static str, &'static str),
    Stop(&'static str, &'static str),
}
use Error::*;

impl Error {
    // The first field is a fixed log identifier. Only the second is shown
    // to the listener. Neither field accepts data from the HTTP response.
    pub(super) fn details(self) -> super::PlayError {
        match self {
            Retry(code, message) | Refresh(code, message) | Stop(code, message) => (code, message),
        }
    }
}

pub(super) fn backoff(base_ms: u64) -> Duration {
    let mut byte = [0];
    // Jitter is for spacing requests. The base delay is sufficient if
    // system randomness is unavailable.
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut byte);
    Duration::from_millis(base_ms + u64::from(byte[0]))
}

fn check_status(code: u16, url: &Url) -> Result<(), Error> {
    match code {
        200 | 206 => Ok(()),
        // Never follow Location. Discard this source and let the existing
        // single refresh resolve the original track ID independently.
        301 | 302 | 303 | 307 | 308 => Err(Refresh("link_moved", "Audio link moved. Retry track")),
        403 | 410 if super::streams::expired(url) => {
            Err(Refresh("link_expired", "Audio link denied or expired"))
        }
        403 => Err(Refresh("link_denied", "Audio link denied or expired")),
        410 => Err(Refresh("link_gone", "Audio link denied or expired")),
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
    client: Client,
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

pub(super) struct Stream {
    source: Source,
    audio: Audio,
    first: Part,
}

const BAD_RANGE: Error = Stop("invalid_range", "Invalid audio range");

fn range_total(value: &str, start: u64, length: u64) -> Result<u64, Error> {
    let (interval, size) = value
        .strip_prefix("bytes ")
        .and_then(|s| s.split_once('/'))
        .ok_or(BAD_RANGE)?;
    let total = size.parse::<u64>().map_err(|_| BAD_RANGE)?;
    if total > MAX_AUDIO || total <= start {
        return Err(BAD_RANGE);
    }
    let end = (start + WINDOW).min(total);
    if length != end - start || interval != format!("{start}-{}", end - 1) {
        return Err(BAD_RANGE);
    }
    Ok(total)
}

impl Source {
    async fn request(&self, start: u64, expected: Option<&Audio>) -> Result<(Part, Audio), Error> {
        let end = (start + WINDOW).min(expected.map_or(MAX_AUDIO, |a| a.total));
        let mut request = self
            .client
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
        let format = match headers
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .map(str::trim)
        {
            Some("audio/webm") => "matroska",
            Some("audio/mp4") => "mov",
            _ => return Err(Stop("unsupported_type", "Unsupported audio type")),
        };
        let total = if code == 206 {
            let mut ranges = headers.get_all(CONTENT_RANGE).iter();
            let range = ranges
                .next()
                .and_then(|v| v.to_str().ok())
                .ok_or(BAD_RANGE)?;
            if ranges.next().is_some() {
                return Err(BAD_RANGE);
            }
            range_total(range, start, length)?
        } else if headers.contains_key(CONTENT_RANGE) {
            return Err(BAD_RANGE);
        } else if start != 0 {
            // A server ignoring Range or rejecting If-Range sent a whole new
            // representation. Never append its header to the middle of a file.
            return Err(Refresh("range_ignored", "Audio source needs restarting"));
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
            return Err(Refresh("source_changed", "Audio source changed"));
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
        let (first, audio) = self.request(0, None).await?;
        Ok(Stream {
            source: self,
            audio,
            first,
        })
    }
}

impl Stream {
    pub(super) async fn connect(url: Url) -> Result<Self, Error> {
        let host = url
            .domain()
            .ok_or(Stop("invalid_host", "Invalid audio host"))?;
        let mut peers = api::addresses(host)
            .await
            .map_err(|_| Refresh("host_unavailable", "Audio host unavailable"))?;
        match_family(&url, &mut peers);
        if peers.is_empty() {
            return Err(Refresh("network_changed", "Audio network changed"));
        }
        let client = api::https()
            .map_err(|_| Stop("tls_setup", "Audio TLS unavailable"))?
            .timeout(Duration::from_secs(3600))
            .resolve_to_addrs(host, &peers)
            .build()
            .map_err(|_| Stop("client_setup", "Audio client unavailable"))?;
        Source { url, peers, client }.open().await
    }

    pub(super) fn format(&self) -> &'static str {
        self.audio.format
    }

    pub(super) fn duration(&self) -> u32 {
        super::duration_hint(&self.source.url)
    }

    pub(super) async fn feed(self, mut writer: Sender, resumed: &mut bool) -> Result<(), Error> {
        let Self {
            source,
            audio,
            first,
        } = self;
        let mut initial = Some(first);
        let mut offset = 0;
        while offset < audio.total {
            let result = async {
                let mut part = match initial.take() {
                    Some(part) => part,
                    None => source.request(offset, Some(&audio)).await?.0,
                };
                while offset < part.end {
                    let bytes = timeout(READ_LIMIT, part.response.chunk())
                        .await
                        .map_err(|_| Retry("read_timeout", "Audio read timed out"))?
                        .map_err(|_| Retry("connection_lost", "Audio connection lost"))?
                        .ok_or(Retry("early_eof", "Audio transfer ended early"))?;
                    if bytes.is_empty() || bytes.len() as u64 > part.end - offset {
                        return Err(BAD_RANGE);
                    }
                    // Pipe backpressure (including pause) is not a network timeout.
                    writer
                        .write_all(&bytes)
                        .await
                        .map_err(|_| Stop("decoder_closed", "Audio decoder closed"))?;
                    offset += bytes.len() as u64;
                }
                Ok(())
            }
            .await;
            match result {
                Ok(()) => (),
                Err(Retry(code, _)) if !*resumed => {
                    crate::diagnostics::log::warn("stream_resume", code);
                    // Hold the writer open. mpv can keep playing its existing buffer.
                    *resumed = true;
                    sleep(backoff(250)).await;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
