//! Run the normal player inside the consented account's lifetime. Account
//! operations remain cancellable and only a successful read changes the view.
use super::super::direct::Handoff;
use super::super::library::{Library, details};
use super::*;
use crossterm::event::MediaKeyCode;
use vibes::{
    app::{
        App,
        mouse::HitMap,
        music::{CatalogQuery, MusicRequest},
    },
    playback::{Intent, Repeat, Status as AudioStatus, UpdateEffect},
};

// Stop at the fifth consecutive failure or before looping over the same
// entries again. A new manual selection starts a new run.
#[derive(Default)]
struct Unavailable {
    next: Option<u64>,
    count: usize,
}

impl Unavailable {
    fn advance(&mut self, player: &mut vibes::playback::Player, before: Intent) -> bool {
        if self.next != Some(before.generation) {
            self.count = 0;
        }
        self.count += 1;
        if before.paused
            || before.stopped
            || before.seconds != 0
            || player.repeat == Repeat::One
            || self.count >= 5.min(player.queue().len())
            || (player.repeat != Repeat::All && player.current() + 1 >= player.queue().len())
        {
            return false;
        }
        player.skip(1);
        self.next = Some(player.intent().generation);
        true
    }
}

impl<B: Backend, E: Stream<Item = io::Result<Event>> + Unpin> Prompt<'_, B, E> {
    pub(super) async fn browse_with(
        &mut self,
        session: &mut impl Account,
        external: &mut impl Player,
    ) -> Result<Exit, Error> {
        self.play_session(session, external, Active::start).await
    }

    pub(super) async fn play_session(
        &mut self,
        session: &mut impl Account,
        external: &mut impl Player,
        mut start_audio: impl FnMut(&mut Streams, TrackId, Intent, Handoff) -> Active,
    ) -> Result<Exit, Error> {
        let mut library = Library::default();
        let mut app = App::music(self.config.clone(), self.authorized_audio);
        if let Some(settings) = &mut self.settings {
            settings.restore_preferences(&mut app).await;
        }
        let mut groups = super::super::catalog::browse::GROUPS;
        // Supplying --music-home opts this launch into all supported Music reads.
        let personal = if let Some(file) = self.music_home.clone() {
            match super::super::catalog::read_session(file.clone()).await {
                Ok(_) => {
                    groups[0] = "For You";
                    Some(file)
                }
                Err(reason) => {
                    crate::diagnostics::log::warn("browse", "session_unavailable");
                    let choice = self
                        .choose(
                            "Vibes   /   Signed-in Browse unavailable",
                            &[reason, "No Music request was sent. Your file is unchanged."],
                            &[(Open, "Public Browse"), QUIT],
                        )
                        .await?;
                    if choice != Open {
                        return Ok(Exit::Close);
                    }
                    None
                }
            }
        } else {
            None
        };
        app.set_browse_groups(&groups);
        if self.comments {
            app.enable_public_comments();
        }
        let mut loading = loading::Loading::default();
        let mut saves = playlist::Saves::default();
        let mut load_collection = true;
        let mut refresh = sync::Refresh::default();
        let cache_paths = self.cache_client.clone().zip(self.cache_path.clone());
        if cache_paths.is_some() || personal.is_some() || self.remember {
            let open = async {
                let channel = session.owner().await?;
                let Some((client, path)) = cache_paths else {
                    return Ok((channel, None));
                };
                let owner = cache::owner(&client, &channel);
                let cache = tokio::task::spawn_blocking(move || cache::Cache::open(&path, owner))
                    .await
                    .ok()
                    .and_then(Result::ok);
                Ok((channel, cache))
            };
            let opened = if self.remember {
                self.wait("Vibes", &["Opening playlists..."], open).await
            } else {
                self.during_startup(Stage::Opening, open).await
            };
            match opened.inspect_err(Error::warn) {
                Ok(Some((channel, cache))) => {
                    if cache.is_none() && self.cache_client.is_some() && self.cache_path.is_some() {
                        crate::diagnostics::log::warn("cache", "open_failed");
                        app.notice = "Playlist cache unavailable. Using session memory".into();
                    }
                    library.cache = cache;
                    library.browse_session = personal
                        .map(|file| super::super::catalog::browse::BrowseSession { file, channel });
                }
                Ok(None) => return Ok(Exit::Close),
                Err(e @ (Error::Expired | Error::Terminal(_) | Error::Interrupted)) => {
                    return Err(e);
                }
                Err(error) if personal.is_some() => return Err(error),
                Err(Error::Busy | Error::Forbidden) => {
                    load_collection = false;
                    loading.preload.stop();
                    app.notice = "Channel check unavailable. Try Playlists later".into();
                }
                Err(_) if self.remember => {
                    app.notice =
                        "Channel check failed. Cache and automatic renewal unavailable".into();
                }
                Err(_) => app.notice = "Playlist cache unavailable. Using session memory".into(),
            }
        }
        // A cold load already checks the collection. Only a restored snapshot
        // needs a deferred background check when its cooldown runs out.
        refresh.collection = library
            .cache
            .as_ref()
            .and_then(|c| c.get(&Source::Playlists))
            .is_none();
        // Begin at the collection itself. A cancelled read still leaves the
        // main player available for search, retry and revocation.
        if load_collection
            && let Some(exit) = self
                .handle_request(
                    MusicRequest::LoadPlaylists,
                    &mut app,
                    &mut library,
                    &mut loading,
                    session,
                    external,
                )
                .await?
        {
            return Ok(exit);
        }
        let mut recorder = cache::listening::Recorder::default();
        if self.authorized_audio {
            recorder.restore(&mut app, &mut library);
        } else {
            app.streaming_library(library.browse_session.is_some(), None);
        }
        let mut thread = comments::Thread::default();
        let mut lyrics = lyrics::Lyrics::default();
        let mut related = related::Related::default();
        let mut radio = radio::Radio::default();
        let mut streams = Streams::default();
        let mut unavailable = Unavailable::default();
        if self.prepare_allowed
            && self.config.ui.audio_cache
            && let Some(cache) = &library.cache
        {
            streams.cache = cache.audio().await;
            if streams.cache.is_none() {
                app.notice = "Audio cache unavailable. Streaming normally".into();
            }
        }
        if self.authorized_audio && !cfg!(test) {
            streams.warm_resolver();
        }
        let listener = if self.authorized_audio
            && let Some(instance) = self.instance
        {
            instance.listen().unwrap_or_else(|_| {
                app.notice =
                    "CLI controls unavailable. Check the private runtime directory.".into();
                None
            })
        } else {
            None
        };
        let mut incoming = Box::pin(crate::control::receive(&listener, None));
        let mut controls = remote::Controls::default();
        let mut hits = HitMap::default();
        let start = Instant::now();
        let mut dirty = true;
        let exit = 'player: loop {
            if dirty {
                if self.authorized_audio {
                    recorder.update(&mut app, &mut library, false);
                }
                if let Some(cache) = &mut library.cache
                    && cache.checkpoint(false).await.is_err()
                {
                    library.cache = None;
                    streams.cache = None;
                    self.cache_failed = true;
                    app.streaming_library(library.browse_session.is_some(), None);
                    app.notice = "Cache write failed. Use vibes cache clear after exit".into();
                }
                loading.sync(&mut app, &library, session);
                if self.comments
                    && app.public_comments()
                    && matches!(app.layer, Some(vibes::app::Layer::Playlists(_)))
                {
                    saves.prepare(session);
                }
                if !loading.opening() && !saves.busy() {
                    refresh.schedule(&app, &library, session);
                }
                radio.sync(&app, &library, self.radio_allowed, &loading);
                streams.quality(app.data_saver).await;
            }
            // Completing an intro wakes the loop without dirtying the frame.
            // Start the next delay now, independent of the playback clock.
            if self.prepare_allowed {
                let p = &app.player;
                streams.sync_queue(p.revision());
                let intent = p.intent();
                if intent.stopped || matches!(p.status, AudioStatus::Failed(_) | AudioStatus::Ended)
                {
                    streams.clear();
                } else if p.status == AudioStatus::Playing
                    && !intent.paused
                    && p.repeat != Repeat::One
                {
                    let current = library.recording(intent.entry.track.get());
                    let (before, after) = p.queue().split_at(p.current());
                    // Walk the active queue once, next song first. Browsing
                    // another page never authorizes speculative audio.
                    let queue = after
                        .iter()
                        .skip(1)
                        .chain(before)
                        .filter_map(|entry| library.recording(entry.track.get()))
                        .filter(|id| Some(*id) != current);
                    streams.schedule(queue, p.duration(), p.seconds, p.speed);
                } else {
                    streams.prepare(None);
                }
            }
            if dirty {
                app.refresh_side();
                let _frame = begin_frame().map_err(|_| Failure::Worker)?;
                crate::terminal::frame::present(
                    &mut self.screen,
                    self.guard.as_deref_mut(),
                    &mut app,
                    self.mono,
                    &mut hits,
                    |app| {
                        // Visibility depends on the new size. Actual reads run in the event loop.
                        let info = info::Info::for_player(
                            &app.player,
                            self.prepare_allowed && self.catalog_allowed,
                        );
                        let catalog = self.prepare_allowed || self.catalog_allowed;
                        related.sync(app, &mut library, catalog, info.related);
                        lyrics.sync(app, &library, catalog, &info);
                        thread.sync(app, &library, session, info.comments);
                    },
                )?;
                if !loading.opening() {
                    loading.preload.sync(&app, &library);
                }
                drop(_frame);
                dirty = false;
                if let Some(settings) = &mut self.settings
                    && settings
                        .player_opened(vibes::config::files::music::MusicSource::YouTube, &mut app)
                        .await
                {
                    dirty = true;
                    continue;
                }
            }
            let before = app.player.intent();
            let before_queue = app.player.current();
            let elapsed = || start.elapsed().as_millis() as u64;
            let hint = app
                .prefix
                .wake()
                .map(|ms| start + Duration::from_millis(ms));
            let error_until = app
                .playlist_error
                .as_ref()
                .map(|error| Instant::from_std(error.until));
            let update = async {
                match self.active.as_mut() {
                    Some(active) => active.update().await,
                    None => std::future::pending().await,
                }
            };
            let reload = async {
                match self.settings.as_mut() {
                    Some(settings) => settings.next().await,
                    None => std::future::pending().await,
                }
            };
            // Apply already-available rows before interpreting the next key.
            // Network futures yield between batches.
            let event = tokio::select! {
                biased;
                _=tokio::time::sleep_until(app.sleep.map(Instant::from_std).unwrap_or(start)), if app.sleep.is_some()=>{
                    app.expire_sleep(std::time::Instant::now());
                    self.drive(&app,&library,before,&mut streams, false, &mut start_audio).await?;
                    dirty=true;
                    continue;
                }
                _ = tokio::time::sleep_until(error_until.unwrap_or(start)), if error_until.is_some() => {
                    app.playlist_error = None;
                    dirty = true;
                    continue;
                }
                step = saves.next() => {
                    if let Some(exit) = self.advance_save(&mut saves, step, &mut app, &mut library, &mut loading, session).await? {
                        break 'player exit;
                    }
                    dirty = true;
                    continue;
                }
                result = refresh.next(), if app.layer.is_none() && !loading.opening() && !saves.busy() => {
                    if let Some(result) = result {
                        refresh.complete(result,&mut library,&mut app,&mut loading.preload)?;
                    }
                    dirty=true;
                    continue;
                }
                () = streams.advance() => continue,
                result = loading.next(session) => {
                    if let Some(page) = result? {
                        loading.complete(page, &mut app, &mut library)?;
                        if std::mem::take(&mut loading.collection_updated) {
                            refresh.collection_updated(&library);
                        }
                        self.drive(&app,&library,before,&mut streams, false, &mut start_audio).await?;
                        dirty = true;
                    }
                    continue;
                }
                result = thread.next() => {
                    thread.complete(&mut app,result)?;
                    dirty=true;
                    continue;
                }
                result = related.next() => {
                    related.complete(&mut app,&mut library,result);
                    dirty=true;
                    continue;
                }
                result = lyrics.next() => {
                    lyrics.complete(&mut app, &library, result);
                    dirty = true;
                    continue;
                }
                (config, _) = reload => {
                    app.reconfigure(config);
                    self.drive(&app,&library,before,&mut streams,false,&mut start_audio).await?;
                    self.config = app.config.clone();
                    if !self.config.ui.audio_cache { streams.cache = None; }
                    if let Some(guard) = &mut self.guard {guard.capture(self.config.ui.mouse).map_err(|_| Failure::Capture)?;}
                    dirty = true;
                    continue;
                }
                result=radio.next()=>{
                    radio.complete(&mut app,&mut library,result);
                    self.drive(&app,&library,before,&mut streams, false, &mut start_audio).await?;
                    dirty=true;
                    continue;
                }
                update = update => {
                    if crate::terminal::frame::levels(
                        &mut self.screen, self.guard.as_deref_mut(), &mut app, self.mono, &mut hits, update,
                    )? {
                        if before.analyze != app.player.intent().analyze {
                            self.drive(&app,&library,before,&mut streams, false, &mut start_audio).await?;
                        }
                        continue;
                    }
                    let effect = app.player.apply(update);
                    if effect == UpdateEffect::Applied && update.status == AudioStatus::Playing {
                        unavailable = Unavailable::default();
                    }
                    let skipped = effect == UpdateEffect::Applied && update.status.failed()
                        && update.seek == before.seek
                        && self.active.as_mut().is_some_and(Active::unavailable)
                        && unavailable.advance(&mut app.player, before);
                    if skipped {
                        app.notice = "Skipped unavailable song. Select it in Queue to retry".into();
                        crate::diagnostics::log::timing("skip_unavailable");
                        if app.queue_cursor==before_queue {app.queue_cursor=app.player.current();}
                    }
                    if effect == UpdateEffect::Ended {
                        if !before.paused {
                            radio.ended(&app, before.generation);
                            loading.ended(&app);
                        }
                        if app.queue_cursor==before_queue {app.queue_cursor=app.player.current();}
                    }
                    let analysis_changed = effect == UpdateEffect::Applied
                        && before.analyze != app.player.intent().analyze
                        && matches!(update.status, AudioStatus::Playing | AudioStatus::Paused);
                    if skipped || analysis_changed || matches!(effect, UpdateEffect::Ended | UpdateEffect::RestartSeek) {
                        self.drive(&app,&library,before,&mut streams, effect == UpdateEffect::Ended, &mut start_audio).await?;
                    } else if matches!(app.player.status, AudioStatus::Ended | AudioStatus::Failed(_)) {
                        self.stop_audio().await?;
                    }
                    dirty = true;
                    continue;
                }
                _ = tokio::time::sleep_until(hint.unwrap_or(start)), if hint.is_some() => {
                    dirty = app.on_time(elapsed());
                    continue;
                }
                event = self.events.next() => event.transpose().map_err(|_| Failure::Input)?,
                command = &mut incoming => {
                    let reply = controls.request(command, &mut app, &library, loading.opening(), self.catalog_allowed);
                    dirty = before != app.player.intent() || matches!(reply, Some((_, crate::control::Reply::Opened)));
                    incoming = Box::pin(crate::control::receive(&listener, reply));
                    self.drive(&app, &library, before, &mut streams, false, &mut start_audio).await?;
                    continue;
                }
                (caller, reply) = controls.complete(&mut app, &mut library) => {
                    caller.answer(reply).await;
                    self.drive(&app, &library, before, &mut streams, false, &mut start_audio).await?;
                    dirty = before != app.player.intent();
                    continue;
                }
            };
            match event {
                None => {
                    crate::diagnostics::log::warn("terminal", "input_closed");
                    break Exit::Close;
                }
                Some(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                    if let KeyCode::Media(media) = key.code {
                        // Hardware events may control an existing stream, never start resolution.
                        if self.active.is_none()
                            || key.kind != KeyEventKind::Press
                            || !matches!(
                                media,
                                MediaKeyCode::Play
                                    | MediaKeyCode::Pause
                                    | MediaKeyCode::PlayPause
                                    | MediaKeyCode::Stop
                                    | MediaKeyCode::LowerVolume
                                    | MediaKeyCode::RaiseVolume
                                    | MediaKeyCode::MuteVolume
                            )
                        {
                            continue;
                        }
                        crate::desktop::media(&mut app.player, media);
                    } else {
                        let previous = app.player.effects.meter;
                        app.input(key, elapsed());
                        if previous != app.player.effects.meter
                            && let Some(settings) = &self.settings
                        {
                            settings.save_meter(&mut app).await;
                        }
                    }
                }
                Some(Event::Mouse(mouse))
                    if crate::terminal::frame::mouse(
                        &mut self.screen,
                        self.guard.as_deref_mut(),
                        &mut app,
                        self.mono,
                        &mut hits,
                        mouse,
                        elapsed(),
                    )? =>
                {
                    if let Some(settings) = &mut self.settings {
                        settings.save_pins(&mut app).await;
                    }
                }
                Some(Event::Paste(text)) => app.paste(&text),
                Some(Event::Resize(..)) => {}
                _ => continue,
            }
            if app.reload
                && let Some(settings) = &mut self.settings
            {
                settings.request();
                app.reload = false;
            }
            if app.quit {
                break Exit::Close;
            }
            while let Some(request) = app.take_music_request() {
                match request {
                    MusicRequest::ShareLink(id) => {
                        app.notice = match library.recording(id) {
                            Some(track) => {
                                match begin_frame().and_then(|out| copy_link(out, track)) {
                                    Ok(()) => "Link sent to clipboard",
                                    Err(_) => "Could not copy song link",
                                }
                            }
                            None => "Song link unavailable",
                        }
                        .into();
                        continue;
                    }
                    MusicRequest::ListeningHistory
                    | MusicRequest::SaveQueue(_)
                    | MusicRequest::RecordHistory(_)
                    | MusicRequest::ClearHistory => {
                        if self.authorized_audio {
                            recorder.configure(&mut app, &mut library, request);
                        }
                        continue;
                    }
                    MusicRequest::Add { .. } => {
                        loading.duplicate(&mut app, &request);
                        if let Some(exit) = self
                            .add_to_playlist(request, &mut app, &library, &mut saves, session)
                            .await?
                        {
                            break 'player exit;
                        }
                        if saves.busy() {
                            refresh.supersede(&Source::Playlists);
                            loading.preload.invalidate();
                        }
                        continue;
                    }
                    MusicRequest::RemoveEntry { page, .. } => {
                        if library.source(page).is_some_and(|s| saves.editing(s)) {
                            app.notice = "Wait for the playlist save before removing a song".into();
                            continue;
                        }
                        refresh.supersede(&Source::Playlists);
                        loading.preload.invalidate();
                    }
                    MusicRequest::RefreshPlaylist { page } => {
                        if let Some(source) = library.source(page) {
                            if saves.editing(source)
                                || (*source == Source::Playlists && saves.busy())
                            {
                                app.notice = "Playlist save in progress".into();
                                continue;
                            }
                            refresh.supersede(source);
                        }
                    }
                    MusicRequest::Compose { track, parent } => {
                        if !self.comments || app.comments_target() != Some(track) {
                            continue;
                        }
                        tokio::select! {
                            biased;
                            result=session.channel()=>match result {
                                Ok(channel)=>thread.prepare(&mut app,track,parent,channel),
                                Err(Error::Expired)=>return Err(Error::Expired),
                                Err(_)=>app.notice="Cannot verify your YouTube channel. Nothing posted".into(),
                            },
                            action=self.choose("Vibes   /   YouTube",&["Checking your YouTube channel..."],&[(Cancel,"Cancel"),QUIT])=>{
                                if action?==Quit {break 'player Exit::Close;}
                            }
                        }
                        continue;
                    }
                    MusicRequest::SubmitComment {
                        track,
                        parent,
                        text,
                    } => {
                        let Some(id) = thread.take_destination(&app, track, parent) else {
                            app.notice = "Comment target changed. Nothing posted".into();
                            continue;
                        };
                        let song = library
                            .track(track)
                            .and_then(|r| r.track.as_ref())
                            .ok_or(Error::Response)?;
                        if let Some(exit) = self
                            .submit(&mut app, session, song, id.as_deref(), &text)
                            .await?
                        {
                            break 'player exit;
                        }
                        thread.invalidate(song);
                        continue;
                    }
                    MusicRequest::OnlineRelated if self.prepare_allowed || self.catalog_allowed => {
                        related.retry();
                        continue;
                    }
                    _ => {}
                }
                if let Some(exit) = self
                    .handle_request(
                        request,
                        &mut app,
                        &mut library,
                        &mut loading,
                        session,
                        external,
                    )
                    .await?
                {
                    break 'player exit;
                }
            }
            self.drive(
                &app,
                &library,
                before,
                &mut streams,
                false,
                &mut start_audio,
            )
            .await?;
            dirty = true;
        };
        if self.authorized_audio && exit == Exit::Close {
            recorder.update(&mut app, &mut library, true);
        }
        if let Some(cache) = &mut library.cache
            && cache.checkpoint(true).await.is_err()
        {
            crate::diagnostics::log::warn("cache", "checkpoint_failed");
            self.cache_failed = true;
        }
        Ok(exit)
    }

    async fn drive(
        &mut self,
        app: &App,
        library: &Library,
        before: Intent,
        streams: &mut Streams,
        natural_end: bool,
        start_audio: &mut impl FnMut(&mut Streams, TrackId, Intent, Handoff) -> Active,
    ) -> Result<(), Error> {
        let intent = app.player.intent();
        if !self.authorized_audio || before == intent {
            return Ok(());
        }
        if before.generation == intent.generation
            && before.analyze != intent.analyze
            && self.active.is_none()
        {
            return Ok(());
        }
        if before.generation == intent.generation
            && let Some(active) = &self.active
        {
            active.send(intent);
            return Ok(());
        }
        if intent.stopped || intent.paused {
            return self.stop_audio().await;
        }
        // Validate the new track before taking ownership of the old worker.
        let track = library
            .track(intent.entry.track.get())
            .and_then(|row| row.track.clone())
            .ok_or(Error::Response)?;
        let handoff = match self.active.take() {
            None => Handoff::default(),
            Some(active) if natural_end => {
                Handoff::from_decoder(active.finish().await.map_err(|_| Failure::PlaybackTask)?)
            }
            Some(active) => active.replace().await,
        };
        streams.sync_queue(app.player.revision());
        self.active = Some(start_audio(streams, track, intent, handoff));
        Ok(())
    }

    async fn allow_catalog(&mut self) -> Result<Action, Error> {
        if self.catalog_allowed {
            return Ok(Open);
        }
        let choices = [(Open, "I have permission"), (Cancel, "Back"), QUIT];
        self.choose(
            "Vibes   /   YouTube Music catalog",
            &[
                "The catalog uses the open source tool ytmusicapi.",
                "Continue only with provider permission for this method.",
                "Search sends your query. Top Picks and Radio can send a song ID.",
                "Discovery reads releases and trends.",
                "Related sends a song ID. Lyrics stay anonymous.",
                "With --music-home, catalog reads use your Music account.",
                "Consent lasts until you sign out. List filters stay local.",
            ],
            &choices,
        )
        .await
    }

    pub(super) async fn handle_request(
        &mut self,
        request: MusicRequest,
        app: &mut App,
        library: &mut Library,
        loading: &mut loading::Loading,
        session: &mut impl Account,
        external: &mut impl Player,
    ) -> Result<Option<Exit>, Error> {
        use MusicRequest::*;
        if loading.duplicate(app, &request) {
            return Ok(None);
        }
        let (query, parent) = match request {
            ShareLink(_) | ListeningHistory | SaveQueue(_) | RecordHistory(_) | ClearHistory => {
                unreachable!("player handles local actions")
            }
            Compose { .. } | SubmitComment { .. } => {
                unreachable!("comment requests are bound to the active thread")
            }
            RefreshPlaylist { page } => {
                if app.browse_request_current(&request)
                    && let Some(source) = library.source(page)
                {
                    loading.refresh_playlist(app, page, source.clone(), session);
                }
                return Ok(None);
            }
            LikedSongs | Sections { .. } | Folder { .. } | Shelf { .. } | RefreshBrowse { .. } => {
                match self.allow_catalog().await? {
                    Open => self.catalog_allowed = true,
                    Quit => return Ok(Some(Exit::Close)),
                    _ => return Ok(None),
                }
                loading.browse(app, request, library)?;
                return Ok(None);
            }
            Catalog(_) | RefreshCatalog { .. } => {
                let key = match &request {
                    Catalog(key) => {
                        if self.catalog_allowed
                            && let Some(page) = library.cached_catalog(key)
                        {
                            app.show_music(page);
                            return Ok(None);
                        }
                        if matches!(key, CatalogQuery::Radio(None)) {
                            app.notice = "Select a song to start Radio".into();
                            return Ok(None);
                        }
                        key.clone()
                    }
                    RefreshCatalog { page, seed } => {
                        library.mix_query(*page, *seed).ok_or(Error::Response)?
                    }
                    _ => unreachable!("only catalog requests reach this branch"),
                };
                let Some(query) = super::super::catalog::Query::new(&key, library) else {
                    app.notice = "Select an available song first".into();
                    return Ok(None);
                };
                match self.allow_catalog().await? {
                    Open => self.catalog_allowed = true,
                    Quit => return Ok(Some(Exit::Close)),
                    _ => return Ok(None),
                }
                loading.catalog(app, request, key, query, library.browse_session.clone());
                return Ok(None);
            }
            Revoke => {
                return match self
                    .choose(
                        "Vibes   /   Revoke Google access?",
                        &[
                            "Clear cached lists and audio, revoke access and close Vibes?",
                            "This may revoke access for every app in this Google project.",
                            "Closing without revoking leaves the Google grant in place.",
                        ],
                        &[(Open, "Revoke access"), (Cancel, "Cancel")],
                    )
                    .await?
                {
                    Open => Ok(Some(Exit::Revoke)),
                    Quit => Ok(Some(Exit::Close)),
                    _ => Ok(None),
                };
            }
            OnlineRelated | OnlineLyrics => {
                match self.allow_catalog().await? {
                    Open => self.catalog_allowed = true,
                    Quit => return Ok(Some(Exit::Close)),
                    _ => (),
                }
                return Ok(None);
            }
            LyricFile(path) => {
                // User-entered paths stay local. Keep disk I/O off the terminal thread.
                let reader = tokio::task::spawn_blocking(move || {
                    vibes::lyrics::Sheet::read(std::path::Path::new(&path), None)
                });
                finish_lyric_read(app, reader).await;
                return Ok(None);
            }
            Details(id) => {
                let row = library.track(id).ok_or(Error::Response)?;
                let lines = details(row);
                let lines: Vec<_> = lines.iter().map(String::as_str).collect();
                let mut choices = vec![(Cancel, "Back"), QUIT];
                if row.track.is_some() {
                    choices.insert(
                        0,
                        (
                            Pause,
                            if self.authorized_audio {
                                "Play"
                            } else {
                                "Open in YouTube Music"
                            },
                        ),
                    );
                }
                match self
                    .choose("Vibes   /   YouTube   /   Entry details", &lines, &choices)
                    .await?
                {
                    Pause => app.play_music(id),
                    Quit => return Ok(Some(Exit::Close)),
                    _ => {}
                }
                return Ok(None);
            }
            External(id) => {
                let row = library.track(id).ok_or(Error::Response)?;
                let track = row.track.as_ref().ok_or(Error::Response)?;
                let action = self.external_player(external, track, &row.title).await?;
                return Ok((action == Quit).then_some(Exit::Close));
            }
            LoadDestinations | LoadPlaylists => (Read::default(), None),
            RemoveEntry { .. } => {
                return self
                    .remove_from_playlist(request, app, library, loading, session)
                    .await;
            }
            Add { .. } => unreachable!("player queues confirmed additions"),
            Entries { collection, index } => (
                library.entries(collection, index).ok_or(Error::Response)?,
                Some(collection),
            ),
        };
        let display = if let Some(display) = library
            .cached(&query.source)
            .or_else(|| library.restore(&query.source, parent))
        {
            display
        } else {
            let first = loading.preload.take(&query.source);
            if let Entries { collection, index } = request {
                let read = first.unwrap_or_else(|| Box::pin(session.read(query)));
                loading.entries(app, collection, index, read);
                return Ok(None);
            }
            let page = match self.load(session, query, first).await? {
                super::Load::Close => return Ok(Some(Exit::Close)),
                super::Load::Dismissed => return Ok(None),
                super::Load::Page(page) => page,
            };
            let Some(display) = library.store(page, parent) else {
                app.notice = "Session library full. Close and sign in again".into();
                return Ok(None);
            };
            display
        };
        if request == LoadDestinations {
            app.show_destinations(display);
        } else {
            if let Some(key) = display.key {
                loading.reopen(key);
            }
            // Esc should return to the selected playlist.
            // Switching from another song list preserves the exact prior view.
            if let Entries { collection, index } = request
                && app.music_page().is_some_and(|p| !p.songs())
            {
                app.show_music_parent(library.display(collection).ok_or(Error::Response)?, index);
            }
            app.show_music(display);
        }
        Ok(None)
    }
}

// OSC 52 writes to the terminal's clipboard. Only the canonical watch URL
// built from a validated recording ID can reach this escape sequence.
fn copy_link(mut out: impl io::Write, track: &TrackId) -> io::Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    write!(out, "\x1b]52;c;{}\x07", STANDARD.encode(track.link()))?;
    out.flush()
}

async fn finish_lyric_read(
    app: &mut App,
    reader: tokio::task::JoinHandle<io::Result<vibes::lyrics::Sheet>>,
) {
    match reader.await {
        Ok(Ok(sheet)) => app.set_lyrics(sheet),
        Ok(Err(_)) | Err(_) => app.notice = "Cannot read lyrics. Check .lrc or .txt file".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn share_only_sends_the_public_song_link() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let track = TrackId::parse("aZ03x-_9876".into()).unwrap();
        let mut bytes = vec![];
        copy_link(&mut bytes, &track).unwrap();
        let payload = bytes
            .strip_prefix(b"\x1b]52;c;")
            .unwrap()
            .strip_suffix(b"\x07")
            .unwrap();
        assert_eq!(
            STANDARD.decode(payload).unwrap(),
            b"https://music.youtube.com/watch?v=aZ03x-_9876"
        );
        assert!(copy_link(&mut [0u8; 3][..], &track).is_err());
    }

    #[tokio::test]
    async fn cancelled_lyric_read_stays_a_file_error() {
        let mut app = App::music(Config::default(), true);
        let reader = tokio::spawn(std::future::pending());
        reader.abort();
        finish_lyric_read(&mut app, reader).await;
        assert_eq!(app.notice, "Cannot read lyrics. Check .lrc or .txt file");
        assert!(!app.quit);
    }
}

#[cfg(test)]
mod unavailable_tests {
    use super::*;
    use vibes::playback::Player;

    #[test]
    fn unavailable_never_loops_or_discards_queue_entries() {
        for (len, repeat, skips) in [
            (1, Repeat::All, 0),
            (3, Repeat::All, 2),
            (7, Repeat::All, 4),
            (2, Repeat::One, 0),
            (3, Repeat::Off, 2),
        ] {
            let mut player = Player::local(&vec![1; len], true);
            player.repeat = repeat;
            player.play(0);
            let mut run = Unavailable::default();
            for i in 0..=skips {
                let before = player.intent();
                assert_eq!(run.advance(&mut player, before), i < skips);
                assert_eq!(player.queue().len(), len);
            }
            player.play(0);
            player.paused = true;
            let before = player.intent();
            assert!(!run.advance(&mut player, before));
            player.play(0);
            let before = player.intent();
            assert_eq!(run.advance(&mut player, before), skips > 0);
        }
    }
}
