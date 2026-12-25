//! One opt-in Google grant per OS user. Neither the token nor account details
//! belong in keyring labels, command arguments, configuration or the disk cache.
use super::{Desktop, Error, cache, printable};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::time::Duration;
use zeroize::Zeroizing;

const SERVICE: &str = "vibes.youtube.oauth.v1";
const WEEK: u64 = 7 * 86400;
type Bytes = Zeroizing<Vec<u8>>;

pub(super) struct Saved {
    pub token: Zeroizing<String>,
    issued: u64,
    expires: u64,
}

impl Saved {
    pub fn new(token: Zeroizing<String>, lifetime: Option<u64>) -> Result<Self, Error> {
        let issued = cache::now();
        let ttl = lifetime.unwrap_or(WEEK).min(WEEK);
        if issued == 0 || ttl == 0 || !printable(&token, 4096) {
            return Err(Error::Response);
        }
        Ok(Self {
            token,
            issued,
            expires: issued.saturating_add(ttl),
        })
    }

    fn encode(&self, binding: &str) -> Bytes {
        let mut bytes = Zeroizing::new(Vec::with_capacity(128 + self.token.len()));
        bytes.extend_from_slice(format!("{binding} {} {} ", self.issued, self.expires).as_bytes());
        bytes.extend_from_slice(self.token.as_bytes());
        bytes
    }

    fn decode(bytes: &[u8], binding: &str, now: u64) -> Result<Option<Self>, Error> {
        let mut parts = std::str::from_utf8(bytes)
            .map_err(|_| Error::Vault)?
            .splitn(4, ' ');
        let key = parts.next().ok_or(Error::Vault)?;
        let issued: u64 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or(Error::Vault)?;
        let expires: u64 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or(Error::Vault)?;
        let token = parts
            .next()
            .filter(|v| printable(v, 4096))
            .ok_or(Error::Vault)?;
        if issued == 0 || expires <= issued || expires - issued > WEEK || now < issued {
            return Err(Error::Vault);
        }
        if now >= expires {
            return Err(Error::Expired);
        }
        Ok((key == binding).then(|| Self {
            token: Zeroizing::new(token.to_owned()),
            issued,
            expires,
        }))
    }

    // Rotation may shorten the original window but cannot extend it.
    pub fn rotate(&mut self, next: Self) {
        self.token = next.token;
        self.expires = self.expires.min(next.expires);
    }
}

// A saved grant also represents the specific disclosures the user accepted.
// Bump the revision if the agreement or its data sharing changes.
pub(super) fn binding(
    client: &Desktop,
    scope: &str,
    audio: bool,
    radio: bool,
    cache_enabled: bool,
    audio_cache: bool,
) -> String {
    let desktop = cfg!(all(target_os = "linux", feature = "linux-dbus"));
    let revision = if scope == super::COMMENTS_SCOPE {
        // The broader agreement now discloses removal as well as additions.
        if audio && cache_enabled && audio_cache {
            "v8-saved"
        } else {
            "v8"
        }
    } else if audio && cache_enabled && audio_cache {
        "v6-saved"
    } else if audio {
        "v6"
    } else {
        "v2"
    };
    let consent = format!("{revision}/{scope}/{audio}/{radio}/{cache_enabled}/{desktop}");
    URL_SAFE_NO_PAD.encode(cache::owner(&client.client_id, &consent))
}

pub(super) async fn automatic() -> bool {
    use vibes::config::files::{music::MusicSource, sign_in};
    should_resume(sign_in::choice(), async {
        matches!(MusicSource::last(), Ok(Some(MusicSource::YouTube))) && legacy_entry().await
    })
    .await
}

async fn should_resume(
    choice: std::io::Result<Option<bool>>,
    legacy: impl Future<Output = bool>,
) -> bool {
    match choice {
        Ok(Some(enabled)) => enabled,
        Ok(None) => legacy.await,
        Err(_) => false,
    }
}

// Older --remember grants have no preference file. Check only for one
// unlocked item, without starting a service or requesting any secrets.
// The usual binding, expiry and refresh checks still gate account access.
#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
async fn legacy_entry() -> bool {
    use dbus::{
        Message, Path,
        blocking::{BlockingSender, Connection},
    };
    const LIMIT: Duration = Duration::from_millis(500);
    let probe = tokio::task::spawn_blocking(|| {
        let bus = Connection::new_address(&crate::desktop::local_bus()?).ok()?;
        let mut query = Message::new_method_call(
            "org.freedesktop.secrets",
            "/org/freedesktop/secrets",
            "org.freedesktop.Secret.Service",
            "SearchItems",
        )
        .ok()?
        .append1(std::collections::HashMap::from([("service", SERVICE)]));
        query.set_auto_start(false);
        let reply = bus.send_with_reply_and_block(query, LIMIT).ok()?;
        let (unlocked, locked): (Vec<Path>, Vec<Path>) = reply.read2().ok()?;
        Some(unlocked.len() == 1 && locked.is_empty())
    });
    matches!(tokio::time::timeout(LIMIT, probe).await, Ok(Ok(Some(true))))
}

#[cfg(not(all(target_os = "linux", feature = "linux-dbus")))]
async fn legacy_entry() -> bool {
    false
}

pub(super) async fn load(binding: &str) -> Result<Option<Saved>, Error> {
    let Some(bytes) = run(Operation::Read).await? else {
        return Ok(None);
    };
    match Saved::decode(&bytes, binding, cache::now()) {
        Err(Error::Expired) => {
            clear().await?;
            Ok(None)
        }
        value => value,
    }
}

pub(super) async fn store(binding: &str, saved: &Saved) -> Result<(), Error> {
    run(Operation::Write(saved.encode(binding)))
        .await
        .map(|_| ())
}

pub(super) async fn clear() -> Result<(), Error> {
    run(Operation::Clear).await?;
    vibes::config::files::sign_in::set_enabled(false).map_err(|_| Error::SignInPreference)
}

enum Operation {
    Read,
    Write(Bytes),
    Clear,
}

async fn run(op: Operation) -> Result<Option<Bytes>, Error> {
    tokio::time::timeout(Duration::from_secs(30), platform(op))
        .await
        .map_err(|_| Error::Vault)?
}

#[cfg(target_os = "linux")]
async fn platform(op: Operation) -> Result<Option<Bytes>, Error> {
    let path = std::path::Path::new("/usr/bin/secret-tool");
    if !super::direct::trusted(path) {
        return Err(Error::Vault);
    }
    // Lookup can unlock a locked collection. Only a confirmed miss makes
    // logout a no-op, since clear alone can skip locked items.
    if matches!(op, Operation::Clear) && secret_tool(path, Operation::Read).await?.is_none() {
        return Ok(None);
    }
    secret_tool(path, op).await
}

#[cfg(target_os = "linux")]
async fn secret_tool(path: &std::path::Path, op: Operation) -> Result<Option<Bytes>, Error> {
    use std::process::Stdio;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut cmd = tokio::process::Command::new(path);
    cmd.env_clear()
        .env("PATH", "/usr/bin")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for name in ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "HOME"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    match &op {
        Operation::Read => cmd.arg("lookup"),
        Operation::Write(_) => cmd
            .args(["store", "--label=Vibes YouTube sign-in"])
            .stdin(Stdio::piped()),
        Operation::Clear => cmd.arg("clear"),
    };
    let mut child = cmd
        .args(["service", SERVICE])
        .spawn()
        .map_err(|_| Error::Vault)?;
    if let Operation::Write(data) = &op {
        let mut input = child.stdin.take().ok_or(Error::Vault)?;
        input.write_all(data).await.map_err(|_| Error::Vault)?;
    }
    let mut output = Zeroizing::new(Vec::with_capacity(8192));
    let mut out = child.stdout.take().ok_or(Error::Vault)?.take(8192);
    let mut err = child.stderr.take().ok_or(Error::Vault)?.take(4096);
    let mut sink = tokio::io::sink();
    let (size, errors, status) = tokio::try_join!(
        out.read_to_end(&mut output),
        tokio::io::copy(&mut err, &mut sink),
        child.wait(),
    )
    .map_err(|_| Error::Vault)?;
    match (status.code(), op) {
        (Some(0), Operation::Read) if (1..8192).contains(&size) => Ok(Some(output)),
        (Some(0), Operation::Write(_) | Operation::Clear) => Ok(None),
        // libsecret reports a miss with status 1 and no diagnostic.
        (Some(1), Operation::Read) if size == 0 && errors == 0 => Ok(None),
        _ => Err(Error::Vault),
    }
}

#[cfg(target_os = "macos")]
async fn platform(op: Operation) -> Result<Option<Bytes>, Error> {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    const ACCOUNT: &str = "YouTube";
    tokio::task::spawn_blocking(move || {
        let result = match op {
            Operation::Read => {
                get_generic_password(SERVICE, ACCOUNT).map(|data| Some(Zeroizing::new(data)))
            }
            Operation::Write(data) => {
                return set_generic_password(SERVICE, ACCOUNT, &data)
                    .map(|_| None)
                    .map_err(|_| Error::Vault);
            }
            Operation::Clear => delete_generic_password(SERVICE, ACCOUNT).map(|_| None),
        };
        match result {
            Err(e) if e.code() == -25300 => Ok(None), // errSecItemNotFound
            other => other.map_err(|_| Error::Vault),
        }
    })
    .await
    .map_err(|_| Error::Vault)?
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
async fn platform(_: Operation) -> Result<Option<Bytes>, Error> {
    Err(Error::Vault)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_missing_preferences_allow_legacy_detection() {
        for enabled in [true, false] {
            assert_eq!(
                should_resume(Ok(Some(enabled)), async { panic!() }).await,
                enabled
            );
            assert_eq!(should_resume(Ok(None), async { enabled }).await, enabled);
        }
        let invalid = Err(std::io::ErrorKind::InvalidData.into());
        assert!(!should_resume(invalid, async { panic!() }).await);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn secret_tool_uses_stdin_and_distinguishes_misses_from_errors() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap().join("mock");
        fs::write(
            &path,
            r#"#!/bin/sh
case "$*" in
    "store --label=Vibes YouTube sign-in service vibes.youtube.oauth.v1")
        [ "$#" = 4 ] && [ "$(cat)" = fixture ] ;;
    "lookup service vibes.youtube.oauth.v1") printf fixture ;;
    "clear service vibes.youtube.oauth.v1") exit 0 ;;
    *) exit 2 ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let data = Zeroizing::new(b"fixture".to_vec());
        secret_tool(&path, Operation::Write(data.clone()))
            .await
            .unwrap();
        assert_eq!(
            secret_tool(&path, Operation::Read).await.unwrap().unwrap(),
            data
        );
        secret_tool(&path, Operation::Clear).await.unwrap();
        fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(secret_tool(&path, Operation::Read).await.unwrap().is_none());
        assert!(secret_tool(&path, Operation::Clear).await.is_err());
        fs::write(&path, "#!/bin/sh\necho locked >&2\nexit 1\n").unwrap();
        assert!(secret_tool(&path, Operation::Read).await.is_err());
    }

    #[test]
    fn changing_approved_features_requires_a_fresh_agreement() {
        let client = Desktop {
            client_id: "one".into(),
            client_secret: None,
        };
        let scope = super::super::SCOPE;
        let approved = binding(&client, scope, true, true, true, false);
        assert_ne!(approved, binding(&client, scope, true, true, true, true));
        let old = |revision: &str, audio: bool, radio: bool| {
            let desktop = cfg!(all(target_os = "linux", feature = "linux-dbus"));
            let consent = format!("{revision}/{scope}/{audio}/{radio}/true/{desktop}");
            URL_SAFE_NO_PAD.encode(cache::owner(&client.client_id, &consent))
        };
        for (revision, audio, saved) in [
            ("v7", true, false),
            ("v7-saved", true, true),
            ("v6", true, false),
            ("v6-saved", true, true),
            ("v2", false, false),
        ] {
            let scope = super::super::COMMENTS_SCOPE;
            let desktop = cfg!(all(target_os = "linux", feature = "linux-dbus"));
            let previous = format!("{revision}/{scope}/{audio}/false/true/{desktop}");
            assert_ne!(
                binding(&client, scope, audio, false, true, saved),
                URL_SAFE_NO_PAD.encode(cache::owner(&client.client_id, &previous))
            );
        }
        assert_ne!(approved, old("v5", true, true));
        assert_ne!(
            binding(&client, scope, true, true, true, true),
            old("v5-saved", true, true)
        );
        assert_eq!(
            binding(&client, scope, false, false, true, false),
            old("v2", false, false)
        );
        for (audio, radio, cache) in [
            (false, false, true),
            (true, false, true),
            (true, true, false),
        ] {
            assert_ne!(
                approved,
                binding(&client, scope, audio, radio, cache, false)
            );
        }
    }

    #[test]
    fn grant_is_bound_to_registration_and_scope_and_never_slides() {
        let key = |id: &str, scope| {
            binding(
                &Desktop {
                    client_id: id.into(),
                    client_secret: None,
                },
                scope,
                false,
                false,
                true,
                false,
            )
        };
        let id = key("one", super::super::SCOPE);
        let mut saved = Saved::new(Zeroizing::new("example".to_string()), Some(WEEK * 2)).unwrap();
        let start = saved.issued;
        let bytes = saved.encode(&id);
        assert!(
            Saved::decode(&bytes, &key("two", super::super::SCOPE), start)
                .unwrap()
                .is_none()
        );
        assert!(
            Saved::decode(&bytes, &key("one", super::super::COMMENTS_SCOPE), start)
                .unwrap()
                .is_none()
        );
        assert!(Saved::decode(&bytes, &id, start - 1).is_err());
        assert!(
            Saved::decode(&bytes, &id, start + WEEK - 1)
                .unwrap()
                .is_some()
        );
        assert!(matches!(
            Saved::decode(&bytes, &id, start + WEEK),
            Err(Error::Expired)
        ));
        saved.rotate(Saved {
            token: Zeroizing::new("next".into()),
            issued: start + 5,
            expires: start + WEEK + 5,
        });
        assert_eq!(saved.expires, start + WEEK);
        assert!(Saved::decode(b"malformed", &id, start).is_err());
    }
}
