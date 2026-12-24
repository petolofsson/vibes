//! One task owns the decoder and both sides exchange only the latest state.
mod ipc;
mod levels;
mod source;
pub use source::available;

pub(crate) use ipc::{Backend, PipeSeek};
pub(crate) use source::Media;
use std::{io, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    sync::{Semaphore, oneshot, watch},
    task::JoinHandle,
    time::timeout,
};
use vibes::{
    navigation::LOCAL_START,
    playback::{Intent, Status, Update},
};

// Process startup and executable validation can block on filesystem access.
// A timed-out job keeps its permit until it really exits, even after cancellation.
static STARTUP: Semaphore = Semaphore::const_new(1);

pub(crate) async fn startup<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    timeout(Duration::from_secs(4), async {
        let permit = STARTUP.acquire().await.map_err(io::Error::other)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(io::Error::other)?
    })
    .await
    .map_err(|_| io::ErrorKind::TimedOut)?
}

pub(crate) struct Files {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) fixture: bool,
    pub(crate) silent: bool,
}

impl Files {
    fn resolve(&self, intent: Intent) -> io::Result<PathBuf> {
        let index = if self.fixture {
            0
        } else {
            intent
                .entry
                .track
                .get()
                .checked_sub(LOCAL_START)
                .ok_or(io::ErrorKind::InvalidInput)? as usize
        };
        self.paths
            .get(index)
            .cloned()
            .ok_or(io::ErrorKind::InvalidInput.into())
    }
}

pub(crate) struct Session {
    tx: watch::Sender<Intent>,
    rx: watch::Receiver<Update>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<io::Result<()>>,
}

impl Session {
    pub(crate) fn start(files: Files, intent: Intent) -> Self {
        let (tx, commands) = watch::channel(intent);
        let (events, rx) = watch::channel(Update {
            levels: None,
            generation: intent.generation,
            seek: intent.seek,
            status: Status::Loading,
            seconds: intent.seconds,
            duration: 0,
        });
        let (stop, shutdown) = oneshot::channel();
        let task = tokio::spawn(async move {
            let mut worker = Worker {
                files,
                commands,
                events,
                backend: None,
                applied: None,
                resolver: Arc::new(Semaphore::new(1)),
            };
            worker.run(shutdown).await?;
            worker.close().await
        });
        Self { tx, rx, stop, task }
    }
    pub(crate) fn submit(&self, intent: Intent) -> io::Result<()> {
        self.tx
            .send(intent)
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
    pub(crate) async fn changed(&mut self) -> io::Result<Update> {
        self.rx
            .changed()
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        Ok(*self.rx.borrow_and_update())
    }
    pub(crate) async fn shutdown(self) -> io::Result<()> {
        let _ = self.stop.send(());
        self.task.await.map_err(io::Error::other)?
    }
}

struct Worker {
    files: Files,
    commands: watch::Receiver<Intent>,
    events: watch::Sender<Update>,
    backend: Option<Backend>,
    applied: Option<Intent>,
    resolver: Arc<Semaphore>,
}

// File failures require a new selection or an explicit retry. Only a transport
// failure should use the decoder restart budget. Never surface a raw path or error.
#[derive(Clone, Copy)]
enum Failure {
    File(&'static str),
    Player(io::ErrorKind),
}

impl Failure {
    fn file(error: io::Error) -> Self {
        use io::ErrorKind::*;
        Self::File(match error.kind() {
            NotFound => "File not found. Check path",
            PermissionDenied => "No permission to read file",
            UnexpectedEof | InvalidData => "Invalid or unsupported audio",
            InvalidInput | NotADirectory => "Use a direct file path",
            _ if error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) => {
                "Use a path without links"
            }
            _ => "Could not read audio file",
        })
    }

    fn retryable(self) -> bool {
        use io::ErrorKind::*;
        matches!(self, Self::Player(kind) if !matches!(kind, InvalidInput | Unsupported | PermissionDenied))
    }

    fn message(self) -> &'static str {
        match self {
            Self::File(reason) => reason,
            Self::Player(io::ErrorKind::InvalidInput) => "Decode or audio output error",
            Self::Player(io::ErrorKind::Unsupported) => "Need mpv 0.42+",
            Self::Player(io::ErrorKind::TimedOut) => "Audio timed out",
            Self::Player(_) => "Check mpv and audio output",
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Player(error.kind())
    }
}

impl From<tokio::time::error::Elapsed> for Failure {
    fn from(_: tokio::time::error::Elapsed) -> Self {
        Self::Player(io::ErrorKind::TimedOut)
    }
}

impl Worker {
    async fn close(&mut self) -> io::Result<()> {
        self.applied = None;
        if let Some(backend) = self.backend.take() {
            backend.close().await?;
        }
        Ok(())
    }

    async fn run(&mut self, mut shutdown: oneshot::Receiver<()>) -> io::Result<()> {
        let mut generation = 0;
        let mut restarted = false;
        let mut finished = false;
        while self.commands.has_changed().is_ok() && !self.events.is_closed() {
            let desired = *self.commands.borrow_and_update();
            if generation != desired.generation {
                generation = desired.generation;
                restarted = false;
                finished = false;
            }
            if finished {
                tokio::select! {
                    _=&mut shutdown => break,
                    result=self.commands.changed()=>if result.is_err() {break;}
                }
                continue;
            }
            let last = *self.events.borrow();
            let position = if last.generation == generation && last.seek == desired.seek {
                last.seconds
            } else {
                desired.seconds
            };
            let result = tokio::select! {
                _=&mut shutdown => break,
                result=self.step(desired, position) => result
            };
            match result {
                Ok(Some(update)) => {
                    finished = update.status == Status::Ended;
                    self.events.send_if_modified(|old| {
                        if *old == update {
                            false
                        } else {
                            *old = update;
                            true
                        }
                    });
                }
                Ok(None) => {
                    finished = desired.stopped;
                }
                Err(error) => {
                    let retry = !restarted && !desired.stopped && error.retryable();
                    use crate::diagnostics::log;
                    match error {
                        _ if retry => log::warn("audio", "decoder_restart"),
                        Failure::File(_) => log::error("audio", "file_unavailable"),
                        Failure::Player(io::ErrorKind::TimedOut) => {
                            log::error("audio", "decoder_timeout")
                        }
                        Failure::Player(io::ErrorKind::Unsupported) => {
                            log::error("audio", "decoder_unsupported")
                        }
                        Failure::Player(_) => log::error("audio", "decoder_failed"),
                    }
                    finished = !retry;
                    restarted = true;
                    self.events.send_replace(Update {
                        levels: None,
                        generation,
                        seek: desired.seek,
                        seconds: position,
                        duration: if last.generation == generation {
                            last.duration
                        } else {
                            0
                        },
                        status: if retry {
                            Status::Recovering
                        } else {
                            Status::Failed(error.message())
                        },
                    });
                    self.close().await?;
                }
            }
        }
        Ok(())
    }

    async fn step(&mut self, intent: Intent, position: u32) -> Result<Option<Update>, Failure> {
        let deadline = Duration::from_secs(4);
        if intent.stopped {
            if let Some(child) = self.backend.as_mut() {
                timeout(deadline, child.stop()).await??;
            }
            self.applied = None;
            return Ok(None);
        }
        let previous = self.applied.filter(|p| p.generation == intent.generation);
        if previous.is_none() {
            if let Some(child) = self.backend.as_mut() {
                timeout(deadline, child.stop()).await??;
            }
            let path = self.files.resolve(intent).map_err(Failure::file)?;
            // Timing out a blocking read does not stop its thread. Hold the permit there.
            let permit = self
                .resolver
                .clone()
                .try_acquire_owned()
                .map_err(|_| Failure::File("Waiting for previous file read"))?;
            let media = timeout(
                deadline,
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    Media::open(&path)
                }),
            )
            .await
            .map_err(|_| Failure::File("File read timed out"))?
            .map_err(|_| Failure::File("Could not read audio file"))?
            .map_err(Failure::file)?;
            if self.commands.borrow().generation != intent.generation {
                return Ok(None);
            }
            let child = match &mut self.backend {
                Some(child) => child,
                slot @ None => {
                    let child = slot.insert(Backend::spawn(self.files.silent).await?);
                    timeout(deadline, child.init()).await??;
                    child
                }
            };
            timeout(deadline, child.load(media, position, intent)).await??;
            // Keep the new item paused until the most recent request is known.
            let latest = *self.commands.borrow_and_update();
            if latest.generation != intent.generation || latest.seek != intent.seek {
                return Ok(None);
            }
            timeout(deadline, child.control(latest, None)).await??;
            self.applied = Some(latest);
            return Ok(Some(child.update(latest)));
        }
        let child = self
            .backend
            .as_mut()
            .expect("an applied command owns a live decoder until close");
        if previous != Some(intent) {
            timeout(deadline, child.control(intent, previous)).await??;
            self.applied = Some(intent);
        } else {
            tokio::select! {
                _=self.commands.changed()=>return Ok(None),
                result=child.event()=>result?,
                _=tokio::time::sleep(deadline),if !intent.paused=>return Err(Failure::Player(io::ErrorKind::TimedOut)),
            }
        }
        Ok(Some(child.update(intent)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibes::playback::Player;

    #[tokio::test]
    async fn seek_between_worker_end_and_ui_delivery_restarts_same_occurrence_once() {
        use vibes::app::App;
        let mut app = App::local(vec!["same".into(), "same".into()], true, false);
        app.local_album = true;
        let first = app.player.intent();
        let sample = Update {
            levels: None,
            generation: first.generation,
            seek: first.seek,
            status: Status::Playing,
            seconds: 10,
            duration: 120,
        };
        app.player.apply(sample);
        let (tx, mut commands) = watch::channel(first);
        let (events, rx) = watch::channel(sample);
        let (stop, cancel) = oneshot::channel();
        let (produced, barrier) = oneshot::channel();
        let end = Update {
            status: Status::Ended,
            ..sample
        };
        let task = tokio::spawn(async move {
            events.send(end).unwrap();
            produced.send(()).unwrap();
            let _ = cancel.await;
            Ok(())
        });
        let mut session = Session { tx, rx, stop, task };
        barrier.await.unwrap();
        app.player.seek_to(75);
        session.submit(app.player.intent()).unwrap();
        assert_eq!(commands.borrow_and_update().seconds, 75);
        let update = session.changed().await.unwrap();
        crate::local::apply_update(&mut app, &session, update).unwrap();
        assert!(
            commands.has_changed().unwrap(),
            "worker parked after old EOF"
        );
        let next = *commands.borrow_and_update();
        assert_eq!(next.entry, first.entry);
        assert_eq!(next.generation, first.generation + 1);
        assert_eq!(next.seconds, 75);
        assert!(!next.paused && !next.stopped);
        crate::local::apply_update(&mut app, &session, update).unwrap();
        assert!(!commands.has_changed().unwrap());
        session.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn startup_runs_outside_the_ui_thread() {
        let ui = std::thread::current().id();
        let worker = startup(|| Ok(std::thread::current().id())).await.unwrap();
        assert_ne!(ui, worker);
    }

    #[tokio::test]
    async fn closed_worker_reports_broken_pipe_and_failed_join() {
        let intent = Player::local(&[LOCAL_START], true).intent();
        let mut session = Session::start(
            Files {
                paths: vec![],
                fixture: false,
                silent: true,
            },
            intent,
        );
        session.task.abort();
        assert_eq!(
            session.changed().await.unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert_eq!(
            session.submit(intent).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert!(session.shutdown().await.is_err());
    }
}

#[cfg(test)]
mod transition_tests {
    use super::*;
    use std::{fs, time::Instant};
    use vibes::playback::{Player, UpdateEffect};

    #[tokio::test]
    #[ignore = "requires system mpv with null audio output"]
    async fn local_resume_controls_and_transition_latency() -> io::Result<()> {
        timeout(Duration::from_secs(22), measure()).await?
    }

    async fn measure() -> io::Result<()> {
        let dir = tempfile::tempdir_in(".")?;
        let path = dir.path().join("transition.wav");
        let bytes = 96000u32 * 2;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(48000u32.to_le_bytes());
        wav.extend(96000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(bytes.to_le_bytes());
        wav.extend([0, 24].repeat(bytes as usize / 2));
        fs::write(&path, wav)?;
        let mut player = Player::local(&[LOCAL_START; 6], true);
        player.seconds = 1;
        player.paused = true;
        let mut session = Session::start(
            Files {
                paths: vec![path],
                fixture: false,
                silent: true,
            },
            player.intent(),
        );
        let update = session.changed().await?;
        assert_eq!((update.status, update.seconds), (Status::Paused, 1));
        player.apply(update);
        player.speed = 125;
        player.normalize = true;
        player.toggle();
        session.submit(player.intent())?;
        let initial = session.changed().await?;
        assert_eq!(initial.status, Status::Playing);
        player.apply(initial);
        player.speed = 100;
        player.normalize = false;
        session.submit(player.intent())?;
        let mut end: Option<Instant> = None;
        let mut latencies = vec![];
        loop {
            let update = session.changed().await?;
            assert!(!update.status.failed());
            if update.status == Status::Playing
                && let Some(previous) = end.take()
            {
                latencies.push(previous.elapsed().as_micros());
            }
            if player.apply(update) == UpdateEffect::Ended {
                if player.intent().stopped {
                    break;
                }
                end = Some(Instant::now());
                session.submit(player.intent())?;
            }
        }
        session.shutdown().await?;
        eprintln!("Decoder EOF to Playing in microseconds {latencies:?}");
        assert_eq!(latencies.len(), 5);
        Ok(())
    }
}
