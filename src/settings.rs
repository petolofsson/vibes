//! One non-recursive native watch, one pending change and one read at a time.
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use tokio::{
    sync::mpsc,
    time::{Duration, Instant},
};
use vibes::{
    app::{App, SidebarPins},
    config::{
        Config, InputOptions,
        files::{Source, meter, music::MusicSource, pins::Store},
    },
};

fn watch(path: &Path, changes: mpsc::Sender<bool>) -> notify::Result<RecommendedWatcher> {
    let path = std::path::absolute(path)?;
    // Before config init, watch for the first missing directory. Re-arm
    // closer to the selected file when that directory appears.
    let mut target = path.as_path();
    let directory = loop {
        let parent = target.parent().ok_or_else(notify::Error::path_not_found)?;
        if parent.is_dir() {
            break parent;
        }
        target = parent;
    };
    let rearm = target != path;
    let target = target.to_owned();
    // Watch the directory so atomic editor saves keep working after inode replacement.
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let changed = match event {
            Ok(e) => e.need_rescan() || (!e.kind.is_access() && e.paths.contains(&target)),
            Err(_) => true,
        };
        if changed {
            let _ = changes.try_send(rearm);
        }
    })?;
    watcher.watch(directory, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

struct Reload {
    config: Result<Config, String>,
    watcher: Option<RecommendedWatcher>,
}

pub struct Settings {
    source: Source,
    opened: bool,
    pins: Option<(Store, SidebarPins)>,
    input: InputOptions,
    watcher: Option<RecommendedWatcher>,
    sender: mpsc::Sender<bool>,
    changes: mpsc::Receiver<bool>,
    deadline: Option<Instant>,
    task: Option<tokio::task::JoinHandle<Reload>>,
    manual: bool,
}

impl Settings {
    pub fn persistent(&self) -> bool {
        self.source.path().is_some()
    }

    pub fn new(source: Source, input: InputOptions) -> (Self, bool) {
        let (tx, changes) = mpsc::channel(1);
        let watcher = source.path().and_then(|path| watch(path, tx.clone()).ok());
        let unavailable = watcher.is_none() && source.path().is_some_and(Path::is_file);
        if unavailable {
            crate::diagnostics::log::warn("config", "watch_unavailable");
        }
        (
            Self {
                source,
                opened: false,
                pins: None,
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

    /// Record the first visible player, never a prompt, a failed launch or a
    /// transient file queue. Closing an older session must not undo a switch.
    pub async fn player_opened(&mut self, source: MusicSource, app: &mut App) -> bool {
        if self.opened || self.source.path().is_none() {
            return false;
        }
        self.opened = true;
        if !matches!(
            tokio::task::spawn_blocking(move || source.remember()).await,
            Ok(Ok(()))
        ) {
            crate::diagnostics::log::warn("config", "source_save_failed");
            app.notice = "Could not remember music source".into();
            return true;
        }
        false
    }

    pub async fn restore_preferences(&mut self, app: &mut App) {
        if self.source.path().is_none() {
            return;
        }
        if let Some(store) = meter::Store::for_player(app) {
            match tokio::task::spawn_blocking(move || store.load()).await {
                Ok(Ok(Some(style))) => app.player.effects.meter = style,
                Ok(Ok(None)) => {}
                _ => app.notice = "Could not read audio meter preference".into(),
            }
        }
        self.restore_pins(app).await;
    }

    pub async fn save_meter(&self, app: &mut App) {
        if self.source.path().is_none() {
            return;
        }
        let Some(store) = meter::Store::for_player(app) else {
            return;
        };
        let style = app.player.effects.meter;
        if !matches!(
            tokio::task::spawn_blocking(move || store.save(style)).await,
            Ok(Ok(()))
        ) {
            app.notice = "Could not save audio meter preference".into();
        }
    }

    async fn restore_pins(&mut self, app: &mut App) {
        let Some(store) = Store::for_player(app) else {
            return;
        };
        let reader = store.clone();
        match tokio::task::spawn_blocking(move || reader.load()).await {
            Ok(Ok(saved)) => {
                if let Some(pins) = saved {
                    app.pins = pins;
                }
                self.pins = Some((store, app.pins));
            }
            _ => {
                crate::diagnostics::log::warn("config", "pins_read_failed");
                app.notice = "Could not read sidebar preferences".into();
            }
        }
    }

    pub async fn save_pins(&mut self, app: &mut App) {
        let Some((store, previous)) = &mut self.pins else {
            return;
        };
        let pins = app.pins;
        if *previous == pins {
            return;
        }
        *previous = pins;
        let writer = store.clone();
        if !matches!(
            tokio::task::spawn_blocking(move || writer.save(pins)).await,
            Ok(Ok(()))
        ) {
            crate::diagnostics::log::warn("config", "pins_save_failed");
            app.notice = "Could not save sidebar preferences".into();
        }
    }

    pub fn request(&mut self) {
        self.manual = true;
        self.deadline = Some(Instant::now());
    }

    // All state survives cancellation by the terminal event loop.
    pub async fn next(&mut self) -> (Result<Config, String>, bool) {
        loop {
            tokio::select! {
                Some(rearm) = self.changes.recv(), if self.watcher.is_some() => {
                    if rearm { self.watcher = None; }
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
                    // On macOS, saving last-source can create the directory that
                    // will eventually hold config.toml. The file is still optional.
                    let initial = retry.is_some() && !self.manual;
                    self.task = Some(tokio::task::spawn_blocking(move || {
                        let watcher = source.path().zip(retry).and_then(|(path, tx)| watch(path, tx).ok());
                        Reload { config: source.load(input, initial), watcher }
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
                        match &loaded {
                            Ok(config) => crate::diagnostics::log::configure(config.logging),
                            Err(_) => crate::diagnostics::log::warn("config", "reload_failed"),
                        }
                        return (loaded, std::mem::take(&mut self.manual));
                    }
                }
                // With no watcher and no request, only a new terminal event can wake us.
                else => std::future::pending::<()>().await,
            }
        }
    }
}
