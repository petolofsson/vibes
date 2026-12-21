//! Dedicated browser player. Only the authenticated callback receives the SDK grant.
//! Browser feedback is restricted to fixed states, sequence numbers and timings.
use super::*;
use crate::{Attempt, oauth};
use base64::{Engine, engine::general_purpose::STANDARD};
use tokio::{io::AsyncWriteExt, net::TcpStream};

pub const STREAM_SCOPE: &str =
    "playlist-read-private streaming user-modify-playback-state user-read-email user-read-private";
const CLOSED: Error = Error("Browser disconnected. Close the tab and restart the test.");

pub struct StreamTest {
    channel: TcpStream,
    expires: Instant,
    catalog: Option<catalog::Catalog>,
    reports: tokio::sync::mpsc::Receiver<Report>,
    listener: tokio::task::JoinHandle<()>,
}

impl Drop for StreamTest {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

pub struct Command<'a> {
    pub seq: u64,
    pub generation: u64,
    pub track: Option<&'a str>,
    pub seek: u64,
    pub seconds: u32,
    pub paused: bool,
    pub volume: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    Playing,
    Paused,
    Ended,
    Failed,
}

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub seq: u64,
    pub state: State,
    pub seconds: u32,
    pub duration: u32,
}

impl Report {
    fn parse(value: &str) -> Option<Self> {
        if value.len() > 64 {
            return None;
        }
        let mut parts = value.split('/');
        let seq = parts.next()?.parse().ok()?;
        let state = match parts.next()? {
            "ready" if seq == 0 => State::Ready,
            "playing" => State::Playing,
            "paused" => State::Paused,
            "ended" => State::Ended,
            "failed" => State::Failed,
            _ => return None,
        };
        let seconds = parts.next()?.parse().ok()?;
        let duration = parts.next()?.parse().ok()?;
        (parts.next().is_none() && seconds <= duration && duration <= 86400).then_some(Self {
            seq,
            state,
            seconds,
            duration,
        })
    }
}

impl StreamTest {
    pub async fn connect(attempt: Attempt, id: &str) -> Result<Self> {
        let (grant, mut socket) = attempt.callback_connection(id, STREAM_SCOPE).await?;
        let start = Instant::now();
        let exchange = Request::Exchange(id, &grant).send(&mut None).await;
        let session = match exchange.and_then(|reply| match reply {
            Reply::Data(raw) => Session::accept_scopes(&raw, start, STREAM_SCOPE),
            Reply::Notice(_) => Err(AUTH),
        }) {
            Ok(session) => session,
            Err(error) => {
                oauth::reply(&mut socket,"200 OK","<!doctype html><script>history.replaceState(null,'','/')</script>Sign-in failed. Close this tab and check the terminal.").await;
                return Err(error);
            }
        };
        Self::serve(attempt, socket, session).await
    }

    async fn serve(attempt: Attempt, mut socket: TcpStream, session: Session) -> Result<Self> {
        let path = format!("/{}", oauth::random()?);
        let nonce = oauth::random()?;
        let feedback = format!("/{}/", oauth::random()?);
        let expires = session.expires;
        let remaining = expires
            .saturating_duration_since(Instant::now())
            .as_millis();
        let template = include_str!("player.html")
            .replace("@NONCE@", &nonce)
            .replace("@FEEDBACK@", &feedback)
            .replace("@CHANNEL@", &path)
            .replace("@TTL@", &remaining.to_string())
            .replace(
                "@LOGO@",
                &STANDARD.encode(include_bytes!("Full_Logo_White_RGB.svg")),
            );
        let token = Zeroizing::new(STANDARD.encode(session.token.as_bytes()));
        let body = Zeroizing::new(template.replace("@ACCESS@", &token));

        let header = format!(
            concat!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\n",
                "Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n",
                "X-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; ",
                "script-src 'nonce-{}' https://sdk.scdn.co; style-src 'unsafe-inline'; ",
                "connect-src 'self' https://*.spotify.com wss://*.spotify.com https://*.scdn.co https://*.spotifycdn.com; ",
                "img-src data: https://i.scdn.co; frame-src https://sdk.scdn.co https://*.spotify.com; ",
                "media-src blob: https://*.scdn.co https://*.spotifycdn.com; ",
                "base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\r\n"
            ),
            body.len(),
            nonce
        );
        write(&mut socket, header.as_bytes()).await?;
        write(&mut socket, body.as_bytes()).await?;
        drop(socket);
        drop(body);
        drop(token);
        let mut channel = timeout(Duration::from_secs(30), attempt.channel(&path))
            .await
            .map_err(|_| CLOSED)??;

        write(&mut channel,b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\nready\n").await?;
        let (tx, reports) = tokio::sync::mpsc::channel(8);
        let listener = tokio::spawn(async move {
            while let Ok(report) = attempt.feedback(&feedback, Report::parse).await {
                if tx.send(report).await.is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            channel,
            expires,
            catalog: Some(catalog::Catalog(session)),
            reports,
            listener,
        })
    }

    pub fn expires(&self) -> Instant {
        self.expires
    }

    pub fn take_catalog(&mut self) -> Option<catalog::Catalog> {
        self.catalog.take()
    }

    pub async fn receive(&mut self) -> Result<Report> {
        let mut byte = [0];
        tokio::select! {
            _=tokio::time::sleep_until(self.expires)=>Err(EXPIRED),
            _=self.channel.peek(&mut byte)=>Err(CLOSED),
            message=self.reports.recv()=>message.ok_or(CLOSED),
        }
    }

    pub async fn send(&mut self, cmd: Command<'_>) -> Result<()> {
        if Instant::now() >= self.expires {
            return Err(EXPIRED);
        }
        if cmd.track.is_some_and(|id| !valid_id(id)) || cmd.volume > 100 {
            return Err(BAD);
        }
        let mut line = serde_json::json!({
            "seq":cmd.seq,"generation":cmd.generation,"track":cmd.track,"seek":cmd.seek,
            "seconds":cmd.seconds,"paused":cmd.paused,"volume":cmd.volume
        })
        .to_string();
        line.push('\n');
        write(&mut self.channel, line.as_bytes()).await
    }
}

async fn write(socket: &mut TcpStream, data: &[u8]) -> Result<()> {
    timeout(Duration::from_secs(3), socket.write_all(data))
        .await
        .map_err(|_| CLOSED)?
        .map_err(|_| CLOSED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn read_and_playback_grants_cannot_be_substituted() {
        for scope in [
            SCOPE,
            STREAM_SCOPE,
            connect::CONNECT_SCOPE,
            "streaming",
            "streaming user-modify-playback-state user-read-email user-read-private",
        ] {
            let raw = serde_json::to_vec(&serde_json::json!({
                "token_type":"Bearer","access_token":"fake","scope":scope,"expires_in":3600
            }))
            .unwrap();
            assert_eq!(
                Session::accept(&raw, Instant::now()).is_ok(),
                scope == SCOPE
            );
            assert_eq!(
                Session::accept_scopes(&raw, Instant::now(), STREAM_SCOPE).is_ok(),
                scope == STREAM_SCOPE
            );
            assert_eq!(
                Session::accept_scopes(&raw, Instant::now(), connect::CONNECT_SCOPE).is_ok(),
                scope == connect::CONNECT_SCOPE
            );
        }
    }

    #[tokio::test]
    async fn private_page_player_feedback_and_shutdown() {
        let attempt = Attempt::start().await.unwrap();
        let host = url::Url::parse(&attempt.link())
            .unwrap()
            .authority()
            .to_owned();
        let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut browser = TcpStream::connect(local.local_addr().unwrap())
            .await
            .unwrap();
        let (socket, _) = local.accept().await.unwrap();
        let session = Session {
            token: Zeroizing::new("FAKE".into()),
            expires: Instant::now() + Duration::from_secs(60),
            api: None,
        };
        let server = async {
            let mut player = StreamTest::serve(attempt, socket, session).await.unwrap();
            assert_eq!(player.receive().await.unwrap().state, State::Ready);
            let cmd = || Command {
                seq: 1,
                generation: 1,
                track: Some("1234567890123456789012"),
                seek: 0,
                seconds: 0,
                paused: false,
                volume: 25,
            };
            player.send(cmd()).await.unwrap();
            player.expires = Instant::now();
            assert_eq!(player.send(cmd()).await, Err(EXPIRED));
        };
        let page = async {
            let mut html = String::new();
            browser.read_to_string(&mut html).await.unwrap();
            assert!(html.contains("no-store") && html.contains("frame-ancestors 'none'"));
            assert!(html.contains("atob('RkFLRQ==')") && !html.contains("@ACCESS@"));
            let path = html
                .split("await fetch('/")
                .nth(1)
                .unwrap()
                .split('\'')
                .next()
                .unwrap();
            assert_eq!(path.len(), 43);
            for (route, status) in [("bad", "400"), (path, "200")] {
                let mut client = TcpStream::connect(&host).await.unwrap();
                client
                    .write_all(format!("GET /{route} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
                    .await
                    .unwrap();
                let mut response = String::new();
                if status == "200" {
                    let prefix = html
                        .split("const feedback = '")
                        .nth(1)
                        .unwrap()
                        .split('\'')
                        .next()
                        .unwrap();
                    for (data, code) in [("0/play/0/0", "400"), ("0/ready/0/0", "200")] {
                        let mut feedback = TcpStream::connect(&host).await.unwrap();
                        feedback
                            .write_all(
                                format!("GET {prefix}{data} HTTP/1.1\r\nHost: {host}\r\n\r\n")
                                    .as_bytes(),
                            )
                            .await
                            .unwrap();
                        let mut reply = String::new();
                        feedback.read_to_string(&mut reply).await.unwrap();
                        assert!(reply.starts_with(&format!("HTTP/1.1 {code}")));
                    }
                }
                client.read_to_string(&mut response).await.unwrap();
                assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
                assert!(!response.contains("RkFLRQ=="));
                if status == "200" {
                    assert!(
                        response.contains("ready\n{")
                            && response.contains("1234567890123456789012")
                    );
                }
            }
            tokio::task::yield_now().await;
            assert!(TcpStream::connect(&host).await.is_err());
        };
        timeout(Duration::from_secs(4), async {
            tokio::join!(server, page);
        })
        .await
        .unwrap();
    }
}
