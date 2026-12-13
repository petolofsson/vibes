//! One non-recursive native watch, one pending change and one read at a time.
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use tokio::{
    sync::mpsc,
    time::{Duration, Instant},
};
use vibes::config::{Config, InputOptions, files::Source};

fn watch(path: &Path, changes: mpsc::Sender<()>) -> notify::Result<RecommendedWatcher> {
    let path = std::path::absolute(path)?;
    let parent = path
        .parent()
        .ok_or_else(notify::Error::path_not_found)?
        .to_owned();
    if !parent.is_dir() {
        return Err(notify::Error::path_not_found());
    }
    // Watch the directory so atomic editor saves keep working after inode replacement.
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let changed = match event {
            Ok(e) => e.need_rescan() || (!e.kind.is_access() && e.paths.contains(&path)),
            Err(_) => true,
        };
        if changed {
            let _ = changes.try_send(());
        }
    })?;
    watcher.watch(&parent, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

struct Reload {
    config: Result<Config, String>,
    watcher: Option<RecommendedWatcher>,
}

pub struct Settings {
    source: Source,
    input: InputOptions,
    watcher: Option<RecommendedWatcher>,
    sender: mpsc::Sender<()>,
    changes: mpsc::Receiver<()>,
    deadline: Option<Instant>,
    task: Option<tokio::task::JoinHandle<Reload>>,
    manual: bool,
}

impl Settings {
    pub fn new(source: Source, input: InputOptions) -> (Self, bool) {
        let (tx, changes) = mpsc::channel(1);
        let watcher = source.path().and_then(|path| watch(path, tx.clone()).ok());
        let unavailable = watcher.is_none() && source.path().is_some_and(Path::is_file);
        (
            Self {
                source,
                input,
                watcher,
                sender: tx,
                changes,
                deadline: None,
                task: None,
                manual: false,
            },
            unavailable,
        )
    }

    pub fn request(&mut self) {
        self.manual = true;
        self.deadline = Some(Instant::now());
    }

    // All state survives cancellation by the terminal event loop.
    pub async fn next(&mut self) -> (Result<Config, String>, bool) {
        loop {
            tokio::select! {
                Some(()) = self.changes.recv(), if self.watcher.is_some() => {
                    self.deadline = Some(Instant::now() + Duration::from_millis(100));
                }
                _ = tokio::time::sleep_until(self.deadline.unwrap_or_else(Instant::now)),
                    if self.deadline.is_some() && self.task.is_none() => {
                    self.deadline = None;
                    if self.source.path().is_none() {
                        return (Err("No config file selected".into()), std::mem::take(&mut self.manual));
                    }
                    let source = self.source.clone();
                    let input = self.input;
                    // The user may have run config init after launching the demo.
                    let retry = self.watcher.is_none().then(|| self.sender.clone());
                    self.task = Some(tokio::task::spawn_blocking(move || {
                        let watcher = source.path().zip(retry).and_then(|(path, tx)| watch(path, tx).ok());
                        Reload { config: source.load(input, false), watcher }
                    }));
                }
                result = async { self.task.as_mut().expect("select branch enabled only while reloading").await }, if self.task.is_some() => {
                    self.task = None;
                    let loaded = match result {
                        Ok(reload) => {
                            if reload.watcher.is_some() {
                                self.watcher = reload.watcher;
                            }
                            reload.config
                        }
                        Err(_) => Err("Reload failed".into()),
                    };
                    if self.deadline.is_none() && self.changes.is_empty() {
                        return (loaded, std::mem::take(&mut self.manual));
                    }
                }
                // With no watcher and no request, only a new terminal event can wake us.
                else => std::future::pending::<()>().await,
            }
        }
    }
}
