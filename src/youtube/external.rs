//! A user-initiated page handoff. No account data or provider client crosses this boundary.
#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
mod linux;

pub(super) async fn open_sign_in(link: &super::callback::SignInLink) -> bool {
    #[cfg(all(target_os = "linux", feature = "linux-dbus"))]
    {
        linux::sign_in(link).await == Status::Opened
    }
    #[cfg(not(all(target_os = "linux", feature = "linux-dbus")))]
    {
        let _ = link;
        false
    }
}

#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String")]
pub(super) struct TrackId(String);

impl TryFrom<String> for TrackId {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(value).ok_or("invalid track")
    }
}

impl TrackId {
    pub fn parse(id: String) -> Option<Self> {
        (id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')))
        .then_some(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn link(&self) -> String {
        format!("https://music.youtube.com/watch?v={}", self.0)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Command {
    Open,
    Toggle,
    Previous,
    Next,
}

#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(
    not(all(target_os = "linux", feature = "linux-dbus")),
    allow(dead_code)
)]
pub(super) enum Status {
    Opened,
    Cancelled,
    Manual,
    Sent,
    NoMatch,
    Unsupported,
    Unconfirmed,
}

pub(super) trait Player {
    async fn send(&mut self, track: &TrackId, command: Command) -> Status;
}

pub(super) struct DesktopPlayer;

impl Player for DesktopPlayer {
    async fn send(&mut self, track: &TrackId, command: Command) -> Status {
        #[cfg(all(target_os = "linux", feature = "linux-dbus"))]
        {
            linux::send(track, command).await
        }
        #[cfg(not(all(target_os = "linux", feature = "linux-dbus")))]
        {
            let _ = (track, command);
            Status::Manual
        }
    }
}

#[cfg(all(test, not(all(target_os = "linux", feature = "linux-dbus"))))]
#[tokio::test]
async fn without_desktop_support_offer_a_manual_link() {
    let track = TrackId::parse("abcdefghijk".into()).unwrap();
    assert_eq!(
        DesktopPlayer.send(&track, Command::Open).await,
        Status::Manual
    );
    assert_eq!(
        track.link(),
        "https://music.youtube.com/watch?v=abcdefghijk"
    );
}
