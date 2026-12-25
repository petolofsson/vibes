//! Review each playlist edit in the signed-in terminal before writing.
use super::*;
use crate::youtube::{
    api::Row,
    library::{Library, display_title},
};
use futures_util::future::LocalBoxFuture;
use std::collections::{HashSet, VecDeque};
use vibes::app::{App, PlaylistError, music::MusicRequest};

const TITLE: &str = "Save to YouTube Music?";

fn save_error(app: &mut App, message: impl Into<String>) {
    app.notice.clear();
    app.playlist_error = Some(PlaylistError {
        message: message.into(),
        until: (Instant::now() + Duration::from_secs(5)).into_std(),
    });
}

#[derive(Default)]
enum Channel {
    #[default]
    Unknown,
    Checking(LocalBoxFuture<'static, Result<String, Error>>),
    Ready(Result<String, Error>),
}

impl Channel {
    async fn resolve(&mut self) {
        if let Self::Checking(lookup) = self {
            *self = Self::Ready(lookup.await);
        }
    }
}

struct Addition {
    channel: String,
    collection: usize,
    source: Source,
    title: String,
    summary: String,
    songs: Vec<(u16, TrackId)>,
    saved: Vec<u16>,
    generation: u64,
    filter: String,
    from_playback: bool,
}

pub(super) enum Step {
    Read(PlaylistRead, Result<Page, Error>),
    Write(Page, Result<Row, Error>),
}

// The player owns the only in-flight operation. Input and redraws can interrupt
// polling without restarting a request. Signing out drops the entire queue.
#[derive(Default)]
pub(super) struct Saves {
    channel: Channel,
    jobs: VecDeque<Addition>,
    work: Option<LocalBoxFuture<'static, Step>>,
}

impl Saves {
    // Look up the signed-in name once, while the listener picks a destination.
    pub fn prepare(&mut self, session: &mut impl Account) {
        if matches!(self.channel, Channel::Unknown) {
            self.channel = Channel::Checking(Box::pin(session.channel()));
        }
    }

    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }

    pub fn editing(&self, source: &Source) -> bool {
        self.jobs.iter().any(|job| &job.source == source)
    }

    fn read(&mut self, session: &mut impl Account, list: PlaylistRead) {
        let read = session.read(list.query());
        self.work = Some(Box::pin(async move { Step::Read(list, read.await) }));
    }

    fn write(&mut self, session: &mut impl Account, page: Page) {
        let job = &self.jobs[0];
        let Source::Entries(list) = &job.source else {
            unreachable!()
        };
        let insert = session.insert(list, &job.songs[job.saved.len()].1);
        self.work = Some(Box::pin(async move { Step::Write(page, insert.await) }));
    }

    pub async fn next(&mut self) -> Step {
        self.channel.resolve().await;
        match &mut self.work {
            Some(work) => work.await,
            None => std::future::pending().await,
        }
    }

    fn finish(&mut self, session: &mut impl Account) {
        self.work = None;
        self.jobs.pop_front();
        if self.busy() {
            self.read(session, PlaylistRead::new(Source::Playlists));
        }
    }
}

impl Addition {
    fn still_here(&self, app: &App) -> bool {
        app.layer.is_none()
            && self.generation == app.nav.generation
            && self.filter == app.view().filter
    }

    fn lines(&self) -> [String; 3] {
        [
            format!("Channel    {}", clipped(&self.channel, 54)),
            format!("Playlist   {}", clipped(&self.title, 54)),
            self.summary.clone(),
        ]
    }

    fn apply(
        &self,
        page: Page,
        failure: Option<Error>,
        app: &mut App,
        library: &mut Library,
        loading: &mut loading::Loading,
    ) -> Result<(), Error> {
        let updated = if library.cached(&page.source).is_some() {
            library.reconcile(app, page).is_some()
        } else {
            library.store(page, Some(self.collection)).is_some()
        };
        if updated {
            loading.saved(app, library, &self.source);
        }
        // A later search, filter or navigation belongs to the user.
        if self.still_here(app) {
            app.playlist_saved(&self.saved, self.from_playback);
        }
        let count = self.saved.len();
        let total = self.songs.len();
        if let Some(error) = failure {
            if error == Error::Expired {
                return Err(error);
            }
            error.warn();
            // A lost response can hide a successful insert. Only suggest a
            // retry when we know this song was not added.
            let failed = matches!(error, Error::Forbidden | Error::Scope | Error::SaveFailed);
            match (failed, count) {
                (true, 0) => save_error(app, Error::SaveFailed.details().2),
                (true, _) => {
                    save_error(app, format!("Save failed. {count}/{total} saved"));
                }
                (_, 0) => save_error(app, "Save unconfirmed. Check YouTube"),
                _ => save_error(app, format!("{count}/{total} confirmed. Check YouTube")),
            }
        } else if updated {
            app.notice = format!("Saved {count} to {} on YouTube", clipped(&self.title, 36));
        } else {
            app.notice = format!("Saved {count} on YouTube. Refresh the playlist");
        }
        Ok(())
    }
}

impl<B: Backend, E: Stream<Item = io::Result<Event>> + Unpin> Prompt<'_, B, E> {
    pub(super) async fn add_to_playlist(
        &mut self,
        request: MusicRequest,
        app: &mut App,
        library: &Library,
        saves: &mut Saves,
        session: &mut impl Account,
    ) -> Result<Option<Exit>, Error> {
        let MusicRequest::Add {
            collection,
            index,
            tracks,
            from_playback,
        } = request
        else {
            unreachable!()
        };
        if !self.comments || !app.public_comments() {
            app.notice = "Read-only session. Nothing saved".into();
            return Ok(None);
        }
        let source = library
            .entries(collection, index)
            .ok_or(Error::Response)?
            .source;
        let old = library.display(collection).ok_or(Error::Response)?;
        let title = old.rows[usize::from(index)].title.clone();
        let mut seen = HashSet::new();
        let mut songs = Vec::new();
        for id in tracks {
            let Some(song) = library.recording(id) else {
                app.notice = "Song unavailable. Nothing saved".into();
                return Ok(None);
            };
            if seen.insert(song) {
                songs.push((id, song.clone()));
            }
        }
        if songs.is_empty() {
            return Ok(None);
        }
        if saves.jobs.iter().map(|j| j.songs.len()).sum::<usize>() + songs.len()
            > vibes::playback::MAX_QUEUE
        {
            app.notice = "Too many pending songs. Wait for the current save".into();
            return Ok(None);
        }
        let summary = if let [(id, _)] = songs.as_slice() {
            format!(
                "Song       {}",
                clipped(&library.track(*id).ok_or(Error::Response)?.title, 54)
            )
        } else {
            format!("Songs      {}", songs.len())
        };
        saves.prepare(session);
        let destination = format!("Playlist   {}", clipped(&title, 54));
        let lines = [destination.as_str(), &summary, "Checking channel..."];
        tokio::select! {
            biased;
            () = saves.channel.resolve() => {}
            result = self.choose(TITLE, &lines, &[(Cancel,"Cancel")]) => {
                return Ok((result? == Quit).then_some(Exit::Close));
            }
        }
        let channel = match &saves.channel {
            Channel::Ready(Ok(name)) => name.clone(),
            Channel::Ready(Err(Error::Expired)) => return Err(Error::Expired),
            _ => {
                saves.channel = Channel::Unknown;
                app.notice = "Cannot verify your channel. Nothing saved".into();
                return Ok(None);
            }
        };
        let job = Addition {
            channel,
            collection,
            source,
            title,
            summary,
            songs,
            saved: Vec::new(),
            generation: app.nav.generation,
            filter: app.view().filter.clone(),
            from_playback,
        };
        let [channel, playlist, summary] = job.lines();
        let choice = self
            .confirm_playlist(
                TITLE,
                &[
                    &channel,
                    &playlist,
                    &summary,
                    "Save missing songs to this playlist.",
                ],
                (Open, "Save"),
            )
            .await?;
        if choice != Open {
            return Ok((choice == Quit).then_some(Exit::Close));
        }
        if !saves.busy() {
            saves.read(session, PlaylistRead::new(Source::Playlists));
        }
        saves.jobs.push_back(job);
        Ok(None)
    }

    pub(super) async fn advance_save(
        &mut self,
        saves: &mut Saves,
        step: Step,
        app: &mut App,
        library: &mut Library,
        loading: &mut loading::Loading,
        session: &mut impl Account,
    ) -> Result<Option<Exit>, Error> {
        let job = &mut saves.jobs[0];
        match step {
            Step::Read(_, Err(Error::Expired)) => return Err(Error::Expired),
            Step::Read(_, Err(error)) => {
                error.warn();
                save_error(app, Error::SaveFailed.details().2);
            }
            Step::Read(mut list, Ok(batch)) => {
                if list.push(batch).is_err() {
                    save_error(app, Error::SaveFailed.details().2);
                } else if list.page.next.is_some() {
                    saves.read(session, list);
                    return Ok(None);
                } else if list.page.source == Source::Playlists {
                    let Source::Entries(id) = &job.source else {
                        unreachable!()
                    };
                    if list.page.rows.iter().any(|r| {
                        r.playlist.as_ref() == Some(id) && display_title(&r.title) == job.title
                    }) {
                        let source = job.source.clone();
                        saves.read(session, PlaylistRead::new(source));
                        return Ok(None);
                    }
                    save_error(app, "Playlist changed. Refresh Playlists");
                } else {
                    let present: HashSet<_> = list
                        .page
                        .rows
                        .iter()
                        .filter_map(|r| r.track.as_ref())
                        .collect();
                    let duplicate = job.songs.iter().all(|(_, id)| present.contains(id));
                    if !duplicate {
                        job.songs.retain(|(_, id)| !present.contains(id));
                    }
                    if list.page.rows.len() + job.songs.len() > vibes::playback::MAX_QUEUE {
                        save_error(app, "Playlist save failed. List too large");
                    } else if duplicate && !job.still_here(app) {
                        // A delayed duplicate prompt must not take over a new screen.
                        app.notice =
                            format!("Already in {}. Nothing added", clipped(&job.title, 36));
                    } else {
                        if duplicate {
                            let [channel, playlist, summary] = job.lines();
                            let choice = self
                                .confirm_playlist(
                                    TITLE,
                                    &[
                                        &channel,
                                        &playlist,
                                        &summary,
                                        "Already in playlist. Add again?",
                                    ],
                                    (AddToPlaylist, "Add again"),
                                )
                                .await?;
                            if choice != AddToPlaylist {
                                saves.finish(session);
                                return Ok((choice == Quit).then_some(Exit::Close));
                            }
                        }
                        saves.write(session, list.page);
                        return Ok(None);
                    }
                }
            }
            Step::Write(mut page, result) => {
                let failure = match result {
                    Ok(row) => {
                        page.rows.push(row);
                        job.saved.push(job.songs[job.saved.len()].0);
                        if job.saved.len() < job.songs.len() {
                            saves.write(session, page);
                            return Ok(None);
                        }
                        None
                    }
                    Err(error) => Some(error),
                };
                job.apply(page, failure, app, library, loading)?;
            }
        }
        saves.finish(session);
        Ok(None)
    }

    async fn owned_playlist(
        &mut self,
        session: &mut impl Account,
        app: &mut App,
        library: &mut Library,
        query: Read<'_>,
        title: &str,
    ) -> Result<Load, Error> {
        let Source::Entries(list) = &query.source else {
            return Err(Error::Response);
        };
        // A restored collection can be stale. Never trust a cached ID alone.
        let owned = match self.load(session, Read::default(), None).await? {
            Load::Page(page) => page,
            Load::Close => return Ok(Load::Close),
            Load::Dismissed => return Ok(Load::Dismissed),
        };
        if !owned
            .rows
            .iter()
            .any(|r| r.playlist.as_ref() == Some(list) && display_title(&r.title) == title)
        {
            library.reconcile(app, owned);
            app.notice = "Playlist changed. Open it again".into();
            return Ok(Load::Dismissed);
        }
        self.load(session, query, None).await
    }

    async fn review_playlist(
        &mut self,
        session: &mut impl Account,
        app: &mut App,
        heading: &str,
        lines: &[&str],
        action: (Action, &str),
    ) -> Result<Action, Error> {
        let channel = tokio::select! {
            biased;
            result = session.channel() => match result {
                Ok(name) => name,
                Err(Error::Expired) => return Err(Error::Expired),
                Err(_) => {
                    app.notice = "Cannot verify your channel. No changes made".into();
                    return Ok(Cancel);
                }
            },
            result = self.choose(heading, &["Checking channel..."], &[(Cancel,"Cancel")]) => {
                return result;
            }
        };
        let name = format!("Channel    {}", clipped(&channel, 54));
        let mut summary = vec![name.as_str()];
        summary.extend_from_slice(lines);
        self.confirm_playlist(heading, &summary, action).await
    }

    pub(super) async fn remove_from_playlist(
        &mut self,
        request: MusicRequest,
        app: &mut App,
        library: &mut Library,
        loading: &loading::Loading,
        session: &mut impl Account,
    ) -> Result<Option<Exit>, Error> {
        use vibes::{navigation::Pane, provider::Item};
        let MusicRequest::RemoveEntry { page: key, track } = request else {
            unreachable!()
        };
        if !self.comments || !app.public_comments() {
            app.notice = "Read-only session. Nothing removed".into();
            return Ok(None);
        }
        if loading.pending(key) {
            app.notice = "Finish loading the playlist before removing".into();
            return Ok(None);
        }
        let item = Item::Track(track);
        let Some((source @ Source::Entries(_), display)) =
            library.source(key).cloned().zip(library.display(key))
        else {
            app.notice = "Open a playlist you own to remove songs".into();
            return Ok(None);
        };
        if app.focus != Pane::List
            || app.view().selected() != Some(item)
            || display.row(item).is_none()
            || !app
                .music_page()
                .is_some_and(|p| p.key == Some(key) && p.collection.is_some() && p.mix.is_none())
        {
            app.notice = "Selection changed. Reopen menu".into();
            return Ok(None);
        };
        let original = library.track(track).ok_or(Error::Response)?;
        let Some(entry) = original.entry.clone() else {
            app.notice = "Missing playlist entry. Refresh and try again".into();
            return Ok(None);
        };
        let song = original.track.clone();
        let query = Read { source, page: None };
        let mut page = match self
            .owned_playlist(session, app, library, query, &display.title)
            .await?
        {
            Load::Page(page) => page,
            Load::Close => return Ok(Some(Exit::Close)),
            Load::Dismissed => return Ok(None),
        };
        // A video can occur more than once. Only the original occurrence is eligible.
        let mut matches = page
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.entry.as_ref() == Some(&entry));
        let Some((index, row)) = matches
            .next()
            .filter(|(_, r)| r.track == song && matches.next().is_none())
        else {
            library.reconcile(app, page);
            app.notice = "Playlist changed. Nothing removed".into();
            return Ok(None);
        };
        let choice = self
            .review_playlist(
                session,
                app,
                "Remove from YouTube Music playlist?",
                &[
                    &format!("Playlist   {}", clipped(&display.title, 54)),
                    &format!("Song       {}", clipped(&row.title, 54)),
                    &format!(
                        "Entry      {} of {}. Queue unchanged.",
                        index + 1,
                        page.rows.len()
                    ),
                ],
                (Remove, "Remove"),
            )
            .await?;
        if choice != Remove {
            return Ok((choice == Quit).then_some(Exit::Close));
        }
        let result = tokio::select! {
            biased;
            result=session.delete_entry(&entry)=>result,
            action=self.choose("YouTube Music",&["Removing one playlist entry...", "If interrupted, check YouTube before retrying."],&[(Cancel,"Stop"),QUIT])=>{
                if action? == Quit {return Ok(Some(Exit::Close));}
                Err(Error::Interrupted)
            }
        };
        app.notice = match result {
            Ok(()) => {
                page.rows.remove(index);
                if library.reconcile(app, page).is_some() {
                    format!("Removed from {} on YouTube", clipped(&display.title, 36))
                } else {
                    "Removed on YouTube. Refresh the playlist".into()
                }
            }
            Err(Error::Expired) => return Err(Error::Expired),
            Err(Error::Forbidden) => {
                "YouTube denied removal or entry is gone. Refresh the playlist".into()
            }
            Err(_) => "Removal unconfirmed. Check YouTube before retrying".into(),
        };
        Ok(None)
    }
}
