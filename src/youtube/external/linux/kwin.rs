//! KDE can activate a specific window even when a terminal cannot supply
//! an input serial. Keep only the IDs of existing sign-in windows.
use super::{Connection, Duration, Instant, PropMap, local_bus, oneshot, owner, prop_cast};

const SERVICE: &str = "org.kde.KWin";
const RUNNER: &str = "org.kde.krunner1";
const CALL: Duration = Duration::from_millis(100);
// KWin 6.8 sends the relevance category as INT32 even though its XML
// advertises UINT32. Decoding the latter silently returns an empty array.
type Match = (String, String, String, i32, f64, PropMap);

struct Handoff {
    bus: Connection,
    kwin: dbus::strings::BusName<'static>,
    previous: Vec<String>,
}

// Keep KRunner queries specific to account pages. "Google" alone also
// returns unrelated Chrome tabs with the browser name in the caption.
const ACCOUNT_LABELS: [&str; 2] = ["Google Account", "Google-konto"];

fn accounts(title: &str) -> bool {
    ACCOUNT_LABELS.iter().any(|label| title.contains(label))
}

fn activation_match(id: &str, title: &str) -> bool {
    // KWin prefixes activation matches with 0_. Other actions include closing
    // a window and switching desktops. Never pass those to Run.
    id.starts_with("0_{") && id.ends_with('}') && accounts(title)
}

fn browser(class: &str) -> bool {
    matches!(
        class.to_ascii_lowercase().as_str(),
        "firefox"
            | "org.mozilla.firefox"
            | "firefox-esr"
            | "librewolf"
            | "zen"
            | "chromium"
            | "chromium-browser"
            | "google-chrome"
            | "google-chrome-stable"
            | "brave-browser"
            | "vivaldi-stable"
            | "microsoft-edge"
    )
}

impl Handoff {
    fn snapshot(bus: Connection) -> Option<Self> {
        let kwin = owner(&bus, SERVICE)?;
        let mut handoff = Self {
            bus,
            kwin,
            previous: Vec::new(),
        };
        handoff.previous = handoff.windows()?;
        Some(handoff)
    }

    fn windows(&self) -> Option<Vec<String>> {
        let runner = self
            .bus
            .with_proxy(self.kwin.clone(), "/WindowsRunner", CALL);
        let mut ids = Vec::new();
        for label in ACCOUNT_LABELS {
            let (matches,): (Vec<Match>,) = runner.method_call(RUNNER, "Match", (label,)).ok()?;
            for (id, title, ..) in matches {
                if activation_match(&id, &title) && !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        Some(ids)
    }

    fn activate(&self, active: impl Fn() -> bool) -> Option<()> {
        // The loopback redirect precedes the browser's page title change.
        for delay in [100, 150, 250, 400, 600, 800] {
            std::thread::sleep(Duration::from_millis(delay));
            if !active() {
                return None;
            }
            let mut ids = self.windows()?;
            ids.retain(|id| !self.previous.contains(id));
            if ids.is_empty() {
                continue;
            }
            let [id] = ids.as_slice() else { return None };
            let wm = self.bus.with_proxy(self.kwin.clone(), "/KWin", CALL);
            let (info,): (PropMap,) = wm.method_call(SERVICE, "getWindowInfo", (&id[2..],)).ok()?;
            if !browser(prop_cast::<String>(&info, "resourceClass")?)
                || !accounts(prop_cast::<String>(&info, "caption")?)
                || !active()
            {
                return None;
            }
            let runner = self
                .bus
                .with_proxy(self.kwin.clone(), "/WindowsRunner", CALL);
            return runner.method_call(RUNNER, "Run", (id, "")).ok();
        }
        None
    }
}

pub(in crate::youtube::external) async fn prepare() -> impl Future<Output = ()> {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("KDE"))
    });
    let handoff = if kde && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let snapshot = tokio::task::spawn_blocking(|| {
            Handoff::snapshot(Connection::new_address(&local_bus()?).ok()?)
        });
        tokio::time::timeout(Duration::from_millis(200), snapshot)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
    } else {
        None
    };
    let started = Instant::now();
    async move {
        // Only assist the immediate handoff. A later manual visit should never
        // pull focus back. Dropping this future cancels outstanding checks.
        if let Some(handoff) = handoff.filter(|_| started.elapsed() < Duration::from_secs(4)) {
            let (tx, rx) = oneshot::channel();
            let deadline = Instant::now() + Duration::from_secs(3);
            tokio::task::spawn_blocking(move || {
                handoff.activate(|| !tx.is_closed() && Instant::now() < deadline);
                let _ = tx.send(());
            });
            let _ = rx.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_account_windows_and_activation_actions_qualify() {
        let title = "Sign in - Google Accounts — Mozilla Firefox";
        assert!(activation_match("0_{new}", title));
        assert!(activation_match("0_{new}", "Logga in – Google-konton"));
        assert!(!activation_match("1_{close}", title));
        assert!(!activation_match("8_{desktop}", title));
        assert!(!activation_match("0_{other}", "Inbox - Google Chrome"));
        assert!(browser("Firefox"));
        assert!(!browser("com.mitchellh.ghostty"));
    }
}
