//! Linux, per-user, ephemeral. The foreground player owns all state.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, MetadataExt},
    },
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    time::timeout,
};

fn runtime() -> io::Result<PathBuf> {
    if !cfg!(target_os = "linux") {
        return Err(io::ErrorKind::Unsupported.into());
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or(io::ErrorKind::NotFound.into())
}

fn private(dir: &File) -> io::Result<()> {
    let meta = dir.metadata()?;
    if meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

struct Address {
    dir: File,
    path: PathBuf,
}

impl Address {
    fn new(root: &Path, create: bool) -> io::Result<Self> {
        if !root.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let base = vibes::files::parent(&root.join("vibes-add"), false)?;
        private(&base)?;
        use rustix::fs::{Mode, OFlags, mkdirat, openat};
        if create {
            match mkdirat(&base, "vibes-add", Mode::RWXU) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => (),
                Err(e) => return Err(e.into()),
            }
        }
        let dir = File::from(openat(
            &base,
            "vibes-add",
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY,
            Mode::empty(),
        )?);
        private(&dir)?;
        // Bind and connect relative to the verified directory even after a rename.
        let path = PathBuf::from(format!("/proc/self/fd/{}/v1.sock", dir.as_raw_fd()));
        Ok(Self { dir, path })
    }

    fn remove_socket(&self) -> io::Result<()> {
        match fs::symlink_metadata(&self.path) {
            Ok(m)
                if m.file_type().is_socket() && m.uid() == rustix::process::geteuid().as_raw() =>
            {
                fs::remove_file(&self.path)
            }
            Ok(_) => Err(io::ErrorKind::PermissionDenied.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Reserve the player before opening a terminal or starting sign-in. Older
/// players take this same lock when they start accepting CLI requests.
pub struct Instance {
    address: Option<Address>,
    #[cfg(target_os = "linux")]
    _fallback: Option<std::os::unix::net::UnixDatagram>,
}

impl Drop for Instance {
    fn drop(&mut self) {
        // A concurrent fork can briefly inherit the descriptor before exec.
        // Release ownership immediately on normal shutdown.
        if let Some(address) = &self.address {
            let _ = rustix::fs::flock(&address.dir, rustix::fs::FlockOperation::Unlock);
        }
    }
}

impl Instance {
    pub fn acquire() -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            use std::os::{
                linux::net::SocketAddrExt,
                unix::net::{SocketAddr, UnixDatagram},
            };
            if let Some(root) = std::env::var_os("XDG_RUNTIME_DIR") {
                return Self::lock(Path::new(&root));
            }
            // Headless Linux sessions can lack a private runtime directory.
            // Reserve a name only, without exposing a command listener.
            let name = format!("vibes-player-{}", rustix::process::geteuid().as_raw());
            let addr = SocketAddr::from_abstract_name(name.as_bytes())?;
            Ok(Self {
                address: None,
                _fallback: Some(UnixDatagram::bind_addr(&addr)?),
            })
        }
        #[cfg(not(target_os = "linux"))]
        Ok(Self { address: None })
    }

    #[cfg(target_os = "linux")]
    fn lock(root: &Path) -> io::Result<Self> {
        let address = Address::new(root, true)?;
        rustix::fs::flock(
            &address.dir,
            rustix::fs::FlockOperation::NonBlockingLockExclusive,
        )?;
        Ok(Self {
            address: Some(address),
            _fallback: None,
        })
    }

    pub fn listen(&self) -> io::Result<Option<Listener<'_>>> {
        let Some(address) = &self.address else {
            return Ok(None);
        };
        address.remove_socket()?;
        let listener = UnixListener::bind(&address.path)?;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&address.path, fs::Permissions::from_mode(0o600))?;
        Ok(Some(Listener { listener, address }))
    }
}

pub struct Listener<'a> {
    listener: UnixListener,
    address: &'a Address,
}

impl Drop for Listener<'_> {
    fn drop(&mut self) {
        let _ = self.address.remove_socket();
    }
}

fn check_peer(stream: &UnixStream) -> io::Result<()> {
    if stream.peer_cred()?.uid() != rustix::process::geteuid().as_raw() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Request {
    Now,
    Play,
    Pause,
    Next,
    Prev,
    Volume(u8),
    Queue,
    Search(String),
    Add,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Reply {
    Now {
        song: Song,
        state: String,
        seconds: u32,
        duration: u32,
    },
    Queue(Vec<Song>),
    Volume(u8),
    Playing(Song),
    Paused,
    Opened,
    Unavailable,
    Empty,
    Busy,
    Permission,
    NoMatch,
    SearchFailed,
    Full,
    Ended,
}

// A bare title is the only play argument that may leave this machine.
// Reject paths, URLs, dotfiles and file extensions even for a missing file.
pub fn title(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 640
        && vibes::clean(s) == s
        && !s.trim().starts_with(['.', '~', '$'])
        && !s.contains(['/', '\\', ':'])
        && Path::new(s.trim()).extension().is_none()
}

const REQUEST_LIMIT: usize = 1024;
const REPLY_LIMIT: usize = 16 * 1024 * 1024;

async fn read_frame<T: serde::de::DeserializeOwned>(
    stream: &mut UnixStream,
    limit: usize,
) -> io::Result<T> {
    let len = stream.read_u32().await? as usize;
    if len == 0 || len > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; len];
    stream.read_exact(&mut body).await?;
    Ok(serde_json::from_slice(&body)?)
}

async fn write_frame(
    stream: &mut UnixStream,
    data: &impl Serialize,
    limit: usize,
) -> io::Result<()> {
    let body = serde_json::to_vec(data)?;
    if body.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    stream.write_u32(body.len() as u32).await?;
    stream.write_all(&body).await
}

pub struct Caller(UnixStream, bool);

impl Caller {
    pub fn connected(&self) -> bool {
        matches!(self.0.try_read(&mut [0]), Err(e) if e.kind()==io::ErrorKind::WouldBlock)
    }

    pub async fn answer(mut self, reply: Reply) {
        let _ = timeout(Duration::from_secs(2), async {
            if self.1 {
                self.0
                    .write_u8(if reply == Reply::Opened { b'O' } else { b'B' })
                    .await
            } else {
                write_frame(&mut self.0, &reply, REPLY_LIMIT).await
            }
        })
        .await;
    }
}

async fn handshake(mut stream: UnixStream) -> io::Result<(Caller, Request)> {
    check_peer(&stream)?;
    stream.write_u8(b'?').await?;
    match stream.read_u8().await? {
        b'A' => Ok((Caller(stream, true), Request::Add)),
        b'2' => {
            let req = read_frame(&mut stream, REQUEST_LIMIT).await?;
            match &req {
                Request::Volume(n) if *n > 100 => Err(io::ErrorKind::InvalidData.into()),
                Request::Search(s) if !title(s) => Err(io::ErrorKind::InvalidData.into()),
                _ => Ok((Caller(stream, false), req)),
            }
        }
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

// Keep this future pinned across player events. At most one reply is in
// flight, and a slow reader never blocks audio, rendering or keyboard input.
pub async fn receive(
    listener: &Option<Listener<'_>>,
    previous: Option<(Caller, Reply)>,
) -> (Caller, Request) {
    if let Some((caller, reply)) = previous {
        caller.answer(reply).await;
    }
    let Some(listener) = listener else {
        return std::future::pending().await;
    };
    loop {
        let Ok((stream, _)) = listener.listener.accept().await else {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        if let Ok(Ok(pair)) = timeout(Duration::from_millis(500), handshake(stream)).await {
            return pair;
        }
    }
}

async fn ask(name: &Path, request: &Request) -> io::Result<Reply> {
    let mut stream = UnixStream::connect(name).await?;
    check_peer(&stream)?;
    if timeout(Duration::from_secs(2), stream.read_u8()).await?? != b'?' {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Preserve the original 'add' exchange for players already running.
    if *request == Request::Add {
        stream.write_u8(b'A').await?;
        return match stream.read_u8().await? {
            b'O' => Ok(Reply::Opened),
            b'B' => Ok(Reply::Unavailable),
            _ => Err(io::ErrorKind::InvalidData.into()),
        };
    }
    stream.write_u8(b'2').await?;
    write_frame(&mut stream, request, REQUEST_LIMIT).await?;
    read_frame(&mut stream, REPLY_LIMIT).await
}

pub fn send(request: &Request) -> io::Result<Reply> {
    let address = Address::new(&runtime()?, false)?;
    let seconds = if matches!(request, Request::Search(_)) {
        27
    } else {
        3
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            timeout(Duration::from_secs(seconds), ask(&address.path, request)).await?
        })
}
#[cfg(all(test, target_os = "linux"))]
#[tokio::test]
async fn private_socket_handles_both_protocols_and_preserves_unrelated_files() {
    let root = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir()
        .unwrap();
    let dir = root.path();
    let client = Address::new(dir, true).unwrap();
    let name = client.path;
    drop(UnixListener::bind(&name).unwrap());
    let player = Instance::lock(dir).unwrap();
    assert_eq!(
        Instance::lock(dir).err().unwrap().kind(),
        io::ErrorKind::WouldBlock
    );
    let listener = player.listen().unwrap();
    assert!(Instance::lock(dir).is_err());
    drop(UnixStream::connect(&name).await.unwrap());
    for (req, reply) in [
        (Request::Add, Reply::Unavailable),
        (Request::Add, Reply::Opened),
        (Request::Volume(70), Reply::Volume(70)),
        (Request::Queue, Reply::Queue(vec![])),
    ] {
        let (response, ()) = tokio::join!(ask(&name, &req), async {
            let (caller, received) = receive(&listener, None).await;
            assert_eq!(received, req);
            assert!(caller.connected());
            caller.answer(reply).await;
        });
        assert!(matches!(
            (req, response.unwrap()),
            (Request::Add, Reply::Unavailable | Reply::Opened)
                | (Request::Volume(70), Reply::Volume(70))
                | (Request::Queue, Reply::Queue(_))
        ));
    }
    drop(listener);
    assert!(Instance::lock(dir).is_err());
    drop(player);
    assert!(!name.exists());
    assert!(ask(&name, &Request::Now).await.is_err());
    fs::write(&name, "unrelated").unwrap();
    assert!(Instance::lock(dir).unwrap().listen().is_err());
    assert_eq!(fs::read_to_string(&name).unwrap(), "unrelated");
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    assert!(Address::new(dir, false).is_err());
}

#[cfg(all(test, target_os = "linux"))]
#[tokio::test]
async fn reject_unsafe_requests_before_dispatch() {
    for req in [
        Request::Volume(101),
        Request::Search("../private".into()),
        Request::Search("a.wav".into()),
    ] {
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_u8(b'2').await.unwrap();
        write_frame(&mut client, &req, REQUEST_LIMIT).await.unwrap();
        assert!(handshake(server).await.is_err());
    }
    let (mut client, server) = UnixStream::pair().unwrap();
    client.write_u8(b'2').await.unwrap();
    client.write_u32(u32::MAX).await.unwrap();
    assert!(handshake(server).await.is_err());
}
