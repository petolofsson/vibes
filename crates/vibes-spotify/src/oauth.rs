//! Only a random one-time link goes to the terminal. Never invoke a shell or a browser.
use super::{Error, api::SCOPE};
const CALLBACK: Error = Error("Could not start or complete local sign-in.");
const TIMED_OUT: Error = Error("Sign-in timed out.");
const DENIED: Error = Error("Sign-in declined or unavailable.");
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest::{SHA256, digest},
    rand::{SecureRandom, SystemRandom},
};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{Instant, timeout, timeout_at},
};
use url::{Url, form_urlencoded};
use zeroize::Zeroizing;

pub struct Grant {
    pub(crate) code: Zeroizing<String>,
    pub(crate) verifier: Zeroizing<String>,
    pub(crate) redirect: String,
}

pub(crate) fn random() -> Result<String, Error> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    SystemRandom::new()
        .fill(&mut *bytes)
        .map_err(|_| CALLBACK)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes.as_slice()))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()))
}

pub struct Attempt {
    listener: TcpListener,
    deadline: Instant,
    host: String,
    path: String,
    state: String,
    verifier: Zeroizing<String>,
}

impl Attempt {
    pub async fn start() -> Result<Self, Error> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| CALLBACK)?;
        Ok(Self {
            host: listener.local_addr().map_err(|_| CALLBACK)?.to_string(),
            listener,
            deadline: Instant::now() + Duration::from_secs(120),
            path: format!("/{}", random()?),
            state: random()?,
            verifier: Zeroizing::new(random()?),
        })
    }

    pub fn link(&self) -> String {
        format!("http://{}{}", self.host, self.path)
    }

    fn authorization(&self, client: &str, redirect: &str, scope: &str) -> Result<Url, Error> {
        let mut url = Url::parse("https://accounts.spotify.com/authorize").map_err(|_| CALLBACK)?;
        url.query_pairs_mut().extend_pairs([
            ("response_type", "code"),
            ("client_id", client),
            ("redirect_uri", redirect),
            ("scope", scope),
            ("state", &self.state),
            ("code_challenge", &challenge(&self.verifier)),
            ("code_challenge_method", "S256"),
            ("show_dialog", "true"),
        ]);
        Ok(url)
    }

    pub async fn receive(self, client: &str) -> Result<Grant, Error> {
        let (grant, mut socket) = self.callback_connection(client, SCOPE).await?;
        reply(&mut socket, "200 OK", "<!doctype html><meta charset=utf-8><title>Vibes</title><script>history.replaceState(null,'','/')</script>Return to the Spotify check in your terminal to check sign-in. You can close this tab.").await;
        Ok(grant)
    }

    pub(crate) async fn callback_connection(
        &self,
        client: &str,
        scope: &str,
    ) -> Result<(Grant, TcpStream), Error> {
        timeout_at(self.deadline, self.listen(client, scope))
            .await
            .map_err(|_| TIMED_OUT)?
    }

    pub(crate) async fn channel(&self, path: &str) -> Result<TcpStream, Error> {
        loop {
            let (mut socket, peer) = self.listener.accept().await.map_err(|_| CALLBACK)?;
            if peer.ip().is_loopback()
                && let Ok(Some(value)) =
                    timeout(Duration::from_secs(2), request(&mut socket, &self.host)).await
                && value.as_str() == path
            {
                return Ok(socket);
            }
            reply(&mut socket, "400 Bad Request", "Invalid request.").await;
        }
    }

    pub(crate) async fn feedback<T>(
        &self,
        prefix: &str,
        parse: fn(&str) -> Option<T>,
    ) -> Result<T, Error> {
        loop {
            let (mut socket, peer) = self.listener.accept().await.map_err(|_| CALLBACK)?;
            if peer.ip().is_loopback()
                && let Ok(Some(value)) =
                    timeout(Duration::from_secs(2), request(&mut socket, &self.host)).await
                && let Some(data) = value.strip_prefix(prefix).and_then(parse)
            {
                reply(&mut socket, "200 OK", "OK").await;
                return Ok(data);
            }
            reply(&mut socket, "400 Bad Request", "Invalid request.").await;
        }
    }

    async fn listen(&self, client: &str, scope: &str) -> Result<(Grant, TcpStream), Error> {
        let redirect = format!("http://{}/callback", self.host);
        let mut launched = false;
        loop {
            let (mut stream, peer) = self.listener.accept().await.map_err(|_| CALLBACK)?;
            if !peer.ip().is_loopback() {
                continue;
            }
            let Ok(Some(path)) =
                timeout(Duration::from_secs(2), request(&mut stream, &self.host)).await
            else {
                continue;
            };
            if !launched && *path == self.path {
                let url = self.authorization(client, &redirect, scope)?;
                launched = reply(
                    &mut stream,
                    &format!("303 See Other\r\nLocation: {url}"),
                    "",
                )
                .await;
            } else if launched && let Some(result) = callback(&path, &self.state) {
                let Ok(code) = result else {
                    reply(&mut stream, "200 OK", "<!doctype html><script>history.replaceState(null,'','/')</script>Sign-in declined. You can close this tab.").await;
                    return Err(DENIED);
                };
                return Ok((
                    Grant {
                        code,
                        verifier: self.verifier.clone(),
                        redirect,
                    },
                    stream,
                ));
            } else {
                reply(
                    &mut stream,
                    "400 Bad Request",
                    "Invalid request. Check the terminal link.",
                )
                .await;
            }
        }
    }
}

pub(crate) async fn reply(stream: &mut TcpStream, status: &str, body: &str) -> bool {
    let response = format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'\r\n\r\n{body}",
        body.len()
    );
    matches!(
        timeout(
            Duration::from_secs(1),
            stream.write_all(response.as_bytes())
        )
        .await,
        Ok(Ok(()))
    )
}

async fn request(socket: &mut TcpStream, host: &str) -> Option<Zeroizing<String>> {
    let mut buf = Zeroizing::new([0u8; 8192]);
    let mut used = 0;
    while !buf[..used].ends_with(b"\r\n\r\n") {
        let n = socket.read(&mut buf[used..]).await.ok()?;
        if n == 0 {
            return None;
        }
        used += n;
    }
    parse_request(&buf[..used], host)
}

fn parse_request(bytes: &[u8], host: &str) -> Option<Zeroizing<String>> {
    let mut headers = [httparse::EMPTY_HEADER; 48];
    let mut req = httparse::Request::new(&mut headers);
    if req.parse(bytes).ok()? != httparse::Status::Complete(bytes.len())
        || req.method != Some("GET")
        || req.version != Some(1)
    {
        return None;
    }
    let mut matched = false;
    for header in req.headers {
        if header.name.eq_ignore_ascii_case("host") {
            if matched || header.value != host.as_bytes() {
                return None;
            }
            matched = true;
        } else if header.name.eq_ignore_ascii_case("transfer-encoding")
            || (header.name.eq_ignore_ascii_case("content-length") && header.value != b"0")
        {
            return None;
        }
    }
    matched.then_some(Zeroizing::new(req.path?.to_owned()))
}

fn callback(path: &str, expected: &str) -> Option<Result<Zeroizing<String>, Error>> {
    let query = path.strip_prefix("/callback?")?;
    if query.contains('#') {
        return None;
    }
    let (mut state, mut code, mut denied, mut issuer) = (None, None, false, false);
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "state" if state.is_none() => state = Some(value),
            "code"
                if code.is_none()
                    && !value.is_empty()
                    && value.len() <= 4096
                    && value.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                code = Some(Zeroizing::new(value.into_owned()))
            }
            "error" if !denied && !value.is_empty() => denied = true,
            "iss" if !issuer && value == "https://accounts.spotify.com" => issuer = true,
            "code" | "state" | "error" | "iss" => return None,
            _ => (),
        }
    }
    if state? != expected {
        return None;
    }
    match (code, denied) {
        (Some(code), false) => Some(Ok(code)),
        (None, true) => Some(Err(DENIED)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn pkce_matches_rfc7636() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn reject_ambiguous_or_cross_origin_responses() {
        for path in [
            "/callback?state=x",
            "/callback?code=x",
            "/callback?state=y&code=z",
            "/callback?state=x&code=",
            "/callback?state=x&code=a&code=b",
            "/callback?state=x&st%61te=x&code=a",
            "/callback?state=x&error=x&code=a",
            "/callback?state=x&error=x&error=y",
            "/callback?state=x&code=%0d",
            "/callback?state=x&code=a&iss=https://other",
            "/wrong?state=x&code=a",
        ] {
            assert!(callback(path, "x").is_none());
        }
        let host = "127.0.0.1:8000";
        for input in [
            "GET / HTTP/1.1\r\nHost: localhost:8000\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:8000\r\nhost: evil\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:8000\r\nTransfer-Encoding: chunked\r\n\r\n",
            "POST / HTTP/1.1\r\nHost: 127.0.0.1:8000\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:8000\r\n\r\nbody",
        ] {
            assert!(parse_request(input.as_bytes(), host).is_none());
        }
    }

    async fn get(host: &str, path: &str) -> String {
        let mut socket = TcpStream::connect(host).await.unwrap();
        socket
            .write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut message = String::new();
        socket.read_to_string(&mut message).await.unwrap();
        message
    }

    // Parallel tests start child processes. A fork can briefly hold a copy of
    // the listening socket until exec closes it. Require an actual refusal.
    async fn assert_listener_closed(host: &str) {
        timeout(Duration::from_millis(200), async {
            loop {
                match TcpStream::connect(host).await {
                    Err(error) => {
                        assert_eq!(error.kind(), std::io::ErrorKind::ConnectionRefused);
                        return;
                    }
                    Ok(stream) => drop(stream),
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("callback listener remained reachable");
    }

    #[tokio::test]
    async fn only_one_launch_and_exchange_and_no_secret_in_browser_response() {
        let attempt = Attempt::start().await.unwrap();
        let host = attempt.host.clone();
        let path = attempt.path.clone();
        let state = attempt.state.clone();
        let verifier = attempt.verifier.clone();
        assert_eq!(verifier.len(), 43);
        assert_ne!(attempt.path, format!("/{state}"));
        let client = "0123456789abcdef0123456789abcdef";
        let browser = async {
            assert!(
                get(&host, &format!("/callback?state={state}&code=x"))
                    .await
                    .starts_with("HTTP/1.1 400")
            );
            let redirect = get(&host, &path).await;
            assert!(redirect.starts_with("HTTP/1.1 303"));
            assert!(!redirect.contains("PRIVATE") && !redirect.contains(verifier.as_str()));
            let target = Url::parse(
                redirect
                    .lines()
                    .nth(1)
                    .unwrap()
                    .strip_prefix("Location: ")
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(
                target.origin().ascii_serialization(),
                "https://accounts.spotify.com"
            );
            let query: HashMap<_, _> = target.query_pairs().collect();
            assert_eq!(query["scope"], SCOPE);
            assert_eq!(query["redirect_uri"], format!("http://{host}/callback"));
            assert_eq!(query["state"], state);
            assert_eq!(query["code_challenge"], challenge(&verifier));
            assert_eq!(query["code_challenge_method"], "S256");
            assert_eq!(query["client_id"], client);
            assert_eq!(query["show_dialog"], "true");
            assert_eq!(target.path(), "/authorize");
            assert!(get(&host, &path).await.starts_with("HTTP/1.1 400"));
            assert!(
                get(&host, "/callback?state=wrong&code=x")
                    .await
                    .starts_with("HTTP/1.1 400")
            );
            let page = get(
                &host,
                &format!("/callback?code=PRIVATE%2Btest&state={state}&scope=read"),
            )
            .await;
            assert!(page.starts_with("HTTP/1.1 200") && page.contains("no-store"));
            assert!(!page.contains("PRIVATE") && !page.contains(&state));
        };
        let (grant, ()) = tokio::join!(attempt.receive(client), browser);
        assert_eq!(*grant.unwrap().code, "PRIVATE+test");
        assert_listener_closed(&host).await;
    }

    #[tokio::test]
    async fn denial_and_deadline_close_the_listener() {
        let attempt = Attempt::start().await.unwrap();
        let host = attempt.host.clone();
        let path = attempt.path.clone();
        let state = attempt.state.clone();
        let client = "0123456789abcdef0123456789abcdef";
        let (result, ()) = tokio::join!(attempt.receive(client), async {
            get(&host, &path).await;
            get(
                &host,
                &format!("/callback?error=access_denied&state={state}"),
            )
            .await;
        });
        assert!(matches!(result, Err(DENIED)));
        assert_listener_closed(&host).await;
        let mut attempt = Attempt::start().await.unwrap();
        let host = attempt.host.clone();
        assert_ne!(state, attempt.state);
        attempt.deadline = Instant::now();
        assert!(matches!(attempt.receive(client).await, Err(TIMED_OUT)));
        assert_listener_closed(&host).await;
    }
}
