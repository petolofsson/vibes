//! Request a new sign-in window without putting the one-time link in argv.
use super::{Duration, SignInLink, local_bus};
use crate::youtube::direct::trusted;
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

fn executable(desktop: &str) -> Option<&'static str> {
    // Desktop IDs are data. Never execute an Exec entry or a configured command.
    Some(match desktop {
        "firefox.desktop" => "/usr/bin/firefox",
        "firefox-esr.desktop" => "/usr/bin/firefox-esr",
        "google-chrome.desktop" => "/usr/bin/google-chrome-stable",
        "chromium.desktop" => "/usr/bin/chromium",
        "chromium-browser.desktop" => "/usr/bin/chromium-browser",
        "brave-browser.desktop" => "/usr/bin/brave-browser",
        "brave.desktop" => "/usr/bin/brave",
        "microsoft-edge.desktop" => "/usr/bin/microsoft-edge",
        "microsoft-edge-stable.desktop" => "/usr/bin/microsoft-edge-stable",
        "vivaldi-stable.desktop" => "/usr/bin/vivaldi-stable",
        "vivaldi.desktop" => "/usr/bin/vivaldi",
        _ => return None,
    })
}

fn system_command(path: &str) -> Option<Command> {
    let target = fs::canonicalize(path).ok()?;
    if !trusted(&target) {
        return None;
    }
    let mut command = Command::new(path);
    command
        .current_dir("/")
        .env("PATH", "/usr/bin:/bin")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Some(command)
}

async fn default_browser() -> Option<Command> {
    let mut query = system_command("/usr/bin/xdg-settings")?;
    let mut child = query
        .args(["get", "default-web-browser"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut id = String::new();
    child
        .stdout
        .take()?
        .take(129)
        .read_to_string(&mut id)
        .await
        .ok()?;
    if id.len() > 128 || !child.wait().await.ok()?.success() {
        return None;
    }
    system_command(executable(id.trim())?)
}

pub(in crate::youtube::external) struct Page(PathBuf);

impl Drop for Page {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Page {
    fn create(runtime: &Path, link: &SignInLink) -> Option<Self> {
        let mut nonce = [0; 16];
        SystemRandom::new().fill(&mut nonce).ok()?;
        let path = runtime.join(format!("vibes-{:032x}.html", u128::from_be_bytes(nonce)));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .ok()?;
        let page = Self(path);
        // SignInLink is strictly a numeric loopback origin and a base64url path.
        write!(file, r#"<!doctype html><meta charset="utf-8"><meta name="referrer" content="no-referrer"><meta http-equiv="refresh" content="0;url={}"><title>vibes</title>Opening Google sign-in…"#, link.as_str()).ok()?;
        Some(page)
    }
}

async fn launch(mut command: Command, page: Page) -> Option<Page> {
    let url = url::Url::from_file_path(&page.0).ok()?;
    let mut child = command.args(["--new-window", url.as_str()]).spawn().ok()?;
    // A cold browser can outlive vibes. Only retry on a definite early failure.
    if let Ok(Ok(status)) = timeout(Duration::from_millis(300), child.wait()).await
        && !status.success()
    {
        return None;
    }
    Some(page)
}

pub(in crate::youtube::external) async fn new_window(link: &SignInLink) -> Option<Page> {
    // local_bus verifies a local graphical session and private /run/user/<uid>.
    local_bus()?;
    let browser = timeout(Duration::from_secs(1), default_browser())
        .await
        .ok()??;
    let runtime = format!("/run/user/{}", rustix::process::geteuid().as_raw());
    launch(browser, Page::create(Path::new(&runtime), link)?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::youtube::callback::Attempt;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn only_known_native_desktop_ids_select_a_browser() {
        for (id, name) in [
            ("firefox", "firefox"),
            ("firefox-esr", "firefox-esr"),
            ("google-chrome", "google-chrome-stable"),
            ("chromium", "chromium"),
            ("chromium-browser", "chromium-browser"),
            ("brave-browser", "brave-browser"),
            ("brave", "brave"),
            ("microsoft-edge", "microsoft-edge"),
            ("microsoft-edge-stable", "microsoft-edge-stable"),
            ("vivaldi", "vivaldi"),
            ("vivaldi-stable", "vivaldi-stable"),
        ] {
            assert_eq!(
                executable(&format!("{id}.desktop")).unwrap(),
                format!("/usr/bin/{name}")
            );
        }
        for other in [
            "",
            "org.mozilla.firefox.desktop",
            "firefox_firefox.desktop",
            "other.desktop",
            "/tmp/firefox.desktop",
            "firefox.desktop\nother.desktop",
            "firefox.desktop;cmd",
        ] {
            assert_eq!(executable(other), None);
        }
    }

    #[tokio::test]
    async fn private_page_keeps_the_link_out_of_browser_arguments() {
        let temp = tempfile::tempdir().unwrap();
        let attempt = Attempt::start("test", false).await.unwrap();
        let link = attempt.link();
        let page = Page::create(temp.path(), &link).unwrap();
        assert_eq!(page.0.metadata().unwrap().mode() & 0o777, 0o600);
        let html = fs::read_to_string(&page.0).unwrap();
        assert!(html.contains(&format!("content=\"0;url={}\"", link.as_str())));
        assert!(!html.contains("accounts.google.com"));
        let args = temp.path().join("args");
        let mut fake = Command::new("/usr/bin/printf");
        fake.arg("%s\\n").stdout(fs::File::create(&args).unwrap());
        let opened = launch(fake, page).await.unwrap();
        let argv = fs::read_to_string(args).unwrap();
        assert_eq!(
            argv,
            format!(
                "--new-window\n{}\n",
                url::Url::from_file_path(&opened.0).unwrap()
            )
        );
        assert!(!argv.contains(link.as_str()));
        let path = opened.0.clone();
        assert!(path.exists());
        drop(opened);
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn browser_failure_releases_page_for_portal_fallback() {
        let temp = tempfile::tempdir().unwrap();
        let attempt = Attempt::start("test", false).await.unwrap();
        let link = attempt.link();
        assert!(Page::create(&temp.path().join("missing"), &link).is_none());
        for cmd in [
            Command::new(temp.path().join("missing")),
            Command::new("/usr/bin/false"),
        ] {
            let page = Page::create(temp.path(), &link).unwrap();
            let path = page.0.clone();
            assert!(launch(cmd, page).await.is_none());
            assert!(!path.exists());
        }
    }
}
