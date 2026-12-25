//! Only the random one-time link can leave this module for the desktop handoff.
#[cfg(test)]
use super::SCOPE;
use super::{Desktop, Error, printable};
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

pub(super) struct Grant {
    pub code: Zeroizing<String>,
    pub verifier: Zeroizing<String>,
    pub redirect: String,
}

/// Constructed only from a bound listener and its random launch path.
pub(super) struct SignInLink(String);

impl SignInLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn random() -> Result<String, Error> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    SystemRandom::new()
        .fill(&mut *bytes)
        .map_err(|_| Error::Callback)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes.as_slice()))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()))
}

pub(super) struct Attempt {
    scope: &'static str,
    remember: bool,
    listener: TcpListener,
    deadline: Instant,
    host: String,
    path: String,
    state: String,
    verifier: Zeroizing<String>,
}

impl Attempt {
    pub async fn start(scope: &'static str, remember: bool) -> Result<Self, Error> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| Error::Callback)?;
        Ok(Self {
            scope,
            remember,
            host: listener
                .local_addr()
                .map_err(|_| Error::Callback)?
                .to_string(),
            listener,
            deadline: Instant::now() + Duration::from_secs(120),
            path: format!("/{}", random()?),
            state: random()?,
            verifier: Zeroizing::new(random()?),
        })
    }

    pub fn link(&self) -> SignInLink {
        SignInLink(format!("http://{}{}", self.host, self.path))
    }

    fn authorization(&self, client: &Desktop, redirect: &str) -> Result<Url, Error> {
        let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth")
            .map_err(|_| Error::Callback)?;
        url.query_pairs_mut().extend_pairs([
            ("hl", "en"),
            ("response_type", "code"),
            ("client_id", &client.client_id),
            ("redirect_uri", redirect),
            ("scope", self.scope),
            ("state", &self.state),
            ("code_challenge", &challenge(&self.verifier)),
            ("code_challenge_method", "S256"),
            (
                "access_type",
                if self.remember { "offline" } else { "online" },
            ),
            (
                "prompt",
                if self.remember {
                    "consent select_account"
                } else {
                    "select_account"
                },
            ),
        ]);
        Ok(url)
    }

    pub async fn receive(
        self,
        client: &Desktop,
        redirected: &tokio::sync::Notify,
    ) -> Result<Grant, Error> {
        timeout_at(self.deadline, self.listen(client, redirected))
            .await
            .map_err(|_| Error::TimedOut)?
    }

    async fn listen(
        self,
        client: &Desktop,
        redirected: &tokio::sync::Notify,
    ) -> Result<Grant, Error> {
        let redirect = format!("http://{}/", self.host);
        let mut launched = false;
        loop {
            let (mut stream, peer) = self.listener.accept().await.map_err(|_| Error::Callback)?;
            if !peer.ip().is_loopback() {
                continue;
            }
            let Ok(Some(path)) =
                timeout(Duration::from_secs(2), request(&mut stream, &self.host)).await
            else {
                continue;
            };
            if !launched && *path == self.path {
                let url = self.authorization(client, &redirect)?;
                launched = reply(
                    &mut stream,
                    &format!("303 See Other\r\nLocation: {url}"),
                    "",
                )
                .await;
                if launched {
                    redirected.notify_one();
                }
            } else if launched && let Some(result) = callback(&path, &self.state) {
                // Remove the authorization query from the active history entry where supported.
                reply(&mut stream, "200 OK", "<!doctype html><meta charset=utf-8><title>Vibes</title><script>history.replaceState(null,'','/')</script>Return to Vibes in your terminal to check sign-in. You can close this tab.").await;
                return Ok(Grant {
                    code: result?,
                    verifier: self.verifier,
                    redirect,
                });
            } else {
                reply(
                    &mut stream,
                    "400 Bad Request",
                    "Invalid request. Check the link in Vibes.",
                )
                .await;
            }
        }
    }
}

async fn reply(stream: &mut TcpStream, status: &str, body: &str) -> bool {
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
    let query = path.strip_prefix("/?")?;
    if query.contains('#') {
        return None;
    }
    let (mut state, mut code, mut denied, mut issuer) = (None, None, false, false);
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "state" if state.is_none() => state = Some(value),
            "code" if code.is_none() && printable(&value, 4096) => {
                code = Some(Zeroizing::new(value.into_owned()))
            }
            "error" if !denied && !value.is_empty() => denied = true,
            "iss" if !issuer && value == "https://accounts.google.com" => issuer = true,
            "code" | "state" | "error" | "iss" => return None,
            _ => (),
        }
    }
    if state? != expected {
        return None;
    }
    match (code, denied) {
        (Some(code), false) => Some(Ok(code)),
        (None, true) => Some(Err(Error::Denied)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn client() -> Desktop {
        Desktop {
            client_id: "sample.apps.googleusercontent.com".into(),
            client_secret: Some("PRIVATE".into()),
        }
    }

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
            "/?state=x",
            "/?code=x",
            "/?state=y&code=z",
            "/?state=x&code=",
            "/?state=x&code=a&code=b",
            "/?state=x&st%61te=x&code=a",
            "/?state=x&error=x&code=a",
            "/?state=x&error=x&error=y",
            "/?state=x&code=%0d",
            "/?state=x&code=a&iss=https://other",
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
    async fn persistent_access_is_requested_only_when_opted_in() {
        let attempt = Attempt::start(SCOPE, true).await.unwrap();
        let url = attempt
            .authorization(&client(), "http://127.0.0.1:8000/")
            .unwrap();
        let query = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(query["access_type"], "offline");
        assert_eq!(query["hl"], "en");
        assert_eq!(query["prompt"], "consent select_account");
        assert_eq!(query["scope"], SCOPE);
        assert_eq!(query["code_challenge_method"], "S256");
    }

    #[tokio::test]
    async fn only_one_launch_and_exchange_and_no_secret_in_browser_response() {
        let attempt = Attempt::start(SCOPE, false).await.unwrap();
        let redirected = tokio::sync::Notify::new();
        let host = attempt.host.clone();
        let path = attempt.path.clone();
        let state = attempt.state.clone();
        let verifier = attempt.verifier.clone();
        assert_eq!(verifier.len(), 43);
        assert_ne!(attempt.path, format!("/{state}"));
        let client = client();
        let browser = async {
            assert!(
                get(&host, &format!("/?state={state}&code=x"))
                    .await
                    .starts_with("HTTP/1.1 400")
            );
            let redirect = get(&host, &path).await;
            assert!(redirect.starts_with("HTTP/1.1 303"));
            timeout(Duration::from_secs(1), redirected.notified())
                .await
                .unwrap();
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
                "https://accounts.google.com"
            );
            let query: HashMap<_, _> = target.query_pairs().collect();
            assert_eq!(query["scope"], SCOPE);
            assert_eq!(query["redirect_uri"], format!("http://{host}/"));
            assert_eq!(query["state"], state);
            assert_eq!(query["code_challenge"], challenge(&verifier));
            assert_eq!(query["code_challenge_method"], "S256");
            assert_eq!(query["access_type"], "online");
            assert!(get(&host, &path).await.starts_with("HTTP/1.1 400"));
            assert!(
                get(&host, "/?state=wrong&code=x")
                    .await
                    .starts_with("HTTP/1.1 400")
            );
            let page = get(
                &host,
                &format!("/?code=PRIVATE%2Btest&state={state}&scope=read"),
            )
            .await;
            assert!(page.starts_with("HTTP/1.1 200") && page.contains("no-store"));
            assert!(!page.contains("PRIVATE") && !page.contains(&state));
        };
        let (grant, ()) = tokio::join!(attempt.receive(&client, &redirected), browser);
        assert_eq!(*grant.unwrap().code, "PRIVATE+test");
        assert_listener_closed(&host).await;
    }

    #[tokio::test]
    async fn denial_and_deadline_close_the_listener() {
        let redirected = tokio::sync::Notify::new();
        let attempt = Attempt::start(SCOPE, false).await.unwrap();
        let host = attempt.host.clone();
        let path = attempt.path.clone();
        let state = attempt.state.clone();
        let client = client();
        let (result, ()) = tokio::join!(attempt.receive(&client, &redirected), async {
            get(&host, &path).await;
            get(&host, &format!("/?error=access_denied&state={state}")).await;
        });
        assert!(matches!(result, Err(Error::Denied)));
        assert_listener_closed(&host).await;
        let mut attempt = Attempt::start(SCOPE, false).await.unwrap();
        let host = attempt.host.clone();
        assert_ne!(state, attempt.state);
        attempt.deadline = Instant::now();
        assert!(matches!(
            attempt.receive(&client, &redirected).await,
            Err(Error::TimedOut)
        ));
        assert_listener_closed(&host).await;
    }
}
