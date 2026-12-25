mod comments;
mod info;
mod loading;
mod lyrics;
mod player;
mod playlist;
mod preload;
mod prompts;
mod radio;
mod related;
mod remote;
mod sync;
use super::direct::{Active, Streams};
use super::{
    Desktop, Error,
    api::{Account, Page, Read, Session, Source},
    callback::Attempt,
    external::{Command, DesktopPlayer, Player, Status, TrackId},
    library::clipped,
};
use super::{LoginOptions, cache, vault};
use crate::terminal::{Failure, Guard, begin_frame};
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind};
use futures_util::{Stream, StreamExt};
use ratatui::{
    Terminal,
    backend::{Backend, CrosstermBackend},
};
use std::{
    io::{self, stdout},
    time::Duration,
};
use tokio::{
    signal::unix::{SignalKind, signal},
    time::{Instant, timeout_at},
};
use vibes::{
    actions::Action::{self, *},
    config::Config,
    ui::startup::Stage,
};

pub(super) async fn run(
    client: Desktop,
    config: &Config,
    options: LoginOptions<'_>,
    settings: (vibes::config::files::Source, vibes::config::InputOptions),
) -> Result<&'static str, Error> {
    let LoginOptions {
        instance,
        authorized_audio,
        music_home,
        comments,
        no_cache,
        remember,
        auto_resume,
    } = options;
    let auto_resume = auto_resume && vault::automatic().await;
    let mut term = signal(SignalKind::terminate()).map_err(|_| Failure::Signals)?;
    let mut hup = signal(SignalKind::hangup()).map_err(|_| Failure::Signals)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| Failure::Signals)?;
    let mut guard = Guard::enter().map_err(|_| Failure::Setup)?;
    guard
        .capture(config.ui.mouse)
        .map_err(|_| Failure::Capture)?;
    let mut ui = Prompt {
        instance,
        cache_path: cache::path(),
        cache_failed: false,
        radio_allowed: false,
        prepare_allowed: false,
        cache_client: (!no_cache).then(|| client.client_id.clone()),
        authorized_audio,
        music_home,
        comments,
        remember,
        auto_resume,
        catalog_allowed: false,
        active: None,
        config: config.clone(),
        settings: Some(crate::settings::Settings::new(settings.0, settings.1).0),
        guard: Some(&mut guard),
        screen: Terminal::new(CrosstermBackend::new(stdout())).map_err(|_| Failure::Setup)?,
        events: EventStream::new(),
        mono: std::env::var_os("NO_COLOR").is_some(),
    };
    let scope = super::scope(comments);
    let binding = vault::binding(
        &client,
        scope,
        authorized_audio,
        authorized_audio && config.ui.album_radio,
        !no_cache,
        config.ui.audio_cache,
    );
    let result = tokio::select! {
        _ = crate::terminal::PANICKED.notified() => Err(Error::Terminal(Failure::Worker)),
        _ = term.recv() => {
            crate::diagnostics::log::warn("runtime", "terminated");
            Err(Error::Interrupted)
        },
        _ = hup.recv() => {
            crate::diagnostics::log::warn("runtime", "hangup");
            Err(Error::Interrupted)
        },
        _ = interrupt.recv() => Err(Error::Interrupted),
        result = ui.login(resume(&client, scope, &binding), async |ui| ui.authorize(&client, &binding).await) => result,
    };
    let active = ui.active.take();
    drop(ui);
    drop(guard);
    if let Some(active) = active {
        active.close().await.map_err(|_| Failure::PlaybackTask)?;
    }
    result
}

struct Prompt<'a, B: Backend, E> {
    instance: Option<&'a crate::control::Instance>,
    cache_path: Option<std::path::PathBuf>,
    cache_client: Option<String>,
    cache_failed: bool,
    radio_allowed: bool,
    prepare_allowed: bool,
    config: Config,
    settings: Option<crate::settings::Settings>,
    guard: Option<&'a mut Guard>,
    screen: Terminal<B>,
    events: E,
    mono: bool,
    authorized_audio: bool,
    music_home: Option<std::path::PathBuf>,
    comments: bool,
    remember: bool,
    auto_resume: bool,
    catalog_allowed: bool,
    active: Option<Active>,
}

pub(super) const QUIT: (Action, &str) = (Quit, "Close");
const SIGNED_OUT: &str =
    "Local session closed. Manage Google access at https://myaccount.google.com/connections";

pub(super) fn hints(config: &Config, choices: &[(Action, &str)]) -> Vec<String> {
    choices
        .iter()
        .filter(|(_, label)| !label.is_empty())
        .map(|(action, label)| format!("{} {}", config.format_key(config.keys.key(*action)), label))
        .collect()
}

#[derive(Debug, PartialEq)]
enum Exit {
    Close,
    Revoke,
}

// Publish a playlist only after all of its bounded, non-repeating pages arrive.
struct PlaylistRead {
    page: Page,
    tokens: std::collections::HashSet<String>,
    text: usize,
}

impl PlaylistRead {
    fn new(source: Source) -> Self {
        Self {
            page: Page {
                source,
                rows: Vec::new(),
                next: None,
            },
            tokens: Default::default(),
            text: 0,
        }
    }

    fn query(&self) -> Read<'_> {
        Read {
            source: self.page.source.clone(),
            page: self.page.next.as_deref(),
        }
    }

    fn push(&mut self, batch: Page) -> Result<(), &'static str> {
        use super::library::{MAX_TEXT, text_bytes};
        if batch.source != self.page.source {
            return Err("Playlist changed. Try again");
        }
        self.text += text_bytes(&batch.rows);
        let error = if self.page.rows.len() + batch.rows.len() > vibes::playback::MAX_QUEUE
            || self.text > MAX_TEXT
        {
            Some("List too large for this session. Nothing was added.")
        } else if let Some(token) = &batch.next
            && (!self.tokens.insert(token.clone()) || self.tokens.len() > 256)
        {
            Some("Could not finish the list. Nothing was added.")
        } else {
            None
        };
        if let Some(message) = error {
            return Err(message);
        }
        self.page.rows.extend(batch.rows);
        self.page.next = batch.next;
        Ok(())
    }
}

async fn resume(
    client: &Desktop,
    scope: &'static str,
    binding: &str,
) -> Result<Option<Session>, Error> {
    match renew_saved(client, scope, binding).await {
        Ok(Some(mut session)) => {
            session.remember(client, binding);
            Ok(Some(session))
        }
        Err(Error::Expired) => Ok(None),
        result => result,
    }
}

pub(super) async fn renew_saved(
    client: &Desktop,
    scope: &'static str,
    binding: &str,
) -> Result<Option<Session>, Error> {
    let Some(mut grant) = vault::load(binding).await? else {
        return Ok(None);
    };
    match Session::renew(client, &grant.token, scope).await {
        Ok(mut session) => {
            if let Some(next) = session.saved.take() {
                grant.rotate(next);
                vault::store(binding, &grant).await?;
            }
            Ok(Some(session))
        }
        Err(Error::Expired) => {
            vault::clear().await?;
            Err(Error::Expired)
        }
        Err(error) => Err(error),
    }
}

impl<B: Backend, E: Stream<Item = io::Result<Event>> + Unpin> Prompt<'_, B, E> {
    async fn stop_audio(&mut self) -> Result<(), Error> {
        if let Some(active) = self.active.take() {
            active.close().await.map_err(|_| Failure::PlaybackTask)?;
        }
        Ok(())
    }

    async fn login<A: Account>(
        &mut self,
        restore: impl Future<Output = Result<Option<A>, Error>>,
        mut authorize: impl AsyncFnMut(&mut Self) -> Result<Option<A>, Error>,
    ) -> Result<&'static str, Error> {
        // A single attempt per launch. Never loop on a rejected access token.
        let mut saved = if self.remember || self.auto_resume {
            match self
                .wait("Vibes", &["Checking saved sign-in..."], restore)
                .await?
            {
                Some(result) => result,
                None => return Ok(SIGNED_OUT),
            }
        } else {
            None
        };
        let mut expired = false;
        loop {
            let session = if let Some(session) = saved.take() {
                self.remember = true;
                self.apply_agreement(true);
                session
            } else {
                if !self.consent(expired).await? {
                    return if expired {
                        Err(Error::Expired)
                    } else {
                        Ok("Sign-in cancelled. No network request made.")
                    };
                }
                let Some(session) = authorize(self).await? else {
                    return Ok(SIGNED_OUT);
                };
                session
            };
            // A successful --remember restore can predate the local preference.
            // Both paths now have a matching grant in the keyring.
            if self.remember && self.settings.as_ref().is_some_and(|s| s.persistent()) {
                vibes::config::files::sign_in::set_enabled(true)
                    .map_err(|_| Error::SignInPreference)?;
            }
            // Never replay a private read. A new sign-in must recheck the channel.
            match self.account(session).await {
                Err(Error::Expired) => {
                    // The next full login frame replaces the player through the normal draw path.
                    expired = true;
                }
                result => return result,
            }
        }
    }

    async fn consent(&mut self, expired: bool) -> Result<bool, Error> {
        let accepted = self.startup(Stage::Consent { expired }).await? == Open;
        self.apply_agreement(accepted);
        Ok(accepted)
    }

    fn apply_agreement(&mut self, accepted: bool) {
        self.prepare_allowed = accepted && self.authorized_audio;
        self.radio_allowed = self.prepare_allowed && self.config.ui.album_radio;
        self.catalog_allowed = self.prepare_allowed;
    }

    async fn authorize(
        &mut self,
        client: &Desktop,
        binding: &str,
    ) -> Result<Option<Session>, Error> {
        let scope = super::scope(self.comments);
        loop {
            let attempt = Attempt::start(scope, self.remember).await?;
            let link = attempt.link();
            let redirected = tokio::sync::Notify::new();
            let focus = super::external::sign_in_focus().await;
            let result = tokio::select! {
                result = self.browser(link.as_str(), super::external::open_sign_in(&link), &redirected, focus) => result.map(|_| None),
                grant = attempt.receive(client, &redirected) => grant.map(Some),
            };
            match result {
                Ok(Some(grant)) => {
                    let Some(mut session) = self
                        .during_startup(Stage::Connecting, Session::exchange(client, grant, scope))
                        .await?
                    else {
                        return Ok(None);
                    };
                    let saved = session.saved.take();
                    if self.remember {
                        vault::store(binding, &saved.ok_or(Error::Exchange)?).await?;
                        session.remember(client, binding);
                    }
                    return Ok(Some(session));
                }
                Ok(None) => return Ok(None),
                Err(error @ (Error::Denied | Error::TimedOut)) => {
                    let message = if error == Error::Denied {
                        "Google access denied. Check the test account or try again."
                    } else {
                        "Sign-in timed out. Choose Retry to start again."
                    };
                    if self.startup(Stage::Retry(message)).await? != Open {
                        return Err(error);
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }

    async fn account(&mut self, mut session: impl Account) -> Result<&'static str, Error> {
        let exit = tokio::select! {
            biased;
            expired = session.watchdog() => expired.map_or(Err(()), |error| Ok(Err(error))),
            result = self.browse(&mut session) => Ok(result),
        };
        let deadline = session.expires();
        self.catalog_allowed = false;
        self.prepare_allowed = false;
        self.radio_allowed = false;
        self.stop_audio().await?;
        if matches!(exit, Ok(Err(Error::Expired))) && self.cache_client.is_some() {
            self.cache_failed = !self.clear_cache().await;
        }
        let exit = exit.map_err(|_| Error::Expired)??;
        if exit == Exit::Close {
            return Ok(if self.cache_failed {
                "Session closed. Playlist cache unavailable. Check cache permissions."
            } else if self.remember {
                "Session closed. Use vibes logout to forget this sign-in."
            } else {
                SIGNED_OUT
            });
        }
        let cleared = self.clear_cache().await;
        let forgotten = !self.remember || vault::clear().await.is_ok();
        // Once confirmed, even a deadline makes revocation uncertain. Never offer a retry.
        let revoke = self.wait(
            "Vibes   /   YouTube",
            &["Requesting revocation from Google..."],
            session.revoke(),
        );
        timeout_at(deadline, revoke)
            .await
            .map_err(|_| Error::Revoke)??
            .ok_or(Error::Revoke)?;
        Ok(if !forgotten {
            "Access revoked. Unlock the system keyring and run vibes logout."
        } else if cleared {
            "Google accepted the revocation request. Local session closed."
        } else {
            "Access revoked. Close other sessions and run vibes cache clear."
        })
    }

    async fn clear_cache(&self) -> bool {
        let Some(path) = self.cache_path.clone() else {
            return true;
        };
        // A 401 can drop the session while its last atomic write is finishing.
        // Let that writer release the lock. Never unlink under another session.
        for attempt in 0..=5 {
            let path = path.clone();
            match tokio::task::spawn_blocking(move || cache::clear(&path)).await {
                Ok(Ok(())) => return true,
                Ok(Err(e)) if e.kind() == io::ErrorKind::WouldBlock && attempt < 5 => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                _ => return false,
            }
        }
        false
    }

    async fn browse(&mut self, session: &mut impl Account) -> Result<Exit, Error> {
        self.browse_with(session, &mut DesktopPlayer).await
    }

    async fn external_player(
        &mut self,
        player: &mut impl Player,
        track: &TrackId,
        title: &str,
    ) -> Result<Action, Error> {
        let heading = "Vibes   /   YouTube Music   /   External player";
        let dismiss = [(Cancel, "Back"), QUIT];
        let title = clipped(title, 66);
        let mut command = Command::Open;
        loop {
            let pending = if command == Command::Open {
                "Opening the selected track in YouTube Music..."
            } else {
                "Checking for a matching desktop player..."
            };
            let waiting = [pending, "", &title];
            let status = tokio::select! {
                biased;
                state = player.send(track, command) => state,
                action = self.choose(heading, &waiting, &dismiss) => return action,
            };
            let message = match status {
                Status::Cancelled => return Ok(Cancel),
                Status::Opened => "Check YouTube Music and press Play there if needed.",
                Status::Sent => "Command sent. Check YouTube Music for playback.",
                Status::NoMatch => "No unique player for this track. Use YouTube Music directly.",
                Status::Unsupported => {
                    "This player does not support that control. Use YouTube Music."
                }
                Status::Unconfirmed => "No confirmation. Check YouTube Music before trying again.",
                Status::Manual => "Open this link in your browser to listen.",
            };
            let mut lines = vec!["Selected track", &title, "", message];
            let mut choices = Vec::new();
            let link;
            if status == Status::Manual
                || (command == Command::Open && status == Status::Unconfirmed)
            {
                link = track.browser_link();
                lines.push(&link);
            } else {
                lines.push("Keys work only while a single player reports this track.");
                choices.extend([
                    (Pause, "Pause / resume"),
                    (Previous, "Previous"),
                    (Next, "Next"),
                ]);
            }
            lines.extend([
                "",
                "YouTube Music uses its own account and queue.",
                "Going back or closing Vibes leaves the player open.",
            ]);
            choices.extend(dismiss);
            command = match self.choose(heading, &lines, &choices).await? {
                Pause => Command::Toggle,
                Previous => Command::Previous,
                Next => Command::Next,
                action => return Ok(action),
            };
        }
    }

    async fn load(
        &mut self,
        session: &mut impl Account,
        query: Read<'_>,
        mut first: Option<preload::Batch>,
    ) -> Result<Load, Error> {
        let mut list = PlaylistRead::new(query.source);
        loop {
            let read = list.query();
            let batch = match self
                .load_batch(session, read, list.page.rows.len(), first.take())
                .await?
            {
                Load::Page(batch) => batch,
                dismissed => return Ok(dismissed),
            };
            if let Err(message) = list.push(batch) {
                return Ok(Load::dismiss(
                    self.choose("Vibes   /   YouTube", &[message], &[(Cancel, "Back"), QUIT])
                        .await?,
                ));
            }
            if list.page.next.is_none() {
                return Ok(Load::Page(list.page));
            }
        }
    }

    async fn load_batch(
        &mut self,
        session: &mut impl Account,
        query: Read<'_>,
        loaded: usize,
        mut first: Option<preload::Batch>,
    ) -> Result<Load, Error> {
        let title = "Vibes   /   YouTube";
        let message = match query.source {
            Source::Entries(_) => "Loading playlist entries...",
            Source::Playlists => "Loading your playlists...",
        };
        let choices = [(Cancel, "Back"), QUIT];
        let progress = format!("{loaded} rows received");
        let lines = [message, &progress];
        loop {
            let result = tokio::select! {
                biased;
                page = async {
                    match first.take() {
                        Some(read) => read.await,
                        None => session.read(query.clone()).await,
                    }
                } => page,
                result = self.choose(title, &lines, &choices) => return Ok(Load::dismiss(result?)),
            };
            let (message, retryable) = match result.inspect_err(Error::warn) {
                Ok(page) => return Ok(Load::Page(page)),
                Err(Error::Network) => ("Cannot reach YouTube. Check your connection.", true),
                Err(Error::Response) => ("YouTube returned unreadable data.", true),
                Err(Error::Forbidden) => (
                    "Unavailable. Check your channel, API access and quota.",
                    false,
                ),
                Err(Error::Busy) => ("YouTube is busy or rate limited. Try again later.", false),
                Err(e) => return Err(e),
            };
            if !retryable {
                return Ok(Load::dismiss(
                    self.choose(title, &[message], &choices).await?,
                ));
            }
            let retry = "Retry continues loading this list.";
            let action = self
                .choose(
                    title,
                    &[message, retry],
                    &[(Open, "Retry"), (Cancel, "Back"), QUIT],
                )
                .await?;
            if action != Open {
                return Ok(Load::dismiss(action));
            }
        }
    }
}

enum Load {
    Page(Page),
    Dismissed,
    Close,
}

impl Load {
    fn dismiss(action: Action) -> Self {
        if action == Quit {
            Self::Close
        } else {
            Self::Dismissed
        }
    }
}

#[cfg(test)]
mod tests {
    mod info_tabs;
    mod playlist_edits;
    #[cfg(target_os = "linux")]
    mod soak;
    use super::*;
    use crossterm::event::{
        KeyCode::{Char, Down, Enter, Esc, F},
        KeyEvent, KeyModifiers,
    };
    use futures_util::stream;
    use ratatui::backend::TestBackend;
    use std::{collections::VecDeque, future::pending};

    const LISTS: &[u8] = br#"{"items":[
        {"id":"PRIVATE-ID","snippet":{"title":"First Light"}},
        {"id":"PRIVATE-ID-2","snippet":{"title":"Morning"}}
    ]}"#;
    const PARTIAL: &[u8] = br#"{"items":[{"id":"PRIVATE-ID","snippet":{"title":"First Light"}}],"nextPageToken":"PRIVATE-PAGE"}"#;

    struct Reply(Source, Option<&'static str>, Result<&'static [u8], Error>);

    #[derive(Default)]
    struct Fake {
        read_delay: Duration,
        tail_delay: Duration,
        replies: VecDeque<Reply>,
        owner_error: Option<Error>,
        refreshes: std::cell::RefCell<VecDeque<Reply>>,
        refresh_started: std::rc::Rc<tokio::sync::Notify>,
        songs_ready: std::rc::Rc<tokio::sync::Notify>,
        stall: bool,
        preload_delay: Duration,
        preloads: usize,
        deleted: Vec<String>,
        delete_failure: Option<Error>,
        inserted: Vec<(super::super::api::PlaylistId, TrackId)>,
        insert_failure: Option<(usize, Error)>,
        insert_stall: bool,
        posted: Vec<(TrackId, String, Option<String>)>,
        comment_reads: std::rc::Rc<std::cell::Cell<usize>>,
        revocations: Option<std::rc::Rc<std::cell::Cell<usize>>>,
    }

    impl Account for Fake {
        async fn owner(&mut self) -> Result<String, Error> {
            match self.owner_error.take() {
                Some(e) => Err(e),
                None => Ok("channel-test".into()),
            }
        }
        fn refresh(
            &self,
            job: super::super::api::Job,
        ) -> impl Future<Output = Result<Option<Page>, Error>> + 'static {
            use super::super::api::Job;
            let source = match job {
                Job::Collection => Source::Playlists,
                Job::Songs(id, _) => Source::Entries(id),
            };
            let Reply(expected, _, result) = self
                .refreshes
                .borrow_mut()
                .pop_front()
                .expect("unexpected refresh");
            assert!(source == expected);
            let songs_ready = self.songs_ready.clone();
            if source == Source::Playlists {
                self.refresh_started.notify_one();
            }
            async move {
                // Let the test open the cached list before delivering the refresh.
                tokio::task::yield_now().await;
                if matches!(source, Source::Entries(_)) {
                    songs_ready.notify_one();
                }
                Read { source, page: None }.parse(result?).map(Some)
            }
        }
        fn expires(&self) -> Instant {
            Instant::now() + Duration::from_millis(if self.stall { 150 } else { 2000 })
        }

        fn read(&mut self, query: Read<'_>) -> impl Future<Output = Result<Page, Error>> + 'static {
            let result = if self.stall {
                None
            } else {
                let Reply(source, page, result) =
                    self.replies.pop_front().expect("unexpected read");
                assert!(query.source == source);
                assert_eq!(query.page, page);
                Some(result.and_then(|bytes| query.clone().parse(bytes)))
            };
            let delay = if query.page.is_some() {
                self.tail_delay
            } else if query.source != Source::Playlists {
                self.read_delay
            } else {
                Duration::ZERO
            };
            async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                match result {
                    Some(result) => result,
                    None => pending().await,
                }
            }
        }

        fn preload(
            &mut self,
            query: Read<'static>,
        ) -> impl Future<Output = Result<Page, Error>> + 'static {
            let Reply(source, page, result) = self.replies.pop_front().expect("unexpected preload");
            assert!(query.source == source);
            assert!(page.is_none() && query.page.is_none());
            self.preloads += 1;
            let delay = self.preload_delay;
            async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                query.parse(result?)
            }
        }

        fn comments(
            &self,
            _: TrackId,
            parent: Option<String>,
        ) -> impl Future<Output = Result<Vec<super::super::api::Post>, Error>> + 'static {
            let count = self.comment_reads.clone();
            async move {
                count.set(count.get() + 1);
                Ok(vec![super::super::api::Post {
                    id: "abc".into(),
                    message: vibes::app::Comment {
                        author: "Test author".into(),
                        text: if parent.is_some() {
                            "Reply!".into()
                        } else {
                            "Hello!".into()
                        },
                        replies: 1,
                    },
                }])
            }
        }
        fn insert(
            &mut self,
            list: &super::super::api::PlaylistId,
            song: &TrackId,
        ) -> impl Future<Output = Result<super::super::api::Row, Error>> + 'static {
            self.inserted.push((list.clone(), song.clone()));
            let index = self.inserted.len();
            let stall = self.insert_stall;
            let failure = self.insert_failure.take_if(|(at, _)| *at == index);
            let song = song.clone();
            async move {
                if stall {
                    pending::<()>().await;
                }
                if let Some((_, error)) = failure {
                    return Err(error);
                }
                Ok(super::super::api::Row {
                    entry: Some(format!("inserted-{index}")),
                    title: "New song".into(),
                    track: Some(song),
                    ..Default::default()
                })
            }
        }
        async fn delete_entry(&mut self, entry: &str) -> Result<(), Error> {
            self.deleted.push(entry.into());
            self.delete_failure.take().map_or(Ok(()), Err)
        }
        fn channel(
            &mut self,
        ) -> impl std::future::Future<Output = Result<String, Error>> + 'static {
            std::future::ready(Ok("Test channel".into()))
        }
        async fn post(
            &mut self,
            track: &TrackId,
            parent: Option<&str>,
            text: &str,
        ) -> Result<(), Error> {
            self.posted
                .push((track.clone(), text.to_owned(), parent.map(str::to_owned)));
            Ok(())
        }

        async fn revoke(self) -> Result<(), Error> {
            if let Some(count) = self.revocations {
                count.set(count.get() + 1);
                return Ok(());
            }
            assert!(self.stall, "unexpected revocation");
            pending().await
        }
    }

    fn prompt(
        config: &Config,
        keys: impl IntoIterator<Item = KeyCode>,
    ) -> Prompt<'_, TestBackend, impl Stream<Item = io::Result<Event>> + Unpin> {
        timed_prompt(config, keys.into_iter().map(|code| (0, code)))
    }

    fn timed_prompt(
        config: &Config,
        keys: impl IntoIterator<Item = (u64, KeyCode)>,
    ) -> Prompt<'_, TestBackend, impl Stream<Item = io::Result<Event>> + Unpin> {
        timed_events(
            config,
            keys.into_iter().map(|(delay, code)| {
                let key = if code == Char('\x03') {
                    KeyEvent::new(Char('c'), KeyModifiers::CONTROL)
                } else if code == Char('\x0e') {
                    KeyEvent::new(Char('n'), KeyModifiers::CONTROL)
                } else if code == Char('\x04') {
                    KeyEvent::new(Char('d'), KeyModifiers::CONTROL)
                } else {
                    KeyEvent::from(code)
                };
                (delay, Event::Key(key))
            }),
        )
    }

    fn timed_events(
        config: &Config,
        events: impl IntoIterator<Item = (u64, Event)>,
    ) -> Prompt<'_, TestBackend, impl Stream<Item = io::Result<Event>> + Unpin> {
        let events = stream::iter(events)
            .then(|(delay_ms, event)| async move {
                if delay_ms != 0 {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
                tokio::task::yield_now().await;
                Ok(event)
            })
            .chain(stream::once(async {
                tokio::time::sleep(Duration::from_secs(3)).await;
                panic!("unexpected wait for input")
            }))
            .take_while(|event| {
                std::future::ready(
                    !matches!(event, Ok(Event::Key(key)) if key.code == KeyCode::Null),
                )
            });
        prompt_with_events(config, Box::pin(events))
    }

    fn prompt_with_events<E>(config: &Config, events: E) -> Prompt<'_, TestBackend, E> {
        Prompt {
            instance: None,
            cache_path: None,
            cache_failed: false,
            radio_allowed: false,
            prepare_allowed: false,
            cache_client: None,
            config: config.clone(),
            settings: None,
            guard: None,
            screen: Terminal::new(TestBackend::new(80, 24)).unwrap(),
            events,
            mono: false,
            authorized_audio: false,
            music_home: None,
            comments: false,
            remember: false,
            auto_resume: false,
            catalog_allowed: false,
            active: None,
        }
    }

    fn rendered(backend: &TestBackend) -> String {
        backend
            .buffer()
            .content
            .chunks(usize::from(backend.buffer().area.width.max(1)))
            .map(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn selected(backend: &TestBackend, title: &str) -> bool {
        let buf = backend.buffer();
        let base = buf[(0, 0)].bg;
        buf.content.chunks(usize::from(buf.area.width)).any(|row| {
            row.iter()
                .filter(|cell| {
                    (cell.bg != base || cell.fg == ratatui::style::Color::Magenta)
                        && cell.modifier.contains(ratatui::style::Modifier::BOLD)
                })
                .map(|cell| cell.symbol())
                .collect::<String>()
                .contains(title)
        })
    }

    struct FakePlayer(Status, Vec<Command>);

    impl Player for FakePlayer {
        async fn send(&mut self, track: &TrackId, command: Command) -> Status {
            assert_eq!(
                track.browser_link(),
                "https://music.youtube.com/watch?v=aZ03x-_9876&hl=en"
            );
            self.1.push(command);
            self.0
        }
    }

    #[tokio::test]
    async fn input_failure_is_redacted_and_distinct_from_a_clean_end_of_input() {
        let config = Config::default();
        let events = stream::iter([Err(io::Error::other("CANARY"))]);
        let mut ui = prompt_with_events(&config, events);
        let error = ui.choose("Test", &[], &[QUIT]).await.unwrap_err();
        assert_eq!(error.diagnostic_code(), "input_read");
        assert_eq!(error.details().1, "terminal_error");
        assert!(!format!("{error:?}").contains("CANARY"));
        let mut closed = prompt_with_events(&config, stream::empty());
        assert_eq!(closed.choose("Test", &[], &[QUIT]).await, Ok(Quit));
    }

    #[tokio::test]
    async fn playback_task_failure_is_distinct_from_drawing_and_setup() {
        let config = Config::default();
        let mut ui = prompt(&config, []);
        let intent = vibes::playback::Player::local(&[1], true).intent();
        let (active, _) = Active::simulated(intent, vibes::playback::Status::Playing);
        active.abort_for_test().await;
        ui.active = Some(active);
        let error = ui.stop_audio().await.unwrap_err();
        assert_eq!(error.diagnostic_code(), "playback_task");
        assert_eq!(Error::from(Failure::Draw).diagnostic_code(), "frame_draw");
        assert_eq!(
            Error::from(Failure::Setup).diagnostic_code(),
            "terminal_setup"
        );
    }

    #[tokio::test]
    async fn prompt_sequences_use_the_remapped_cancel_key() {
        let config = Config::parse("schema_version=1\n[keys]\ncancel='F3'\nopen='g Esc'").unwrap();
        let mut ui = prompt(&config, [Char('g'), F(3), Char('g'), Esc]);
        let result = ui
            .choose("Test", &[], &[(Open, "Open"), (Cancel, "Cancel")])
            .await
            .unwrap();
        assert_eq!(result, Open);
    }

    #[tokio::test]
    async fn personal_music_is_disclosed_before_acceptance_without_exposing_the_path() {
        let config = Config::default();
        for audio in [false, true] {
            let mut ui = prompt(&config, [Esc]);
            ui.music_home = Some("CANARY-session.json".into());
            ui.authorized_audio = audio;
            assert!(!ui.consent(false).await.unwrap());
            let screen = rendered(ui.screen.backend());
            assert!(screen.contains("Personalized") && screen.contains("suspension"));
            assert!(screen.contains("Related") && screen.contains("Browse"));
            assert!(!screen.contains("CANARY"));
            assert!(!ui.prepare_allowed && !ui.catalog_allowed && !ui.radio_allowed);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn restored_login_uses_the_selected_home_even_without_a_disk_cache() {
        let config = Config::default();
        let dir = tempfile::tempdir().unwrap();
        let file = dir
            .path()
            .canonicalize()
            .unwrap()
            .join("CANARY-session.json");
        for (personal, label) in [(false, "Home"), (true, "For You")] {
            if personal {
                use std::os::unix::fs::PermissionsExt;
                std::fs::write(&file, br#"{"Cookie":"CANARY"}"#).unwrap();
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
            }
            // Deliver Browse after the simulated account and playlist reads.
            let mut ui = timed_prompt(&config, [(50, Char('a')), (0, KeyCode::Null)]);
            ui.remember = true;
            ui.authorized_audio = true;
            ui.music_home = personal.then(|| file.clone());
            let account = Fake {
                replies: [Reply(Source::Playlists, None, Ok(LISTS))].into(),
                ..Fake::default()
            };
            ui.login(async { Ok(Some(account)) }, async |_| {
                panic!("unexpected browser")
            })
            .await
            .unwrap();
            let screen = rendered(ui.screen.backend());
            assert!(
                screen.contains(label) && screen.contains("Explore"),
                "{screen}"
            );
            assert!(!screen.contains("CANARY"));
        }
    }

    #[tokio::test]
    async fn missing_music_input_is_reported_at_login_before_browse() {
        let config = Config::default();
        let mut ui = prompt(&config, [KeyCode::Null]);
        ui.remember = true;
        ui.authorized_audio = true;
        let dir = tempfile::tempdir().unwrap();
        ui.music_home = Some(dir.path().canonicalize().unwrap().join("CANARY-missing"));
        ui.login(async { Ok(Some(Fake::default())) }, async |_| {
            panic!("unexpected browser")
        })
        .await
        .unwrap();
        let screen = rendered(ui.screen.backend());
        assert!(
            screen.contains("Music session file missing") && screen.contains("Public Browse"),
            "{screen}"
        );
        assert!(!screen.contains("CANARY"));
    }

    #[tokio::test]
    async fn signed_in_sections_skip_public_cache_and_never_replace_it() {
        use super::super::{
            catalog::browse::{BrowseSession, Feed, GROUPS},
            library::Library,
        };
        use super::loading::{Loading, ResultPage};
        use vibes::app::{App, music::MusicRequest};

        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let mut library = Library::default();
        library.cache = Some(cache::Cache::open(&path, cache::owner("test", "channel")).unwrap());
        library
            .store(Read::default().parse(LISTS).unwrap(), None)
            .unwrap();
        let public = r#"[{"title":"Public","cards":[{"title":"Mix","folder":"playlist","key":"RD0000000000"}]}]"#;
        for group in 0..GROUPS.len() {
            let cache = library.cache.as_mut().unwrap();
            cache.record_menu(group, public.into());
            assert_eq!(cache.menu(group), Some(public));
        }
        library
            .cache
            .as_mut()
            .unwrap()
            .checkpoint(true)
            .await
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        library.browse_session = Some(BrowseSession {
            file: "unused".into(),
            channel: "channel".into(),
        });
        let mut app = App::music(Config::default(), true);
        app.set_browse_groups(&["For You", "Explore", "Charts"]);
        for group in 0..GROUPS.len() {
            let mut loading = Loading::default();
            loading
                .browse(&mut app, MusicRequest::Sections { group }, &mut library)
                .unwrap();
            assert!(loading.opening() && !library.feeds.contains_key(&group));
            let feed = Feed::from_response(public.replace("Public", "PRIVATE").into_bytes(), true)
                .unwrap();
            loading
                .complete(
                    ResultPage::Sections(group, Ok(feed)),
                    &mut app,
                    &mut library,
                )
                .unwrap();
            assert_eq!(library.feeds[&group][0].title, "PRIVATE");
            assert!(app.notice.contains("Music channel verified"));
            loading
                .complete(
                    ResultPage::Sections(group, Err("Invalid session")),
                    &mut app,
                    &mut library,
                )
                .unwrap();
            assert_eq!(app.notice, "Invalid session");
            assert_eq!(library.feeds[&group][0].title, "PRIVATE");
            let cache = library.cache.as_mut().unwrap();
            assert_eq!(cache.menu(group), Some(public));
        }
        let cache = library.cache.as_mut().unwrap();
        cache.checkpoint(true).await.unwrap();
        assert_eq!(std::fs::read(path).unwrap(), before);
    }

    #[tokio::test]
    async fn remember_requires_agreement_and_never_restores_on_the_first_opt_in() {
        let config = Config::default();
        for (keys, accepted, checked) in [
            (vec![Char(' '), Esc], false, false),
            (vec![Char(' '), Char(' '), Enter], true, false),
            (vec![Char(' '), Char('?'), Esc, Enter], true, true),
            (
                vec![
                    KeyCode::Tab,
                    KeyCode::Tab,
                    KeyCode::Tab,
                    KeyCode::Tab,
                    KeyCode::Tab,
                    Enter, // Read Security and Privacy without accepting.
                    Esc,
                    KeyCode::Tab, // Remember me
                    Enter,
                    KeyCode::Tab,
                    Enter,
                ],
                true,
                true,
            ),
        ] {
            let mut ui = prompt(&config, keys);
            let mut opened = false;
            ui.login(
                async { panic!("no keyring lookup before opt-in") },
                async |ui| {
                    opened = true;
                    assert_eq!(ui.remember, checked);
                    Ok(None::<Fake>)
                },
            )
            .await
            .unwrap();
            assert_eq!(opened, accepted);
            assert_eq!(ui.remember, checked);
        }
    }

    #[tokio::test]
    async fn automatic_lookup_miss_does_not_preselect_replacing_a_different_grant() {
        let config = Config::default();
        let mut ui = prompt(&config, [Esc]);
        ui.auto_resume = true;
        let mut looked_up = false;
        ui.login(
            async {
                looked_up = true;
                Ok(None::<Fake>)
            },
            async |_| panic!("declined"),
        )
        .await
        .unwrap();
        assert!(looked_up);
        assert!(rendered(ui.screen.backend()).contains("[ ] Remember me"));
        let mut ui = prompt(&config, [Char(' '), Enter]);
        ui.remember = true;
        assert!(ui.consent(true).await.unwrap());
        assert!(!ui.remember);
        assert!(rendered(ui.screen.backend()).contains("Expired"));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test(start_paused = true)]
    async fn remembered_restore_enables_the_next_plain_launch() {
        use vibes::config::files::{Source as ConfigSource, music::MusicSource, sign_in};

        // Use the real state-file code in an isolated process, with fake
        // sessions and no desktop bus. Never change the test runner's home.
        if std::env::var_os("VIBES_TEST_RESUME_CHILD").is_none() {
            let home = tempfile::tempdir().unwrap();
            let root = home.path().canonicalize().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .env_clear()
                .env("HOME", &root)
                .env("XDG_STATE_HOME", &root)
                .env("VIBES_TEST_RESUME_CHILD", "1")
                .args(["--exact", std::thread::current().name().unwrap()])
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(
                std::fs::read_to_string(root.join("vibes/remember-youtube")).unwrap(),
                "enabled\n"
            );
            return;
        }

        let config = Config::default();
        for (explicit, persist) in [(true, false), (true, true), (false, true)] {
            let mut ui = timed_prompt(&config, [(5, Char('\x03')), (0, Enter)]);
            ui.authorized_audio = true;
            ui.remember = explicit;
            let source = if persist {
                ConfigSource::User(vibes::config::files::default_path().unwrap())
            } else {
                ConfigSource::BuiltIn
            };
            ui.settings = Some(crate::settings::Settings::new(source, Default::default()).0);
            if explicit {
                assert_eq!(sign_in::choice().unwrap(), None);
            } else {
                assert_eq!(MusicSource::last().unwrap(), Some(MusicSource::YouTube));
                ui.auto_resume = vault::automatic().await;
            }
            let account = Fake {
                replies: [Reply(Source::Playlists, None, Ok(LISTS))].into(),
                ..Fake::default()
            };
            ui.login(async { Ok(Some(account)) }, async |_| {
                panic!("unexpected browser")
            })
            .await
            .unwrap();
            assert_eq!(sign_in::choice().unwrap(), persist.then_some(true));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn verified_saved_access_opens_playlists_without_agreement_or_browser() {
        let config = Config::default();
        // Both login waits share the input stream. Send Down only after the
        // immediately ready grant and channel checks have finished.
        let mut ui = timed_prompt(&config, [(1, Down), (0, Char('\x03')), (0, Enter)]);
        ui.auto_resume = true;
        ui.authorized_audio = true;
        let account = Fake {
            replies: [Reply(Source::Playlists, None, Ok(LISTS))].into(),
            ..Fake::default()
        };
        let result = ui
            .login(async { Ok(Some(account)) }, async |_| {
                panic!("a validated account should not open the browser")
            })
            .await
            .unwrap();
        assert!(result.contains("vibes logout"));
        let screen = rendered(ui.screen.backend());
        assert!(screen.contains("First Light") && screen.contains("Morning"));
        assert!(selected(ui.screen.backend(), "Morning"));
        assert!(!ui.prepare_allowed && !ui.radio_allowed && !ui.catalog_allowed);
    }

    #[tokio::test]
    async fn missing_grant_needs_agreement_and_validation_failure_never_launches_browser() {
        let config = Config::default();
        let mut ui = prompt(&config, [Esc]);
        ui.remember = true;
        let result = ui
            .login(async { Ok(None::<Fake>) }, async |_| panic!("declined"))
            .await
            .unwrap();
        assert!(result.contains("cancelled"));
        let screen = rendered(ui.screen.backend());
        assert!(screen.contains("Agree & sign in"));
        assert!(screen.contains("OS keyring") && !screen.contains("Tokens stay in memory"));

        let mut ui = prompt(&config, [Esc]);
        ui.remember = true;
        let result = ui
            .login(
                async { Err::<Option<Fake>, _>(Error::Network) },
                async |_| panic!("network failure must not trigger browser authorization"),
            )
            .await;
        assert_eq!(result, Err(Error::Network));
        assert!(!rendered(ui.screen.backend()).contains("Agree & sign in"));
    }

    #[tokio::test]
    async fn one_private_decision_opens_the_account_in_the_player() {
        let config = Config::default();
        let mut ui = prompt(
            &config,
            [
                Char('?'),
                Down,
                Enter,
                Esc,
                Enter,
                Down,
                Char('\x03'),
                Enter,
            ],
        );
        ui.authorized_audio = true;
        ui.comments = true;
        let result = ui
            .login(std::future::pending(), async |ui| {
                let summary = rendered(ui.screen.backend());
                assert!(summary.contains("Agree & sign in"));
                assert!(summary.contains("Your posts appear publicly under your channel name."));
                assert!(summary.contains("Google grants more access than Vibes uses."));
                assert!(summary.contains("Cache off"));
                assert!(ui.prepare_allowed && ui.radio_allowed && ui.catalog_allowed);

                Ok(Some(Fake {
                    replies: [Reply(Source::Playlists, None, Ok(LISTS))].into(),
                    ..Fake::default()
                }))
            })
            .await;
        assert_eq!(result, Ok(SIGNED_OUT));
        let player = rendered(ui.screen.backend());
        assert!(
            player.contains("First Light") && player.contains("Morning"),
            "{player}"
        );
        assert!(selected(ui.screen.backend(), "Morning"));
        assert!(!player.contains("Agree & sign in"));
        assert!(ui.active.is_none());
        assert!(!ui.prepare_allowed && !ui.radio_allowed && !ui.catalog_allowed);
    }

    #[tokio::test]
    async fn compact_login_returns_from_details_before_accepting() {
        let config = Config::default();
        let mut ui = prompt(&config, [Char('?'), Down, Enter, Esc, Enter]);
        ui.authorized_audio = true;
        ui.screen.backend_mut().resize(60, 16);
        assert!(ui.consent(false).await.unwrap());
        let frame = rendered(ui.screen.backend());
        assert!(frame.contains("Agree & sign in"), "{frame}");
    }

    #[tokio::test]
    async fn minimum_size_pages_with_keys_and_wheel_before_enabling_actions() {
        use crossterm::event::{MouseEvent, MouseEventKind::ScrollDown};
        let config = Config::default();
        let wheel = || {
            Event::Mouse(MouseEvent {
                kind: ScrollDown,
                column: 20,
                row: 10,
                modifiers: KeyModifiers::NONE,
            })
        };
        let key = |code: KeyCode| Event::Key(code.into());
        for next in [wheel(), key(Down)] {
            let mut ui = timed_events(
                &config,
                [(0, key(Enter)), (0, next), (0, key(Enter)), (0, key(Esc))],
            );
            ui.screen.backend_mut().resize(40, 20);
            let mut lines = vec!["Text"; 21];
            lines.push("Last line");
            assert_eq!(
                ui.choose("Details", &lines, &[(Open, "Accept"), (Cancel, "Back")])
                    .await,
                Ok(Open)
            );
            let text = rendered(ui.screen.backend());
            assert!(text.contains("Last line") && text.contains("2/2"), "{text}");
        }
        let mut ui = timed_events(
            &config,
            [(0, key(Char('?'))), (0, wheel()), (0, key(KeyCode::Null))],
        );
        ui.screen.backend_mut().resize(40, 20);
        assert_eq!(
            ui.startup(Stage::Consent { expired: false }).await,
            Ok(Quit)
        );
        let text = rendered(ui.screen.backend());
        assert!(
            text.contains("2/") && !text.contains("Agree & sign in"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn minimum_size_keeps_long_playlist_labels_and_decision_visible() {
        let config = Config::default();
        let mut ui = prompt(&config, [Enter, Esc]);
        ui.screen.backend_mut().resize(40, 20);
        let name = "海".repeat(26);
        let lines = [
            format!("Channel    {name} A"),
            format!("Playlist   {name} B"),
            format!("Song       {name} C"),
        ];
        assert_eq!(
            ui.confirm_playlist(
                "Save to YouTube Music?",
                &lines.each_ref().map(String::as_str),
                (Open, "Save")
            )
            .await,
            Ok(Open)
        );
        let frame = rendered(ui.screen.backend());
        assert!(
            frame.contains("Save") && frame.contains("Cancel") && frame.matches('海').count() == 78,
            "{frame}"
        );
    }

    #[tokio::test]
    async fn tiny_login_ignores_acceptance_and_keeps_cancel() {
        let config = Config::default();
        let mut ui = prompt(&config, [Enter, Esc]);
        ui.authorized_audio = true;
        ui.screen.backend_mut().resize(40, 10);
        assert!(!ui.consent(false).await.unwrap());
        assert!(!ui.prepare_allowed && !ui.catalog_allowed);
    }

    #[tokio::test]
    async fn permission_can_be_declined_before_account_access() {
        let config = Config::default();
        let mut ui = prompt(&config, [Esc]);
        ui.authorized_audio = true;
        assert!(!ui.consent(false).await.unwrap());
        let frame = rendered(ui.screen.backend());
        assert!(frame.contains("I have provider permission"));
        assert!(frame.contains("~15s intros from queued songs"));
        assert!(frame.contains("Open source tools use song links"));
        assert!(frame.contains("searches and song IDs"));
        assert!(!ui.prepare_allowed);
        assert!(ui.active.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn browser_handoff_waits_for_a_visit_and_offers_one_fallback() {
        let config = Config::default();
        let link = "http://127.0.0.1:12345/test-launch";
        for (opened, delay, expected) in [
            (true, 50, "Opening your browser"),
            (true, 4100, link),
            (false, 50, link),
        ] {
            let mut ui = timed_prompt(&config, [(delay, Esc)]);
            let mut launches = 0;
            let launch = async {
                launches += 1;
                opened.then_some(())
            };
            let redirected = tokio::sync::Notify::new();
            assert_eq!(
                ui.browser(link, launch, &redirected, async { panic!("no visit yet") })
                    .await,
                Ok(Cancel)
            );
            let frame = rendered(ui.screen.backend());
            assert!(frame.contains(expected));
            assert_eq!(frame.contains(link), expected == link);
            assert_eq!(launches, 1);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn browser_page_lives_only_until_visit_cancel_or_manual_fallback() {
        let config = Config::default();
        for (visit, delay) in [(true, 500), (false, 500), (false, 5000)] {
            let mut ui = timed_prompt(&config, [(delay, Esc)]);
            let redirected = tokio::sync::Notify::new();
            let page = std::rc::Rc::new(());
            let weak = std::rc::Rc::downgrade(&page);
            let check = async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                assert!(weak.upgrade().is_some());
                if visit {
                    redirected.notify_one();
                }
                tokio::time::sleep(Duration::from_millis(4100)).await;
                assert!(weak.upgrade().is_none());
            };
            let focus = async {
                assert!(visit);
                assert!(weak.upgrade().is_none());
            };
            let link = "http://127.0.0.1:12345/test-launch";
            let (result, ()) = tokio::join!(
                ui.browser(link, std::future::ready(Some(page)), &redirected, focus),
                check
            );
            assert_eq!(result, Ok(Cancel));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn browser_visit_retires_link_even_if_the_portal_has_not_replied() {
        let config = Config::default();
        let mut ui = timed_prompt(&config, [(5000, Esc)]);
        let redirected = tokio::sync::Notify::new();
        let launch = async {
            redirected.notify_one();
            pending::<Option<()>>().await
        };
        let link = "http://127.0.0.1:12345/test-launch";
        let mut focused = false;
        let focus = async {
            focused = true;
            pending().await
        };
        assert_eq!(
            ui.browser(link, launch, &redirected, focus).await,
            Ok(Cancel)
        );
        assert!(focused);
        let frame = rendered(ui.screen.backend());
        assert!(frame.contains("Finish signing in with Google"));
        assert!(!frame.contains(link));
    }

    #[tokio::test]
    async fn handoff_preserves_selected_row_and_account_across_player_and_details() {
        let config =
            Config::parse("schema_version=1\n[keys]\npause='F6'\nnext='F7'\nartist='i'").unwrap();
        let mut ui = prompt(
            &config,
            [
                Enter,
                F(6),
                Down,
                Char(' '),
                F(6),
                F(6),
                F(7),
                Char('Q'),
                Esc,
                Char('i'),
                F(6),
                Esc,
                Char('\x03'),
                Enter,
            ],
        );
        let entries = br#"{"items":[
            {"snippet":{"title":"Missing ID","description":"https://example.org"}},
            {"snippet":{"title":"Selected song","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}}
        ]}"#;
        let mut account = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(LISTS)),
                Reply(
                    Read::default().parse(LISTS).unwrap().rows[0]
                        .playlist
                        .clone()
                        .map(Source::Entries)
                        .unwrap(),
                    None,
                    Ok(entries),
                ),
            ]
            .into(),
            ..Fake::default()
        };
        let mut player = FakePlayer(Status::Opened, vec![]);
        assert_eq!(
            ui.browse_with(&mut account, &mut player).await,
            Ok(Exit::Close)
        );
        assert!(account.replies.is_empty());
        assert_eq!(
            player.1,
            [
                Command::Open,
                Command::Toggle,
                Command::Next,
                Command::Previous,
                Command::Open
            ]
        );
        let text = rendered(ui.screen.backend());
        assert!(
            selected(ui.screen.backend(), "Selected song") && text.contains("F6  External player"),
            "{text}"
        );
        assert!(text.contains("TRACKS") && text.contains("Playlists") && text.contains("Search"));
        assert!(!text.contains("PRIVATE") && !text.contains("aZ03x-_9876"));
    }

    fn songs(index: usize) -> Fake {
        let id = Read::default().parse(LISTS).unwrap().rows[index]
            .playlist
            .clone()
            .unwrap();
        let entries = br#"{"items":[
            {"snippet":{"title":"Same title","videoOwnerChannelTitle":"First channel","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}},
            {"snippet":{"title":"Missing ID"}},
            {"snippet":{"title":"Same title","videoOwnerChannelTitle":"Second channel","resourceId":{"kind":"youtube#video","videoId":"bZ03x-_9876"}}}
        ]}"#;
        Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(LISTS)),
                Reply(Source::Entries(id), None, Ok(entries)),
            ]
            .into(),
            ..Fake::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn settled_selection_reuses_ready_or_running_first_batch_and_opens_once() {
        let config = Config::default();
        for delay in [0, 250] {
            let mut account = songs(1);
            account.preload_delay = Duration::from_millis(delay);
            let Reply(source, _, last) = account.replies.pop_back().unwrap();
            account
                .replies
                .push_back(Reply(source.clone(), None, Ok(PARTIAL)));
            account
                .replies
                .push_back(Reply(source, Some("PRIVATE-PAGE"), last));
            let mut ui = timed_prompt(
                &config,
                [
                    (300, Down), // moving before the deadline skips the first row
                    (500, Enter),
                    (300, Esc),
                    (600, Enter), // the complete playlist now comes from the library
                    (0, KeyCode::Null),
                ],
            );
            assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
            assert_eq!(account.preloads, 1);
            assert!(account.replies.is_empty());
            let frame = rendered(ui.screen.backend());
            assert!(
                frame.contains("Morning") && frame.contains("Same title"),
                "{frame}"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn preload_stops_at_one_batch_and_never_opens_or_plays_the_selection() {
        let config = Config::default();
        let mut account = songs(0);
        let Reply(source, _, _) = account.replies.pop_back().unwrap();
        account.replies.push_back(Reply(source, None, Ok(PARTIAL)));
        let mut ui = timed_prompt(
            &config,
            [(600, Down), (100, KeyCode::Up), (600, KeyCode::Null)],
        );
        let mut player = FakePlayer(Status::Opened, vec![]);
        assert_eq!(
            ui.browse_with(&mut account, &mut player).await,
            Ok(Exit::Close)
        );
        assert_eq!(account.preloads, 1);
        assert!(player.1.is_empty() && account.replies.is_empty());
        assert!(selected(ui.screen.backend(), "First Light"));
    }

    #[tokio::test(start_paused = true)]
    async fn moving_cancels_slow_preloads_and_still_counts_them_against_the_limit() {
        let config = Config::default();
        let mut account = Fake {
            replies: [Reply(Source::Playlists, None, Ok(LISTS))].into(),
            preload_delay: Duration::from_millis(700),
            ..Fake::default()
        };
        let lists = Read::default().parse(LISTS).unwrap();
        for row in lists.rows.iter().cycle().take(16) {
            let id = row.playlist.clone().unwrap();
            account
                .replies
                .push_back(Reply(Source::Entries(id), None, Err(Error::Expired)));
        }
        // Each read starts after 450 ms and is still pending when the user
        // moves. A stale completion would prematurely end this session.
        let moves = [(500, Down), (500, KeyCode::Up)]
            .into_iter()
            .cycle()
            .take(18);
        let mut ui = timed_prompt(&config, moves.chain([(1500, KeyCode::Null)]));
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        assert_eq!(account.preloads, 16);
        assert!(account.replies.is_empty());
        assert!(selected(ui.screen.backend(), "First Light"));
    }

    #[tokio::test(start_paused = true)]
    async fn preload_failure_stops_speculation_and_expired_access_ends_the_session() {
        let config = Config::default();
        for error in [Error::Busy, Error::Expired] {
            let expired = error == Error::Expired;
            let mut account = songs(0);
            let Reply(source, _, _) = account.replies.pop_back().unwrap();
            account.replies.push_back(Reply(source, None, Err(error)));
            let mut ui = timed_prompt(&config, [(600, Down), (600, KeyCode::Null)]);
            let result = ui.browse(&mut account).await;
            assert_eq!(account.preloads, 1);
            if expired {
                assert_eq!(result, Err(Error::Expired));
            } else {
                assert_eq!(result, Ok(Exit::Close));
                assert!(selected(ui.screen.backend(), "Morning"));
            }
        }
    }

    #[tokio::test]
    async fn manual_radio_opens_from_cache_and_only_successful_refresh_replaces_it() {
        use super::super::{catalog::Query, library::Library};
        use loading::{Loading, ResultPage};
        use vibes::app::{
            App,
            music::{CatalogQuery::Radio, MusicRequest::*},
        };

        let config = Config::default();
        let mut ui = prompt(&config, [KeyCode::Null]);
        let mut app = App::music(config.clone(), true);
        let mut account = songs(0);
        let mut external = FakePlayer(Status::Opened, vec![]);
        let mut library = Library::default();
        let mut loading = Loading::default();
        let root = library
            .store(account.read(Read::default()).await.unwrap(), None)
            .unwrap();
        app.show_music(root.clone());
        ui.handle_request(
            Catalog(Radio(None)),
            &mut app,
            &mut library,
            &mut loading,
            &mut account,
            &mut external,
        )
        .await
        .unwrap();
        assert!(app.notice.contains("Select a song"));
        assert!(!ui.catalog_allowed && !loading.opening());

        let entries = account.read(library.entries(0, 0).unwrap()).await.unwrap();
        let rows = entries.rows.clone();
        app.show_music(library.store(entries, Some(0)).unwrap());
        app.play_music(1);
        let playing = app.player.intent();
        let seed = Radio(Some(1));
        ui.catalog_allowed = true;
        // Complete the pending request with local rows without polling the helper.
        ui.handle_request(
            Catalog(seed.clone()),
            &mut app,
            &mut library,
            &mut loading,
            &mut account,
            &mut external,
        )
        .await
        .unwrap();
        assert!(loading.opening());
        let result =
            |library: &Library, rows: Result<Vec<crate::youtube::api::Row>, &'static str>| {
                let cards = rows.map(|rows| {
                    rows.into_iter()
                        .map(crate::youtube::catalog::browse::Card::Song)
                        .collect()
                });
                ResultPage::Catalog(seed.clone(), Query::new(&seed, library).unwrap(), cards)
            };
        loading
            .complete(result(&library, Ok(rows.clone())), &mut app, &mut library)
            .unwrap();
        let original = app.music_page().unwrap().key.unwrap();
        for reply in [Err("Offline"), Ok(vec![]), Ok(rows)] {
            app.show_music(root.clone());
            ui.handle_request(
                Catalog(Radio(None)),
                &mut app,
                &mut library,
                &mut loading,
                &mut account,
                &mut external,
            )
            .await
            .unwrap();
            assert!(!loading.opening());
            assert_eq!(app.music_page().unwrap().key, Some(original));
            let refresh = RefreshCatalog {
                page: original,
                seed: None,
            };
            ui.handle_request(
                refresh.clone(),
                &mut app,
                &mut library,
                &mut loading,
                &mut account,
                &mut external,
            )
            .await
            .unwrap();
            assert!(loading.opening() && loading.duplicate(&mut app, &refresh));
            assert_eq!(app.music_page().unwrap().key, Some(original));
            loading
                .complete(result(&library, reply), &mut app, &mut library)
                .unwrap();
            assert_eq!(app.player.intent(), playing);
        }
        let latest = library.cached_catalog(&Radio(Some(3))).unwrap();
        assert_ne!(latest.key, Some(original));
        assert_eq!(app.music_page().unwrap().key, latest.key);
        assert_eq!(library.mix_query(latest.key.unwrap(), None), Some(seed));
        assert!(external.1.is_empty());
    }

    #[tokio::test]
    async fn cancel_catalog_permission_keeps_the_library_private() {
        let config = Config::parse("schema_version=1\n[keys]\nmusic_search='g s'").unwrap();
        let mut ui = prompt(
            &config,
            [Char('g'), Char('s'), Char('x'), Enter, Esc, KeyCode::Null],
        );
        let mut account = songs(0);
        let mut external = FakePlayer(Status::Opened, vec![]);
        ui.browse_with(&mut account, &mut external).await.unwrap();
        assert!(!ui.catalog_allowed);
        assert_eq!(account.replies.len(), 1);
        assert!(external.1.is_empty());
        assert!(account.posted.is_empty());
    }

    #[tokio::test]
    async fn local_lyrics_remain_accessible_without_granting_catalog_permission() {
        let config = Config::parse("schema_version=1\n[keys]\nlocal_lyrics='F3'").unwrap();
        let mut ui = prompt(&config, [Enter, KeyCode::F(3), KeyCode::Null]);
        let mut account = songs(0);
        let mut external = FakePlayer(Status::Opened, vec![]);
        ui.browse_with(&mut account, &mut external).await.unwrap();
        assert!(!ui.catalog_allowed);
        assert!(rendered(ui.screen.backend()).contains("local .lrc or .txt path"));
    }

    #[tokio::test(start_paused = true)]
    async fn help_cancels_pending_comments_and_resumes_once() {
        let config = Config::parse("schema_version=1\n[keys]\ncomments='F3'").unwrap();
        for (elapsed, resume, expected) in [(349, false, 0), (349, true, 1), (351, true, 1)] {
            let mut keys = vec![(0, Enter), (0, F(3)), (elapsed, Char('?'))];
            if resume {
                keys.push((500, Esc));
            }
            keys.push((500, KeyCode::Null));
            let mut ui = timed_prompt(&config, keys);
            ui.comments = true;
            let mut account = songs(0);
            let mut external = FakePlayer(Status::Opened, vec![]);
            ui.browse_with(&mut account, &mut external).await.unwrap();
            assert_eq!(account.comment_reads.get(), expected, "{elapsed}, {resume}");
            assert_eq!(
                rendered(ui.screen.backend()).contains("Test author"),
                resume
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn opening_public_comments_reads_the_song_without_posting() {
        let config = Config::parse("schema_version=1\n[keys]\ncomments='g c'").unwrap();
        let mut ui = timed_prompt(
            &config,
            [
                (0, Enter),
                (0, Char('g')),
                (0, Char('c')),
                (500, KeyCode::Null),
            ],
        );
        ui.comments = true;
        let mut account = songs(0);
        let mut external = FakePlayer(Status::Opened, vec![]);
        ui.browse_with(&mut account, &mut external).await.unwrap();
        let screen = rendered(ui.screen.backend());
        assert!(
            screen.contains("Test author") && screen.contains("Hello!"),
            "{screen}"
        );
        assert!(account.posted.is_empty());
        assert!(external.1.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn submitting_a_reply_targets_the_open_parent_once() {
        let config = Config::parse("schema_version=1\n[keys]\ncomments='F3'").unwrap();
        let mut ui = timed_prompt(
            &config,
            [
                (0, Enter),
                (0, KeyCode::F(3)),
                (500, Enter),
                (500, Enter),
                (0, Char('X')),
                (0, Down),
                (0, Enter),
                (100, KeyCode::Null),
            ],
        );
        ui.comments = true;
        let mut account = songs(0);
        let mut external = FakePlayer(Status::Opened, vec![]);
        ui.browse_with(&mut account, &mut external).await.unwrap();
        assert_eq!(account.posted.len(), 1, "{}", rendered(ui.screen.backend()));
        let (track, body, parent) = &account.posted[0];
        assert_eq!(track.as_str(), "aZ03x-_9876");
        assert_eq!(body, "X");
        assert_eq!(parent.as_deref(), Some("abc"));
    }

    #[tokio::test]
    async fn related_is_permission_scoped_and_reuses_queued_recordings() {
        use super::super::library::Library;
        use vibes::app::App;
        let mut account = songs(0);
        let mut library = Library::default();
        let root = library
            .store(account.read(Read::default()).await.unwrap(), None)
            .unwrap();
        let entries = account.read(library.entries(0, 0).unwrap()).await.unwrap();
        let mut results = entries.rows.clone();
        let config = Config::parse("schema_version=1\n[keys]\nrelated='F3'").unwrap();
        let mut app = App::music(config, true);
        app.resize(120, 35);
        app.show_music(root);
        app.show_music(library.store(entries, Some(0)).unwrap());
        app.play_music(1);
        app.input(KeyCode::F(3).into(), 0);
        assert_eq!(app.related_target(), Some(1));
        let mut related = related::Related::default();
        related.sync(&mut app, &mut library, false, None);
        related.complete(&mut app, &mut library, Ok(results.clone()));
        app.input(Enter.into(), 0);
        assert_eq!(
            app.take_music_request(),
            Some(vibes::app::music::MusicRequest::OnlineRelated)
        );
        related.sync(&mut app, &mut library, true, None);
        app.input(Char('?').into(), 1);
        related.complete(&mut app, &mut library, Ok(results.clone()));
        related.sync(&mut app, &mut library, true, None);
        app.input(Esc.into(), 2);
        related.sync(&mut app, &mut library, true, None);
        results[1].track = TrackId::parse("cZ03x-_9876".into());
        results[1].channel = Some("First channel - Topic".into());
        results.swap(1, 2);
        related.complete(&mut app, &mut library, Ok(results));
        let append = KeyEvent::new(Char('n'), KeyModifiers::CONTROL);
        app.input(append, 3);
        assert_eq!(app.player.queue().len(), 3);
        let id = app.player.queue()[2].track.get();
        assert_eq!(
            library.track(id).unwrap().track.as_ref().unwrap().as_str(),
            "cZ03x-_9876"
        );
        app.input(Down.into(), 4);
        app.input(append, 5);
        assert_eq!(app.player.queue().len(), 3);
        assert_eq!(app.queue_cursor, 1);
        assert_eq!(app.player.playing().track.get(), 1);
        related.sync(&mut app, &mut library, true, None);
        app.input(KeyCode::F(3).into(), 6);
        related.sync(&mut app, &mut library, true, None);
        app.input(Enter.into(), 7);
        assert_eq!(app.queue_cursor, 2);
        assert_eq!(app.player.playing().track.get(), id);
        assert_eq!(app.player.queue().len(), 3);
    }

    #[tokio::test]
    async fn visible_lyrics_require_permission_and_follow_the_song_without_overwriting_local_files()
    {
        use super::super::library::Library;
        use vibes::{app::App, lyrics::Sheet};
        let mut account = songs(0);
        let mut library = Library::default();
        let root = library
            .store(account.read(Read::default()).await.unwrap(), None)
            .unwrap();
        let entries = account.read(library.entries(0, 0).unwrap()).await.unwrap();
        let mut app = App::music(Config::default(), true);
        app.resize(120, 35);
        app.show_music(root);
        app.show_music(library.store(entries, Some(0)).unwrap());
        assert_eq!(app.lyrics_target(), Some(1));
        let mut lyrics = lyrics::Lyrics::default();
        let sheet = |name: &str| Sheet {
            lines: vec![(Some(3), name.to_string())],
            alternate: None,
        };
        lyrics.sync(&mut app, &library, false, &info::Info::default());
        lyrics.complete(&mut app, &library, Ok(Some(sheet("no permission"))));
        assert!(app.sheet().is_none());
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        app.input(Char('?').into(), 0);
        assert_eq!(app.lyrics_target(), None);
        lyrics.complete(&mut app, &library, Ok(Some(sheet("hidden"))));
        assert!(app.sheet().is_none());
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        app.input(Esc.into(), 0);
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        app.input(Down.into(), 0);
        app.input(Down.into(), 1);
        assert_eq!(app.lyrics_target(), Some(3));
        lyrics.complete(&mut app, &library, Ok(Some(sheet("old"))));
        assert!(app.sheet().is_none());
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        lyrics.complete(&mut app, &library, Ok(Some(sheet("third"))));
        assert_eq!(app.sheet().unwrap().lines[0].1, "third");
        app.input(KeyCode::Home.into(), 2);
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        app.set_lyrics(sheet("local"));
        lyrics.complete(&mut app, &library, Ok(Some(sheet("ignored"))));
        assert_eq!(app.sheet().unwrap().lines[0].1, "local");
        app.input(KeyCode::End.into(), 3);
        app.resize(120, 23);
        assert_eq!(app.lyrics_target(), None);
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        assert!(app.sheet().is_none());
        app.resize(73, 23);
        assert_eq!(app.lyrics_target(), Some(3));
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        assert_eq!(app.sheet().unwrap().lines[0].1, "third");
        app.resize(120, 35);
        lyrics.sync(&mut app, &library, true, &info::Info::default());
        assert_eq!(app.sheet().unwrap().lines[0].1, "third");
    }

    #[tokio::test]
    async fn post_requires_explicit_submit_activation_and_sends_only_once() {
        let config =
            Config::parse("schema_version=1\n[keys]\ncomments='g c'\nwrite_comment='g m'").unwrap();
        for confirm in [false, true] {
            let mut keys = vec![
                Enter,
                Char('g'),
                Char('c'),
                Char('g'),
                Char('m'),
                Char('海'),
                Enter,
                Enter,
            ];
            if confirm {
                keys.extend([Down, Enter]);
            } else {
                keys.push(Esc);
            }
            keys.push(KeyCode::Null);
            let mut ui = prompt(&config, keys);
            ui.comments = true;
            let mut account = songs(0);
            let mut external = FakePlayer(Status::Opened, vec![]);
            ui.browse_with(&mut account, &mut external).await.unwrap();
            assert!(external.1.is_empty());
            assert_eq!(account.posted.len(), usize::from(confirm));
            if confirm {
                assert_eq!(account.posted[0].0.as_str(), "aZ03x-_9876");
                assert_eq!(account.posted[0].1, "海");
            }
        }
    }

    fn slow_playlist() -> Fake {
        let mut account = songs(0);
        let Reply(source, _, last) = account.replies.pop_back().unwrap();
        let first = br#"{"items":[{"id":"E1","snippet":{"title":"First quick song","resourceId":{"kind":"youtube#video","videoId":"cZ03x-_9876"}}}],"nextPageToken":"PRIVATE-PAGE"}"#;
        account
            .replies
            .push_back(Reply(source.clone(), None, Ok(first)));
        account
            .replies
            .push_back(Reply(source, Some("PRIVATE-PAGE"), last));
        account.tail_delay = Duration::from_secs(1);
        account
    }

    #[tokio::test(start_paused = true)]
    async fn collection_refresh_keeps_the_old_list_on_failure_then_installs_the_full_read() {
        let config = Config::parse("schema_version=1\n[keys]\nrefresh='F4'").unwrap();
        let mut account = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(LISTS)),
                Reply(Source::Playlists, None, Err(Error::Network)),
                Reply(Source::Playlists, None, Ok(PARTIAL)),
                Reply(
                    Source::Playlists,
                    Some("PRIVATE-PAGE"),
                    Ok(br#"{"items":[{"id":"PL-new","snippet":{"title":"New playlist"}}]}"#),
                ),
            ]
            .into(),
            ..Fake::default()
        };
        let mut ui = timed_prompt(&config, [(10, F(4)), (30, F(4)), (50, KeyCode::Null)]);
        ui.browse(&mut account).await.unwrap();
        assert!(account.replies.is_empty());
        let screen = rendered(ui.screen.backend());
        assert!(screen.contains("New playlist"), "{screen}");
    }

    #[tokio::test(start_paused = true)]
    async fn playlist_refresh_fetches_only_the_open_list_and_keeps_good_results_on_error() {
        let config = Config::parse("schema_version=1\n[keys]\nrefresh='F4'").unwrap();
        let mut account = songs(0);
        let mut update = slow_playlist();
        update.replies.pop_front();
        let source = update.replies[0].0.clone();
        let first = update.replies[0].2.as_ref().unwrap();
        account
            .replies
            .push_back(Reply(source.clone(), None, Ok(first)));
        account
            .replies
            .push_back(Reply(source, Some("PRIVATE-PAGE"), Err(Error::Network)));
        account.replies.append(&mut update.replies);
        let mut ui = timed_prompt(
            &config,
            [(0, Enter), (30, F(4)), (30, F(4)), (30, KeyCode::Null)],
        );
        let mut external = FakePlayer(Status::Opened, vec![]);
        ui.browse_with(&mut account, &mut external).await.unwrap();
        assert!(account.replies.is_empty());
        let frame = rendered(ui.screen.backend());
        assert!(
            frame.contains("First quick song") && frame.contains("Same title"),
            "{frame}"
        );
        assert_eq!(account.preloads, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn first_song_is_playable_while_the_remaining_tracks_load() {
        use vibes::playback::Status as Audio;
        let config = Config::default();
        for first in [Audio::Playing, Audio::Ended, Audio::Failed("Unavailable")] {
            let mut account = slow_playlist();
            let mut keys = vec![(0, Enter), (20, Enter), (1100, KeyCode::End)];
            if first == Audio::Playing {
                keys.push((10, Char('E')));
            }
            keys.push((10, KeyCode::Null));
            let mut ui = timed_prompt(&config, keys);
            ui.authorized_audio = true;
            let mut external = FakePlayer(Status::Opened, vec![]);
            let mut starts = Vec::new();
            let start = Instant::now();
            let exit = ui
                .play_session(&mut account, &mut external, |_, track, intent, _| {
                    starts.push((track.link(), start.elapsed()));
                    Active::simulated(
                        intent,
                        if starts.len() == 1 {
                            first
                        } else {
                            Audio::Playing
                        },
                    )
                    .0
                })
                .await
                .unwrap();
            ui.stop_audio().await.unwrap();
            assert_eq!(exit, Exit::Close);
            assert!(account.replies.is_empty());
            assert_eq!(starts.len(), if first.failed() { 1 } else { 2 });
            assert!(starts[0].0.ends_with("cZ03x-_9876"));
            assert!(starts[0].1 < Duration::from_millis(100));
            if !first.failed() {
                assert!(starts[1].0.ends_with("aZ03x-_9876"));
                assert!(starts[1].1 >= Duration::from_secs(1));
            }
            let frame = rendered(ui.screen.backend());
            assert!(
                frame.contains("First quick song") && frame.contains("Same title"),
                "{frame}"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn filter_applies_to_songs_that_arrive_after_typing() {
        let mut account = slow_playlist();
        let config = Config::default();
        let mut ui = timed_prompt(
            &config,
            [
                (0, Enter),
                (20, Char('/')),
                (0, Char('s')),
                (0, Char('a')),
                (0, Char('m')),
                (0, Char('e')),
                (0, Enter),
                (1100, KeyCode::Null),
            ],
        );
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        assert!(account.replies.is_empty());
        let frame = rendered(ui.screen.backend());
        assert!(
            frame.contains("Same title") && !frame.contains("First quick song"),
            "{frame}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn repeated_open_shares_work_and_cancel_prevents_late_navigation() {
        let mut account = songs(0);
        account.read_delay = Duration::from_millis(200);
        let config = Config::default();
        let mut ui = timed_prompt(
            &config,
            [
                (0, Enter),
                (10, Enter),
                (10, Esc),
                (0, Down),
                (250, KeyCode::Null),
            ],
        );
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        assert!(account.replies.is_empty());
        let frame = rendered(ui.screen.backend());
        assert!(
            selected(ui.screen.backend(), "Morning") && !frame.contains("Same title"),
            "{frame}"
        );
    }

    #[tokio::test]
    async fn leaving_before_the_last_batch_keeps_partial_songs_out_of_the_cache() {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let mut library = super::super::library::Library::default();
        library.cache =
            Some(cache::Cache::open(&path, cache::owner("test-client", "channel-test")).unwrap());
        let mut account = slow_playlist();
        let root = account.read(Read::default()).await.unwrap();
        library.store(root, None).unwrap();
        let first = account.read(library.entries(0, 0).unwrap()).await.unwrap();
        let display = library.first_songs(first, 0).unwrap();
        assert_eq!(display.rows[0].title, "First quick song");
        library
            .cache
            .as_mut()
            .unwrap()
            .checkpoint(true)
            .await
            .unwrap();
        let saved = std::fs::read_to_string(path).unwrap();
        assert!(saved.contains("First Light"));
        assert!(!saved.contains("First quick song") && !saved.contains("PRIVATE-PAGE"));
    }

    #[tokio::test]
    async fn confirmed_playlist_add_updates_the_live_and_cached_list() {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let config = Config::parse("schema_version=1\n[keys]\nadd_to_playlist='g x'").unwrap();
        for warm in [false, true] {
            let mut account = Fake::default();
            let mut keys = vec![];
            if !warm {
                let lists = Read::default().parse(LISTS).unwrap();
                let entries = |i: usize| Source::Entries(lists.rows[i].playlist.clone().unwrap());
                account.replies = [
                    Reply(Source::Playlists, None, Ok(LISTS)),
                    Reply(entries(0), None, Ok(br#"{"items":[{"id":"A","snippet":{"title":"New song","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}}]}"#)),
                    Reply(Source::Playlists, None, Ok(LISTS)),
                    Reply(entries(1), None, Ok(br#"{"items":[{"id":"E","snippet":{"title":"Saved song"}}]}"#)),
                ].into();
                keys.extend([
                    (400, Enter),
                    (0, Char('g')),
                    (0, Char('x')),
                    (0, Down),
                    (0, Enter),
                    (0, Enter),
                    (0, Esc),
                ]);
            }
            keys.extend([
                (if warm { 400 } else { 0 }, Down),
                (0, Enter),
                (0, KeyCode::Null),
            ]);
            let mut ui = timed_prompt(&config, keys);
            ui.comments = true;
            ui.cache_path = Some(path.clone());
            ui.cache_client = Some("test-client".into());
            let mut external = FakePlayer(Status::Opened, vec![]);
            assert_eq!(
                ui.browse_with(&mut account, &mut external).await,
                Ok(Exit::Close)
            );
            assert!(external.1.is_empty());
            let screen = rendered(ui.screen.backend());
            assert!(
                screen.contains("Morning") && screen.contains("Saved song"),
                "{screen}"
            );
            assert!(screen.contains("New song"), "{screen}");
            assert_eq!(account.inserted.len(), usize::from(!warm));
            assert!(account.replies.is_empty());
            assert!(!ui.cache_failed && path.exists());
        }
    }

    #[tokio::test]
    async fn entries_from_later_batches_play_by_id_and_reopen_from_cache() {
        let config = Config::default();
        let mut ui = prompt(
            &config,
            [
                Enter,
                Esc,
                Enter,
                KeyCode::End,
                Enter,
                // Inspect the selected song before a quit modal covers it.
                KeyCode::Null,
            ],
        );
        ui.authorized_audio = true;
        let mut account = songs(0);
        let Reply(source, _, last) = account.replies.pop_back().unwrap();
        account
            .replies
            .push_back(Reply(source.clone(), None, Ok(PARTIAL)));
        account
            .replies
            .push_back(Reply(source, Some("PRIVATE-PAGE"), last));
        let mut external = FakePlayer(Status::Opened, vec![]);
        let mut starts = Vec::new();
        let exit = ui
            .play_session(&mut account, &mut external, |_, track, intent, _| {
                let (active, rx) = Active::simulated(intent, vibes::playback::Status::Playing);
                starts.push((track.link(), rx));
                active
            })
            .await
            .unwrap();
        ui.stop_audio().await.unwrap();
        assert_eq!(exit, Exit::Close);
        assert!(account.replies.is_empty() && external.1.is_empty());
        assert_eq!(starts.len(), 1);
        assert!(starts[0].0.ends_with("bZ03x-_9876"));
        let screen = rendered(ui.screen.backend());
        assert!(
            screen.contains("First Light") && selected(ui.screen.backend(), "Same title"),
            "{screen}"
        );
        assert!(!screen.contains("PRIVATE"));
    }

    #[tokio::test(start_paused = true)]
    async fn eight_hours_of_repeat_and_navigation_survive_failed_playlist_reads() {
        use vibes::playback::Status as Audio;
        let config = Config::parse("schema_version=1\n[keys]\nrepeat='F3'\nrefresh='F4'").unwrap();
        let mut account = songs(0);
        let source = account.replies[1].0.clone();
        let mut keys = vec![(0, Enter), (0, Char(' ')), (10, F(3))];
        for _ in 0..16 {
            account
                .replies
                .push_back(Reply(source.clone(), None, Err(Error::Network)));
            keys.extend([
                (1_800_000, Char('?')),
                (0, Esc),
                (0, Char('/')),
                (0, Char('s')),
                (0, Esc),
                (0, Char('z')),
                (0, Char('z')),
                (0, F(4)),
                (10, Esc),
                (0, Enter),
            ]);
        }
        keys.push((100, KeyCode::Null));
        let mut ui = timed_prompt(&config, keys);
        ui.authorized_audio = true;
        let mut external = FakePlayer(Status::Opened, vec![]);
        let mut starts = Vec::new();
        let start = Instant::now();
        let exit = ui
            .play_session(&mut account, &mut external, |_, track, intent, _| {
                starts.push(track.link());
                let (active, _, tx) = Active::controlled(intent, Audio::Playing);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(300)).await;
                    tx.send_modify(|event| event.status = Audio::Ended);
                });
                active
            })
            .await
            .unwrap();
        ui.stop_audio().await.unwrap();
        assert_eq!(exit, Exit::Close);
        assert!(start.elapsed() >= Duration::from_secs(8 * 3600));
        assert!(account.replies.is_empty() && external.1.is_empty());
        assert_eq!(starts.len(), 97);
        for (index, link) in starts.iter().enumerate() {
            assert!(link.ends_with(if index % 2 == 0 {
                "aZ03x-_9876"
            } else {
                "bZ03x-_9876"
            }));
        }
        assert!(rendered(ui.screen.backend()).contains("Same title"));
    }

    #[tokio::test(start_paused = true)]
    async fn late_playlist_check_after_eviction_does_not_close_the_player() {
        use super::super::library::Library;
        use vibes::app::App;
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let mut library = Library::default();
        library.cache = Some(cache::Cache::open(&path, cache::owner("client", "one")).unwrap());
        let mut app = App::music(Default::default(), true);
        let mut account = songs(0);
        let root = account.read(Read::default()).await.unwrap();
        let source = account.replies[0].0.clone();
        let entries = account
            .read(Read {
                source: source.clone(),
                page: None,
            })
            .await
            .unwrap();
        app.show_music(library.store(root, None).unwrap());
        let cache = library.cache.as_mut().unwrap();
        cache.record(&source, entries.rows.into());
        let changed = br#"{"items":[{"id":"PRIVATE-ID","etag":"changed","snippet":{"title":"First Light"}}]}"#;
        cache.record(
            &Source::Playlists,
            Read::default().parse(changed).unwrap().rows.into(),
        );
        account
            .refreshes
            .get_mut()
            .push_back(Reply(source.clone(), None, Ok(br#"{"items":[]}"#)));
        let mut sync = sync::Refresh::default();
        sync.collection_updated(&library);
        sync.schedule(&app, &library, &account);
        assert!(account.refreshes.borrow().is_empty());
        // Lose the cached rows while the read is in flight. Unchanged IDs
        // normally mean the job can reuse the existing rows.
        library
            .cache
            .as_mut()
            .unwrap()
            .record(&Source::Playlists, Default::default());
        sync.complete(
            Ok(None),
            &mut library,
            &mut app,
            &mut preload::Preload::default(),
        )
        .unwrap();
        assert!(library.cache.unwrap().get(&source).is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn background_sync_recovers_after_a_network_failure_and_stops_on_quota() {
        use super::super::library::Library;
        use vibes::app::App;
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let mut library = Library::default();
        library.cache = Some(cache::Cache::open(&path, cache::owner("client", "one")).unwrap());
        let mut app = App::music(Default::default(), true);
        app.show_music(
            library
                .store(Read::default().parse(LISTS).unwrap(), None)
                .unwrap(),
        );
        let mut account = Fake::default();
        account.refreshes.get_mut().extend([
            Reply(Source::Playlists, None, Err(Error::Network)),
            Reply(
                Source::Playlists,
                None,
                Ok(br#"{"items":[{"id":"NEW","snippet":{"title":"Synced"}}]}"#),
            ),
            Reply(Source::Playlists, None, Err(Error::Busy)),
        ]);
        let mut sync = sync::Refresh::default();
        sync.collection = true;
        let mut preload = preload::Preload::default();
        for n in 0..3 {
            sync.schedule(&app, &library, &account);
            tokio::time::advance(Duration::from_secs(1800)).await;
            sync.schedule(&app, &library, &account);
            let result = sync.next().await.unwrap();
            sync.complete(result, &mut library, &mut app, &mut preload)
                .unwrap();
            assert_eq!(app.music_page().unwrap().rows[0].title == "Synced", n != 0);
        }
        tokio::time::advance(Duration::from_secs(3600)).await;
        sync.schedule(&app, &library, &account);
        assert!(account.refreshes.get_mut().is_empty());
    }

    #[tokio::test]
    async fn second_sign_in_restores_collection_and_tracks_without_reads_or_preload() {
        let home = tempfile::tempdir().unwrap();
        let path = home
            .path()
            .canonicalize()
            .unwrap()
            .join("youtube/playlists-v1.json");
        let config = Config::default();
        for warm in [false, true] {
            let mut ui = timed_prompt(&config, [(600, Enter), (20, KeyCode::Null)]);
            ui.cache_path = Some(path.clone());
            ui.cache_client = Some("test-client".into());
            let mut account = Fake::default();
            if !warm {
                let source = Source::Entries(
                    Read::default().parse(LISTS).unwrap().rows[0]
                        .playlist
                        .clone()
                        .unwrap(),
                );
                account
                    .replies
                    .push_back(Reply(Source::Playlists, None, Ok(LISTS)));
                account.replies.push_back(Reply(
                    source,
                    None,
                    Ok(br#"{"items":[{"id":"E","snippet":{"title":"Saved song"}}]}"#),
                ));
            }
            assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
            let screen = rendered(ui.screen.backend());
            assert!(screen.contains("Saved song"), "{screen}");
            assert!(account.replies.is_empty());
            assert_eq!(account.preloads, usize::from(!warm));
            assert!(!ui.cache_failed);
            assert!(path.exists());
        }
        // After the cooldown a changed count updates an open list in place.
        // No foreground loads, speculative requests or duplicate refreshes.
        let mut data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for field in ["created", "checked"] {
            data[field] = (cache::now() - 600).into();
        }
        std::fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
        let mut account = Fake::default();
        // Synchronize with the fake requests. Startup may still consume keys
        // while the cache is opening on a worker thread.
        let started = account.refresh_started.clone();
        let ready = account.songs_ready.clone();
        let (started, ready) = (&started, &ready);
        let events = stream::unfold(true, |first| async move {
            if first {
                started.notified().await;
                Some((Ok(Event::Key(KeyEvent::from(Enter))), false))
            } else {
                ready.notified().await;
                None
            }
        });
        let mut ui = prompt_with_events(&config, Box::pin(events));
        ui.cache_path = Some(path.clone());
        ui.cache_client = Some("test-client".into());
        let source = Source::Entries(
            Read::default().parse(LISTS).unwrap().rows[0]
                .playlist
                .clone()
                .unwrap(),
        );
        account.refreshes.get_mut().extend([
            Reply(Source::Playlists, None, Ok(br#"{"items":[{"id":"PRIVATE-ID","snippet":{"title":"First Light"},"contentDetails":{"itemCount":2}}]}"#)),
            Reply(source, None, Ok(br#"{"items":[{"id":"E","snippet":{"title":"Saved song"}},{"id":"F","snippet":{"title":"New song"}}]}"#)),
        ]);
        let exit = tokio::time::timeout(Duration::from_secs(3), ui.browse(&mut account)).await;
        assert_eq!(exit.unwrap(), Ok(Exit::Close));
        assert!(account.refreshes.get_mut().is_empty());
        assert_eq!(account.preloads, 0);
        let screen = rendered(ui.screen.backend());
        assert!(
            screen.contains("Saved song") && screen.contains("New song"),
            "{screen}"
        );
        let mut ui = prompt(&config, [Enter, KeyCode::Null]);
        ui.cache_path = Some(path);
        let mut account = songs(0);
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        assert!(account.replies.is_empty());
        assert!(!rendered(ui.screen.backend()).contains("Saved song"));
    }

    #[tokio::test]
    async fn channel_throttling_prevents_automatic_import_and_rejected_access_clears_storage() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().canonicalize().unwrap();
        let path = dir.join("youtube/playlists-v1.json");
        // Use the private subdirectory created by the production cache.
        drop(cache::Cache::open(&path, cache::owner("test-client", "channel-test")).unwrap());
        let config = Config::default();
        for error in [Error::Busy, Error::Forbidden, Error::Expired] {
            let expired = error == Error::Expired;
            let mut ui = prompt(&config, [KeyCode::Null]);
            ui.cache_path = Some(path.clone());
            ui.cache_client = Some("test-client".into());
            std::fs::write(&path, "PRIVATE-CANARY").unwrap();
            let result = ui
                .account(Fake {
                    owner_error: Some(error),
                    ..Default::default()
                })
                .await;
            if expired {
                assert_eq!(result, Err(Error::Expired));
                assert!(!path.exists());
            } else {
                assert!(result.is_ok());
                assert!(path.exists());
            }
            assert!(!rendered(ui.screen.backend()).contains("PRIVATE-CANARY"));
        }
    }

    #[tokio::test]
    async fn repeated_continuations_never_publish_an_incomplete_list() {
        let config = Config::default();
        let mut ui = prompt(&config, [Esc]);
        let mut account = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(PARTIAL)),
                Reply(
                    Source::Playlists,
                    Some("PRIVATE-PAGE"),
                    Ok(br#"{"items":[],"nextPageToken":"OTHER"}"#),
                ),
                Reply(Source::Playlists, Some("OTHER"), Ok(PARTIAL)),
            ]
            .into(),
            ..Fake::default()
        };
        assert!(matches!(
            ui.load(&mut account, Read::default(), None).await,
            Ok(Load::Dismissed)
        ));
        let screen = rendered(ui.screen.backend());
        assert!(screen.contains("Could not finish") && !screen.contains("PRIVATE"));
        assert!(!screen.contains("First Light") && account.replies.is_empty());
    }

    #[tokio::test]
    async fn direct_player_keeps_playing_through_escape_and_targets_the_selected_duplicate() {
        use vibes::playback::Status as Audio;
        let config = Config::parse("schema_version=1\n[keys]\nplaylists='g p'").unwrap();
        for (width, height) in [(80, 24), (120, 35)] {
            let mut ui = prompt(
                &config,
                [
                    Char('g'),
                    Char('p'),
                    Char('/'),
                    Char('m'),
                    Char('o'),
                    Enter,
                    Enter,
                    Down,
                    Enter, // missing ID never reaches either playback path
                    Down,
                    Enter,
                    Char('Q'),
                    Char('+'),
                    Char('m'),
                    Char(' '),
                    Char(' '),
                    Esc,
                    Char('\x03'),
                    Enter,
                ],
            );
            ui.screen.backend_mut().resize(width, height);
            ui.authorized_audio = true;
            let mut account = songs(1);
            let mut external = FakePlayer(Status::Opened, vec![]);
            let mut starts = Vec::new();
            let exit = ui
                .play_session(&mut account, &mut external, |_, track, intent, _| {
                    let (active, rx) = Active::simulated(intent, Audio::Playing);
                    starts.push((track.link(), rx));
                    active
                })
                .await
                .unwrap();
            ui.stop_audio().await.unwrap();
            assert_eq!(exit, Exit::Close);
            assert!(account.replies.is_empty() && external.1.is_empty());
            assert_eq!(starts.len(), 2);
            assert!(starts[0].0.ends_with("bZ03x-_9876"));
            assert!(starts[1].0.ends_with("aZ03x-_9876"));
            let last = *starts[1].1.borrow();
            assert_eq!(last.volume.percent(), 83);
            assert!(last.muted && !last.paused);
            let text = rendered(ui.screen.backend());
            let playing = if width == 80 {
                "Same title · First channel"
            } else {
                "Same title  ·  First channel"
            };
            assert!(
                selected(ui.screen.backend(), "Morning")
                    && text
                        .lines()
                        .any(|row| row.contains('⏸') && row.contains(playing)),
                "{text}"
            );
            assert!(text.contains("00:08") && text.contains("−01:22"), "{text}");
            assert!(!text.contains("PRIVATE") && !text.contains("9876") && !text.contains("DEMO"));
            if width == 120 {
                assert!(text.contains("Lyrics | Comments | Related"), "{text}");
                assert!(text.contains("Related | Queue"), "{text}");
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn replacement_prompt_holds_one_completion_across_resize_and_cancel() {
        use vibes::playback::{Player as Playback, Status as Audio};
        let config = Config::default();
        for status in [Audio::Ended, Audio::Failed("Unavailable")] {
            let repeat = KeyEvent::new_with_kind(Enter, KeyModifiers::NONE, KeyEventKind::Repeat);
            let mut ui = timed_events(
                &config,
                [
                    (10, Event::Resize(80, 24)),
                    (10, Event::Key(repeat)),
                    (80, Event::Key(Esc.into())),
                ],
            );
            let (active, _) = Active::simulated(Playback::default().intent(), status);
            ui.active = Some(active);
            let choices = [(Open, "Allow"), (Cancel, "Back")];
            let result = ui.choose("Permission", &[], &choices).await.unwrap();
            assert_eq!(result, Cancel);
            assert!(!ui.catalog_allowed && !ui.authorized_audio);
            let active = ui.active.as_mut().unwrap();
            assert_eq!(active.update().await.status, status);
            assert!(
                tokio::time::timeout(Duration::from_millis(10), active.update())
                    .await
                    .is_err()
            );
            ui.stop_audio().await.unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn cancelled_wait_retains_completion_for_the_player() {
        use vibes::playback::{Player as Playback, Status as Audio};
        let config = Config::default();
        let mut ui = timed_prompt(&config, [(100, Esc)]);
        ui.active = Some(Active::simulated(Playback::default().intent(), Audio::Ended).0);
        let work = async {
            tokio::time::sleep(Duration::from_millis(40)).await;
            Ok(())
        };
        assert_eq!(ui.wait("Looking up", &[], work).await.unwrap(), Some(()));
        assert_eq!(
            ui.active.as_mut().unwrap().update().await.status,
            Audio::Ended
        );
        // Interrupting the next prompt must also leave shutdown possible.
        assert!(
            tokio::time::timeout(
                Duration::from_millis(5),
                ui.choose("Permission", &[], &[QUIT])
            )
            .await
            .is_err()
        );
        ui.stop_audio().await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn details_defers_next_track_until_dismissed() {
        use vibes::playback::Status as Audio;
        let config = Config::parse("schema_version=1\n[keys]\nartist='i'").unwrap();
        for status in [Audio::Ended, Audio::Failed("Unavailable")] {
            let mut ui = timed_prompt(
                &config,
                [
                    (0, Enter),
                    (0, Char(' ')),
                    (0, Char('i')),
                    (200, Esc),
                    (50, KeyCode::Null),
                ],
            );
            ui.authorized_audio = true;
            let mut external = FakePlayer(Status::Opened, vec![]);
            let mut calls = 0;
            let start = Instant::now();
            ui.play_session(&mut songs(0), &mut external, |_, _, intent, _| {
                calls += 1;
                if calls == 1 {
                    let (active, _, tx) = Active::controlled(intent, Audio::Playing);
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(30)).await;
                        tx.send_modify(|event| event.status = status);
                    });
                    active
                } else {
                    assert!(start.elapsed() >= Duration::from_millis(200));
                    Active::simulated(intent, Audio::Playing).0
                }
            })
            .await
            .unwrap();
            assert_eq!(calls, if status.failed() { 1 } else { 2 });
            assert!(external.1.is_empty() && !ui.catalog_allowed);
            ui.stop_audio().await.unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn direct_late_terminal_update_restarts_same_occurrence_at_latest_seek() {
        use vibes::playback::Status as Audio;
        let config = Config::default();
        for status in [Audio::Ended, Audio::Failed("Unavailable")] {
            let mut keys = vec![(0, Enter), (0, Char(' ')), (10, Char('D'))];
            if status.failed() {
                keys.push((20, Char(' ')));
            }
            keys.push((100, KeyCode::Null));
            let mut ui = timed_prompt(&config, keys);
            ui.authorized_audio = true;
            let mut external = FakePlayer(Status::Opened, vec![]);
            let mut starts = vec![];
            ui.play_session(&mut songs(0), &mut external, |_, _, intent, _| {
                starts.push(intent);
                if starts.len() == 1 {
                    let (active, mut commands, tx) = Active::controlled(intent, Audio::Playing);
                    tokio::spawn(async move {
                        if commands.wait_for(|i| i.seek != intent.seek).await.is_ok() {
                            tx.send_modify(|event| event.status = status);
                        }
                    });
                    active
                } else {
                    Active::simulated(intent, Audio::Playing).0
                }
            })
            .await
            .unwrap();
            assert_eq!(starts.len(), 2, "{status:?} {starts:?}");
            assert_eq!(starts[0].entry, starts[1].entry);
            assert_eq!(starts[1].seconds, 13);
            assert!(starts[1].generation > starts[0].generation);
            assert!(external.1.is_empty());
            ui.stop_audio().await.unwrap();
        }
    }

    #[tokio::test]
    async fn buffering_shows_progress_and_allows_skipping_before_playback() {
        use vibes::playback::Status as Audio;
        let config = Config::default();
        for (width, height) in [(80, 24), (120, 35)] {
            let mut ui = prompt(&config, [Enter, Char(' '), Char('E'), Char('\x03'), Enter]);
            ui.screen.backend_mut().resize(width, height);
            ui.authorized_audio = true;
            let mut starts = Vec::new();
            let mut external = FakePlayer(Status::Opened, vec![]);
            ui.play_session(&mut songs(0), &mut external, |_, track, intent, _| {
                starts.push(track.link());
                Active::simulated(intent, Audio::Buffering(45)).0
            })
            .await
            .unwrap();
            ui.stop_audio().await.unwrap();
            assert_eq!(starts.len(), 2);
            assert_ne!(starts[0], starts[1]);
            let text = rendered(ui.screen.backend());
            assert!(text.contains("Buffering 45%"), "{text}");
        }
    }

    #[tokio::test]
    async fn natural_end_advances_the_queue_and_failure_stops_it() {
        use vibes::playback::Status as Audio;
        let config = Config::parse("schema_version=1\n[keys]\nplaylists='g p'").unwrap();
        for status in [Audio::Ended, Audio::Failed("Unavailable")] {
            let mut keys = vec![Enter];
            if status.failed() {
                keys.push(Char('\x0e')); // queue while idle
            }
            keys.extend([Char(' '), Char('g'), Char('p'), Esc, Char('\x03'), Enter]);
            let mut ui = prompt(&config, keys);
            ui.authorized_audio = true;
            let mut calls = 0;
            let mut external = FakePlayer(Status::Opened, vec![]);
            let exit = ui
                .play_session(&mut songs(0), &mut external, |_, _, intent, _| {
                    assert!(!intent.paused);
                    calls += 1;
                    Active::simulated(intent, status).0
                })
                .await
                .unwrap();
            assert_eq!(exit, Exit::Close);
            assert_eq!(calls, if status.failed() { 1 } else { 2 });
            assert!(ui.active.is_none() && external.1.is_empty());
            let text = rendered(ui.screen.backend());
            assert!(text.contains(status.label()), "{text}");
        }
    }

    #[tokio::test]
    async fn returning_from_a_playlist_shows_all_lists_at_the_match_without_a_read() {
        let config = Config::parse("schema_version=1\n[keys]\nartist='i'").unwrap();
        let mut ui = prompt(
            &config,
            [
                Char('/'),
                Char('m'),
                Enter,
                Enter,
                Down,
                Down,
                Char('i'),
                Esc,
                Esc,
                Char('\x03'),
                Enter,
            ],
        );
        let mut account = songs(1);
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        let text = rendered(ui.screen.backend());
        assert!(
            text.contains("First Light") && selected(ui.screen.backend(), "Morning"),
            "{text}"
        );
        assert!(account.replies.is_empty());
    }

    #[tokio::test]
    async fn leaving_a_pending_handoff_drops_the_request() {
        struct Waiting(Option<tokio::sync::oneshot::Sender<()>>);
        impl Player for Waiting {
            async fn send(&mut self, _: &TrackId, command: Command) -> Status {
                assert_eq!(command, Command::Open);
                let _guard = self.0.take().unwrap();
                pending().await
            }
        }
        let config = Config::default();
        let track = TrackId::parse("aZ03x-_9876".into()).unwrap();
        for (key, action) in [(Esc, Cancel), (Char('\x03'), Quit)] {
            let (tx, mut rx) = tokio::sync::oneshot::channel();
            let mut player = Waiting(Some(tx));
            let mut ui = prompt(&config, [key, Enter]);
            assert_eq!(
                ui.external_player(&mut player, &track, "Test").await,
                Ok(action)
            );
            assert!(player.0.is_none());
            assert_eq!(
                rx.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Closed)
            );
        }
    }

    #[tokio::test]
    async fn handoff_is_explicit_about_manual_playback_and_unavailable_controls() {
        let config = Config::default();
        let track = TrackId::parse("aZ03x-_9876".into()).unwrap();
        for status in [
            Status::Manual,
            Status::NoMatch,
            Status::Opened,
            Status::Unconfirmed,
        ] {
            let mut ui = prompt(&config, [Esc]);
            let mut player = FakePlayer(status, vec![]);
            assert_eq!(
                ui.external_player(&mut player, &track, "Selected song")
                    .await,
                Ok(Cancel)
            );
            let text = rendered(ui.screen.backend());
            assert!(text.contains("External player") && text.contains("Selected song"));
            let manual = matches!(status, Status::Manual | Status::Unconfirmed);
            assert_eq!(text.contains(&track.browser_link()), manual);
            let pause_key = config.format_key(config.keys.key(Pause));
            assert_eq!(
                text.contains(&format!("{pause_key} Pause / resume")),
                !manual
            );
            assert!(text.contains("Esc Back"));
            assert_eq!(player.1, [Command::Open]);
        }
    }

    #[tokio::test]
    async fn signed_in_library_honors_remapping_and_find_stays_on_device() {
        let config =
            Config::parse("schema_version=1\n[keys]\nlibrary='F3'\nopen='F4'\nfilter='F5'\n")
                .unwrap();
        let mut ui = prompt(&config, [KeyCode::Null]);
        let mut account = songs(0);
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        let home = rendered(ui.screen.backend());
        assert!(!home.to_lowercase().contains("video"));
        assert!(
            home.contains("PLAYLISTS")
                && selected(ui.screen.backend(), "First Light")
                && home.contains("F4 select")
                && home.contains("F5 filter")
                && !home.contains("Playlists you own"),
            "{home}"
        );
        assert_eq!(account.replies.len(), 1);
        let mut ui = prompt(
            &config,
            [
                Esc,
                F(3),
                F(5),
                Enter, // The old Open key must leave the filter editor active.
                Char('M'),
                Char('O'),
                F(4),
                KeyCode::Null,
            ],
        );
        let mut account = Fake {
            replies: [Reply(Source::Playlists, None, Ok(LISTS))].into(),
            ..Fake::default()
        };
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        let page = rendered(ui.screen.backend());
        assert!(
            selected(ui.screen.backend(), "Morning") && page.contains("F5 filter"),
            "{page}"
        );
        assert!(!page.contains("PRIVATE"));
        assert!(account.replies.is_empty());
    }

    #[tokio::test]
    async fn main_list_filters_owned_playlists_locally_and_opens_the_matching_entries() {
        let config = Config::parse("schema_version=1\n[keys]\nplaylists='g p'").unwrap();
        let mut ui = prompt(
            &config,
            [
                Char('g'),
                Char('p'),
                Char('/'),
                Char('m'),
                Char('o'),
                Enter,
                Enter,
                Char('\x03'),
                Enter,
            ],
        );
        let id = Read::default().parse(LISTS).unwrap().rows[1]
            .playlist
            .clone()
            .unwrap();
        let mut account = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(LISTS)),
                Reply(
                    Source::Entries(id),
                    None,
                    Ok(br#"{"items":[{"snippet":{"title":"First song"}}]}"#),
                ),
            ]
            .into(),
            ..Fake::default()
        };
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        assert!(account.replies.is_empty());
        assert!(rendered(ui.screen.backend()).contains("First song"));
    }

    #[tokio::test]
    async fn explicit_retry_preserves_playlist_page_and_local_find_does_not_send_terms() {
        let config = Config::default();
        let mut ui = prompt(
            &config,
            [
                Enter,
                Char('/'),
                Char('m'),
                Enter,
                Char('/'),
                Char('q'),
                Esc,
                Char('\x03'),
                Enter,
            ],
        );
        let next = Some("PRIVATE-PAGE");
        let mut account = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(PARTIAL)),
                Reply(Source::Playlists, next, Err(Error::Network)),
                Reply(Source::Playlists, next,
                    Ok(br#"{"items":[{"id":"PRIVATE-ID-2","snippet":{"title":"Morning"}}],"prevPageToken":"P"}"#)),
            ]
            .into(),
            ..Fake::default()
        };
        assert_eq!(
            timeout_at(account.expires(), ui.browse(&mut account))
                .await
                .unwrap(),
            Ok(Exit::Close)
        );
        let page = rendered(ui.screen.backend());
        assert!(
            page.contains("Your playlists") && selected(ui.screen.backend(), "Morning"),
            "{page}"
        );
        assert!(!page.contains("PRIVATE"));
        assert!(account.replies.is_empty());
    }

    #[tokio::test]
    async fn failed_playlist_open_keeps_the_filter_for_retry() {
        let config = Config::default();
        let mut ui = prompt(
            &config,
            [Char('/'), Char('m'), Enter, Enter, Char('\x03'), Enter],
        );
        let mut account = songs(1);
        account.replies[1].2 = Err(Error::Network);
        assert_eq!(ui.browse(&mut account).await, Ok(Exit::Close));
        let page = rendered(ui.screen.backend());
        assert!(selected(ui.screen.backend(), "Morning"), "{page}");
        assert!(!page.contains("First Light"), "{page}");
        assert!(account.replies.is_empty());
    }

    #[tokio::test]
    async fn cancelling_a_failed_page_keeps_the_selected_playlist() {
        let config = Config::default();
        let mut ui = prompt(&config, [Down, Enter, Esc, Char('\x03'), Enter]);
        let id = Read::default().parse(LISTS).unwrap().rows[1]
            .playlist
            .clone()
            .unwrap();
        let account = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(LISTS)),
                Reply(Source::Entries(id.clone()), None, Ok(PARTIAL)),
                Reply(
                    Source::Entries(id),
                    Some("PRIVATE-PAGE"),
                    Err(Error::Network),
                ),
            ]
            .into(),
            ..Fake::default()
        };
        assert_eq!(ui.account(account).await, Ok(SIGNED_OUT));
        let page = rendered(ui.screen.backend());
        assert!(
            page.contains("Your playlists") && selected(ui.screen.backend(), "Morning"),
            "{page}"
        );
    }

    #[tokio::test]
    async fn quota_and_permission_errors_do_not_offer_an_immediate_retry() {
        let config = Config::default();
        for error in [Error::Busy, Error::Forbidden] {
            let mut ui = prompt(&config, [Enter, KeyCode::Null]);
            let mut account = Fake {
                replies: [Reply(Source::Playlists, None, Err(error))].into(),
                ..Fake::default()
            };
            assert_eq!(
                timeout_at(account.expires(), ui.browse(&mut account))
                    .await
                    .unwrap(),
                Ok(Exit::Close)
            );
            let page = rendered(ui.screen.backend());
            assert!(page.contains("quota") || page.contains("rate limited"));
            assert!(!page.contains("Retry"));
        }
    }

    #[tokio::test]
    async fn expired_access_discards_the_first_accounts_pages_and_requires_consent() {
        let config = Config::default();
        let mut ui = prompt(&config, [Enter, Enter, Char('\x03'), Enter]);
        let first = Fake {
            replies: [
                Reply(Source::Playlists, None, Ok(PARTIAL)),
                Reply(Source::Playlists, Some("PRIVATE-PAGE"), Err(Error::Expired)),
            ]
            .into(),
            ..Fake::default()
        };
        let second = Fake {
            replies: [Reply(
                Source::Playlists,
                None,
                Ok(br#"{"items":[{"id":"PLnew","snippet":{"title":"New account"}}]}"#),
            )]
            .into(),
            ..Fake::default()
        };
        let mut accounts = VecDeque::from([first, second]);
        let result = ui
            .login(std::future::pending(), async |ui| {
                let notice = rendered(ui.screen.backend());
                assert!(!notice.contains("Morning"));
                if accounts.len() == 1 {
                    assert!(notice.contains("sign in again"));
                } else {
                    assert!(notice.contains("Agree & sign in"));
                }
                Ok(Some(accounts.pop_front().expect("unexpected sign-in")))
            })
            .await;
        assert!(accounts.is_empty());
        assert_eq!(result, Ok(SIGNED_OUT));
        let page = rendered(ui.screen.backend());
        assert!(page.contains("New account") && !page.contains("Morning"));
    }

    #[tokio::test]
    async fn declining_a_fresh_sign_in_never_reauthorizes_or_replays_a_read() {
        let config = Config::default();
        let mut ui = prompt(&config, [Enter, Esc]);
        let mut attempts = 0;
        let result = ui
            .login(std::future::pending(), async |_| {
                attempts += 1;
                Ok(Some(Fake {
                    replies: [Reply(Source::Playlists, None, Err(Error::Expired))].into(),
                    ..Fake::default()
                }))
            })
            .await;
        assert_eq!(result, Err(Error::Expired));
        assert_eq!(attempts, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn only_deliberate_confirmation_revokes_once() {
        use KeyCode::Null;
        let config = Config::parse("schema_version=1\n[keys]\nrevoke='F8'\nremove='F4'").unwrap();
        for (keys, tiny, expected) in [
            (vec![F(4), Enter, Null], false, 0),
            (vec![F(8), Esc, Null], false, 0),
            (vec![F(8), Enter, Esc, Null], true, 0),
            (vec![F(8), Enter, Null], false, 1),
        ] {
            let count = std::rc::Rc::new(std::cell::Cell::new(0));
            let mut session = songs(0);
            session.revocations = Some(count.clone());
            let mut ui = prompt(&config, keys.clone());
            if tiny {
                ui.screen.backend_mut().resize(50, 15);
            }
            ui.account(session).await.unwrap();
            assert_eq!(count.get(), expected, "{keys:?}");
        }
    }

    #[tokio::test]
    async fn deadline_cancels_pending_read_but_never_restarts_revocation() {
        let config = Config::parse("schema_version=1\n[keys]\nrevoke='F8'").unwrap();
        for (keys, error) in [
            (vec![Enter], Error::Expired),
            (vec![Esc, F(8), Enter], Error::Revoke),
        ] {
            let mut ui = prompt(&config, keys);
            assert_eq!(
                ui.account(Fake {
                    stall: true,
                    ..Fake::default()
                })
                .await,
                Err(error)
            );
            let frame = rendered(ui.screen.backend());
            assert!(
                frame.contains("Loading your playlists") || frame.contains("Requesting revocation")
            );
        }
    }
}
