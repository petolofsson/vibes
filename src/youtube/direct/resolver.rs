//! Select yt-dlp before providing any track input.
use super::{CANCELLED, command, oneshot, output, startup, streams::Installation, trusted};
use std::{io, os::unix::fs::MetadataExt, path::PathBuf, time::Duration};

pub(super) const VERSION: &str = "2026.12.06";
pub(super) const WRONG_VERSION: &str = "Need yt-dlp 2026.12.06";
const UNAVAILABLE: &str = "Resolver unavailable";
pub(super) const LINK_TEMPLATE: &str = "%(available_at|0)s\t%(url)s";

// A signed link may be valid only after the selected format's start time.
// Wait before publishing it to either the foreground or the preload cache.
pub(super) async fn ready_url(
    reply: &str,
    now: Duration,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<super::Url, super::PlayError> {
    let invalid = ("invalid_link", "Unsupported stream address");
    let (stamp, address) = reply.split_once('\t').ok_or(invalid)?;
    let url = super::media_url(address).map_err(|_| invalid)?;
    let available = stamp
        .parse::<f64>()
        .ok()
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or(invalid)?;
    let delay = available.saturating_sub(now);
    if delay > Duration::from_secs(30) {
        return Err(("availability_delay", "Audio not ready. Try later"));
    }
    if !delay.is_zero() {
        super::log::timing("availability_wait");
        tokio::select! {
            biased;
            _ = cancel => return Err(super::CANCELLED_LOOKUP),
            _ = tokio::time::sleep(delay) => (),
        }
    }
    Ok(url)
}

fn paths() -> impl Iterator<Item = PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    std::iter::once(PathBuf::from("/usr/bin/yt-dlp"))
        .chain(home.map(|h| h.join(".local/share/uv/tools/ytm-player/bin/yt-dlp")))
}

pub(crate) fn available() -> bool {
    paths().any(|path| trusted(&path))
}

fn installation(path: PathBuf) -> Option<Installation> {
    if !trusted(&path) {
        return None;
    }
    let info = path.symlink_metadata().ok()?;
    Some((
        path,
        info.dev(),
        info.ino(),
        info.ctime(),
        info.ctime_nsec(),
    ))
}

async fn choose(
    paths: Vec<PathBuf>,
    cached: Option<&Installation>,
    cancel: &mut oneshot::Receiver<()>,
    inspect: fn(PathBuf) -> Option<Installation>,
) -> Result<Installation, &'static str> {
    let inspect_path = async |path, stop: &mut oneshot::Receiver<()>| {
        tokio::select! {
            biased;
            _ = stop => Err(CANCELLED),
            result = startup(move || Ok(inspect(path))) => result.map_err(|_| UNAVAILABLE),
        }
    };
    // An unchanged second installation should not cost an extra probe per song.
    if let Some(previous) = cached
        && paths.contains(&previous.0)
        && inspect_path(previous.0.clone(), cancel).await?.as_ref() == Some(previous)
    {
        return Ok(previous.clone());
    }
    let mut error = UNAVAILABLE;
    for path in paths {
        let Some(candidate) = inspect_path(path, cancel).await? else {
            continue;
        };
        let mut cmd = command(&candidate.0);
        cmd.arg("--version");
        match output(cmd, "", cancel).await {
            Ok(reply) if reply.trim() == VERSION => {
                // A package update during the probe invalidates its answer.
                let current = inspect_path(candidate.0.clone(), cancel).await?;
                if current.as_ref() == Some(&candidate) {
                    return Ok(candidate);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(CANCELLED),
            Ok(_) => error = WRONG_VERSION,
            Err(_) => (),
        }
    }
    Err(error)
}

pub(super) async fn select(
    cached: Option<&Installation>,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<Installation, &'static str> {
    choose(paths().collect(), cached, cancel, installation).await
}

pub(in crate::youtube) async fn preflight() -> Result<(), &'static str> {
    let (_hold, mut cancel) = oneshot::channel();
    select(None, &mut cancel).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    #[tokio::test(start_paused = true)]
    async fn future_links_wait_before_use_and_skip_cancels_the_wait() {
        let address = "https://rr1.example.googlevideo.com/videoplayback?id=1";
        let now = Duration::from_secs(100);
        let (stop, mut cancel) = oneshot::channel();
        let start = tokio::time::Instant::now();
        for stamp in ["0", "99", "100"] {
            let reply = format!("{stamp}\t{address}\n");
            assert_eq!(
                ready_url(&reply, now, &mut cancel).await.unwrap().as_str(),
                address
            );
        }
        for stamp in ["", "-1", "inf", "NaN", "130.1", "bad", "1\t2"] {
            let reply = format!("{stamp}\t{address}\n");
            assert!(ready_url(&reply, now, &mut cancel).await.is_err());
        }
        assert_eq!(start.elapsed(), Duration::ZERO);
        let reply = format!("105.5\t{address}\n");
        ready_url(&reply, now, &mut cancel).await.unwrap();
        assert_eq!(start.elapsed(), Duration::from_millis(5500));
        let wait = ready_url(&reply, now, &mut cancel);
        tokio::pin!(wait);
        assert!(
            tokio::time::timeout(Duration::from_secs(1), &mut wait)
                .await
                .is_err()
        );
        stop.send(()).unwrap();
        assert_eq!(wait.await, Err(super::super::CANCELLED_LOOKUP));
        assert_eq!(start.elapsed(), Duration::from_millis(6500));
    }

    #[tokio::test]
    #[ignore = "requires pinned yt-dlp, synthetic metadata only"]
    async fn prefer_untried_formats() {
        use super::super::{Preferred, TrackId, streams::Links, transfer::Error::Denied};
        let (_hold, mut cancel) = tokio::sync::oneshot::channel();
        let installation = select(None, &mut cancel).await.unwrap();
        let id = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let mut links = Links::default();
        let metadata = r#"{"id":"test","title":"test","formats":[
            {"format_id":"251-1","url":"https://example.invalid/251.webm","acodec":"opus","vcodec":"none","abr":160,"available_at":105.5},
            {"format_id":"250","url":"https://example.invalid/250.webm","acodec":"opus","vcodec":"none","abr":70}
        ]}"#;
        let both = metadata.replacen(
            '[',
            r#"[{"format_id":"140","url":"https://example.invalid/140.m4a","acodec":"aac","vcodec":"none","abr":128},"#,
            1,
        );
        for (formats, saver, denied, expected) in [
            (metadata, false, None, "251.webm"),
            (metadata, false, Some(251), "250.webm"),
            (both.as_str(), false, None, "140.m4a"),
            (both.as_str(), false, Some(140), "250.webm"),
            (metadata, false, Some(250), "251.webm"),
            (metadata, true, Some(251), "250.webm"),
        ] {
            links.saver = saver;
            if let Some(tag) = denied {
                links.reject(&id, Denied(Preferred::M4a, Some(tag)));
            }
            let mut cmd = command(&installation.0);
            cmd.args([
                "--simulate",
                "--no-check-formats",
                "--load-info-json",
                "-",
                "--print",
                LINK_TEMPLATE,
                "--format",
                &links.selector(&id, Preferred::M4a),
            ]);
            let result = output(cmd, formats, &mut cancel).await.unwrap();
            let stamp = if expected == "251.webm" { "105.5" } else { "0" };
            assert_eq!(
                result.trim(),
                format!("{stamp}\thttps://example.invalid/{expected}")
            );
        }
    }

    // Test executables live under a temporary directory, outside the trusted roots.
    fn fixture(path: PathBuf) -> Option<Installation> {
        let info = path.symlink_metadata().ok()?;
        info.is_file().then(|| {
            (
                path,
                info.dev(),
                info.ino(),
                info.ctime(),
                info.ctime_nsec(),
            )
        })
    }

    fn helper(path: &Path, version: &str) {
        fs::write(
            path,
            format!(
                r#"#!/bin/sh
for last do :; done
[ "$last" = --version ] || exit 1
if read -r line; then exit 1; fi
echo probe >> "$0.calls"
echo '{version}'
"#
            ),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[tokio::test]
    async fn skips_mismatch_and_reuses_only_an_unchanged_choice() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        helper(&first, "2026.12.12");
        helper(&second, VERSION);
        let paths = vec![first.clone(), second.clone()];
        let (_hold, mut cancel) = oneshot::channel();
        let selected = choose(paths.clone(), None, &mut cancel, fixture)
            .await
            .unwrap();
        assert_eq!(selected.0, second);
        assert_eq!(
            choose(paths.clone(), Some(&selected), &mut cancel, fixture).await,
            Ok(selected.clone())
        );
        for name in ["first.calls", "second.calls"] {
            assert_eq!(
                fs::read_to_string(dir.path().join(name)).unwrap(),
                "probe\n"
            );
        }
        let replacement = dir.path().join("replacement");
        helper(&replacement, "2026.12.06-extra");
        fs::rename(replacement, second).unwrap();
        assert_eq!(
            choose(paths, Some(&selected), &mut cancel, fixture).await,
            Err(WRONG_VERSION)
        );
    }

    #[tokio::test]
    async fn first_match_wins_and_cancellation_stops_probes() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        helper(&first, VERSION);
        helper(&second, VERSION);
        let paths = vec![first.clone(), second];
        let (stop, mut cancel) = oneshot::channel();
        assert_eq!(
            choose(paths.clone(), None, &mut cancel, fixture)
                .await
                .unwrap()
                .0,
            first
        );
        assert!(!dir.path().join("second.calls").exists());
        drop(stop);
        assert_eq!(
            choose(paths, None, &mut cancel, fixture).await,
            Err(CANCELLED)
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("first.calls")).unwrap(),
            "probe\n"
        );
    }

    #[tokio::test]
    async fn executable_changed_during_probe_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper");
        helper(&path, VERSION);
        let script = fs::read_to_string(&path).unwrap().replace(
            "echo probe",
            "/bin/mv \"$0\" \"$0.old\" || exit 1\necho probe",
        );
        fs::write(&path, script).unwrap();
        let (_hold, mut cancel) = oneshot::channel();
        assert_eq!(
            choose(vec![path], None, &mut cancel, fixture).await,
            Err(UNAVAILABLE)
        );
        assert!(dir.path().join("helper.old").exists());
    }

    #[tokio::test]
    async fn untrusted_executable_cannot_use_an_old_version_check() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper");
        helper(&path, VERSION);
        let cached = fixture(path.clone()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o777)).unwrap();
        let (_hold, mut cancel) = oneshot::channel();
        assert_eq!(
            choose(vec![path], Some(&cached), &mut cancel, installation).await,
            Err(UNAVAILABLE)
        );
        assert!(!dir.path().join("helper.calls").exists());
    }
}
