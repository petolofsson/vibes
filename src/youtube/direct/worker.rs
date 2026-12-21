//! Keep one idle extractor per login. An in-flight request owns its process,
//! so cancelling it cannot leave a reply for the next song.
use super::{streams::Installation, *};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, ChildStdout},
};

const SCRIPT: &str = include_str!("worker.py");
const FAILED: PlayError = ("resolver_lookup", "No anonymous audio available");
const TIMEOUT: PlayError = ("resolver_timeout", "Audio resolver timed out");

pub(super) struct Resolver {
    installation: Installation,
    child: Child,
    reader: BufReader<ChildStdout>,
}

impl Resolver {
    async fn start(installation: Installation, script: String) -> io::Result<Self> {
        let path = installation.0.clone();
        let mut child = startup(move || {
            let bin = path.parent().ok_or(INVALID)?;
            let python = bin.join(if bin == Path::new("/usr/bin") {
                "python3"
            } else {
                "python"
            });
            if !trusted_path(bin, true) || !trusted(&python.canonicalize()?) {
                return Err(INVALID.into());
            }
            // Keep the original venv path. The interpreter verifies the module
            // version independently of the already verified CLI entry point.
            isolated(&python)
                .args(["-I", "-B", "-u", "-c", &script, resolver::VERSION])
                .args(OPTIONS)
                .spawn()
        })
        .await?;
        let reader = BufReader::new(child.stdout.take().ok_or(INVALID)?);
        let mut worker = Self {
            installation,
            child,
            reader,
        };
        if worker.line().await?.as_str() != "ready" {
            return Err(INVALID.into());
        }
        Ok(worker)
    }

    async fn line(&mut self) -> io::Result<Zeroizing<String>> {
        let mut line = Zeroizing::new(String::new());
        (&mut self.reader)
            .take(MAX_LINK as u64 + 1)
            .read_line(&mut line)
            .await?;
        if line.len() > MAX_LINK || line.pop() != Some('\n') {
            return Err(INVALID.into());
        }
        Ok(line)
    }

    async fn request(&mut self, id: &TrackId, selector: &str) -> io::Result<Zeroizing<String>> {
        self.child
            .stdin
            .as_mut()
            .ok_or(INVALID)?
            .write_all(format!("{}\t{selector}\n", id.as_str()).as_bytes())
            .await?;
        self.line().await
    }
}

pub(super) async fn warm(installation: Installation, links: &Shared) {
    if let Ok(Ok(worker)) = timeout(
        Duration::from_secs(4),
        Resolver::start(installation, SCRIPT.into()),
    )
    .await
    {
        links.lock().await.worker = Some(worker);
    }
}

pub(super) async fn lookup(
    links: &Shared,
    installation: Installation,
    id: &TrackId,
    selector: &str,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<Zeroizing<String>, PlayError> {
    let mut worker = links
        .lock()
        .await
        .worker
        .take()
        .filter(|w| w.installation == installation);
    if worker
        .as_mut()
        .is_some_and(|w| !matches!(w.child.try_wait(), Ok(None)))
    {
        worker = None;
    }
    if worker.is_none() {
        tokio::select! {
            biased;
            _ = &mut *cancel => return Err(CANCELLED_LOOKUP),
            _ = warm(installation.clone(), links) => {}
        }
        worker = links
            .lock()
            .await
            .worker
            .take()
            .filter(|w| w.installation == installation);
    }
    let Some(mut worker) = worker else {
        // Standalone yt-dlp builds need no importable Python module. Only
        // fall back before a request has been sent to the persistent worker.
        let mut cmd = command(&installation.0);
        cmd.args([
            "--simulate",
            "--format",
            selector,
            "--print",
            resolver::LINK_TEMPLATE,
            "--batch-file",
            "-",
        ]);
        return output(cmd, &format!("{}\n", id.link()), cancel)
            .await
            .map_err(|e| match e.kind() {
                io::ErrorKind::TimedOut => TIMEOUT,
                io::ErrorKind::Interrupted => CANCELLED_LOOKUP,
                _ => FAILED,
            });
    };
    let reply = tokio::select! {
        biased;
        _ = cancel => return Err(CANCELLED_LOOKUP),
        result = timeout(LIMIT, worker.request(id, selector)) => result.map_err(|_| TIMEOUT)?.map_err(|_| FAILED)?,
    };
    match reply.as_str() {
        "limited" => Err(("rate_limited", "Audio rate limited. Try later")),
        "unavailable" => Err(("song_unavailable", "No playable format available")),
        "transient" => Err(TIMEOUT),
        "failed" => Err(FAILED),
        _ => {
            links.lock().await.worker = Some(worker);
            Ok(reply)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires pinned local yt-dlp Python module, synthetic formats only"]
    async fn reuse_extractor() {
        let (_hold, mut cancel) = oneshot::channel();
        let install = resolver::select(None, &mut cancel).await.unwrap();
        let script = SCRIPT.replace("with yt_dlp.YoutubeDL(opts) as ydl:", r#"
def fixture(self, url, download):
    assert not download and self.params['cachedir'] is False
    assert self.params['extractor_args']['youtube']['player_client'] == ['default', 'android']
    assert not self.params['js_runtimes'] and not plugin_dirs.value
    self.calls = getattr(self, 'calls', 0) + 1
    formats = [
      dict(format_id='18', url='https://a.googlevideo.com/videoplayback?itag=18', acodec='aac', vcodec='avc1', ext='mp4'),
      dict(format_id='137', url='https://a.googlevideo.com/videoplayback?itag=137', acodec='none', vcodec='avc1', ext='mp4'),
      dict(format_id='251', url='https://a.googlevideo.com/videoplayback?itag=251', acodec='opus', vcodec='none', ext='webm')]
    for fmt in formats:
        fmt['available_at'] = 1800000000
    return self.process_ie_result(dict(id='test', title='test', formats=formats[:3 if self.calls == 1 else 2]), download=False)
yt_dlp.YoutubeDL.extract_info = fixture
with yt_dlp.YoutubeDL(opts) as ydl:"#);
        assert!(script.contains("extract_info = fixture"));
        let start = std::time::Instant::now();
        let mut worker = Resolver::start(install, script).await.unwrap();
        println!("worker_init_us={}", start.elapsed().as_micros());
        let pid = worker.child.id();
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        for tag in [251, 18, 18, 18, 18, 18] {
            let start = std::time::Instant::now();
            let reply = worker
                .request(&id, &Preferred::Webm.selector(false, ""))
                .await
                .unwrap();
            assert!(reply.starts_with("1800000000\t"));
            assert!(
                reply.ends_with(&format!("?itag={tag}")),
                "unexpected format"
            );
            if tag == 18 {
                println!("worker_warm_us={}", start.elapsed().as_micros());
            }
            assert_eq!(worker.child.id(), pid);
        }
        #[cfg(target_os = "linux")]
        {
            let rss = || {
                let status =
                    std::fs::read_to_string(format!("/proc/{}/status", pid.unwrap())).unwrap();
                status
                    .lines()
                    .find_map(|s| s.strip_prefix("VmRSS:"))
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .parse::<u64>()
                    .unwrap()
            };
            let warm = rss();
            for n in 0..128 {
                let id = TrackId::parse(format!("{n:011}")).unwrap();
                let reply = worker
                    .request(&id, &Preferred::Webm.selector(false, ""))
                    .await
                    .unwrap();
                assert!(reply.ends_with("?itag=18"));
            }
            println!("worker_warm_kib={warm} worker_after_128_kib={}", rss());
        }
    }
}
