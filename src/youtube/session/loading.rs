//! Own the open request and at most one continuation in the player loop.
//! Dropping a future cancels it. Only a complete list can reach disk.
use super::{
    Account, Error, Page, PlaylistRead, Read,
    preload::{Batch, Preload},
};
use crate::youtube::{
    catalog::{
        Query,
        browse::{self, Card, Feed, Target},
    },
    library::{BrowseSource, Library},
};
use futures_util::future::LocalBoxFuture;
use std::collections::{HashMap, HashSet};
use vibes::app::{
    App,
    music::{CatalogQuery, MusicRequest},
};

const VERIFIED: &str = "Signed-in Browse · Music channel verified";

pub(super) const FULL: &str = "Session library full. Close and sign in again";

pub(super) enum ResultPage {
    Liked(Result<Vec<crate::youtube::api::Row>, &'static str>),
    Sections(usize, Result<Feed, &'static str>),
    Folder(Target, String, Result<Vec<Card>, &'static str>),
    Catalog(CatalogQuery, Query, Result<Vec<Card>, &'static str>),
    Playlist(Box<PlaylistRead>, Result<Page, Error>),
    First(usize, u16, Result<Page, Error>),
    More(usize, Result<Page, Error>),
}

struct Opening {
    request: MusicRequest,
    generation: u64,
    selection: Option<(usize, u16)>,
    work: LocalBoxFuture<'static, ResultPage>,
}

struct Tail {
    token: String,
    seen: HashSet<String>,
    paused: bool,
}

#[derive(Default)]
pub(super) struct Loading {
    pub preload: Preload,
    pub collection_updated: bool,
    open: Option<Opening>,
    tails: HashMap<usize, Tail>,
    active: Option<(usize, Batch)>,
    ended: Option<(usize, u64)>,
}

impl Loading {
    pub fn opening(&self) -> bool {
        self.open.is_some()
    }

    pub fn pending(&self, key: usize) -> bool {
        self.tails.contains_key(&key)
    }

    fn discard_tail(&mut self, key: usize) {
        self.tails.remove(&key);
        if self.active.as_ref().is_some_and(|(k, _)| *k == key) {
            self.active = None;
        }
        if self.ended.is_some_and(|(k, _)| k == key) {
            self.ended = None;
        }
    }

    // A confirmed save has a complete, newer list. Retire only reads for
    // that destination, including a first open started while saving.
    pub fn saved(&mut self, app: &mut App, library: &Library, source: &super::Source) {
        self.preload.invalidate();
        let Some(display) = library.cached(source) else {
            return;
        };
        if let Some(key) = display.key {
            self.discard_tail(key);
        }
        if let Some(MusicRequest::Entries { collection, index }) =
            self.open.as_ref().map(|open| &open.request)
            && library
                .entries(*collection, *index)
                .is_some_and(|q| &q.source == source)
        {
            if app.music_page().is_some_and(|p| !p.songs())
                && let Some(parent) = library.display(*collection)
            {
                app.show_music_parent(parent, *index);
            }
            self.open = None;
            app.set_music_loading(None);
            app.show_music(display);
        }
    }

    pub fn reopen(&mut self, key: usize) {
        if let Some(tail) = self.tails.get_mut(&key) {
            tail.paused = false;
        }
    }

    pub fn extending_queue(&self, app: &App) -> bool {
        app.automatic_music_key().is_some_and(|k| self.pending(k))
    }

    pub fn ended(&mut self, app: &App) {
        let intent = app.player.intent();
        if intent.stopped
            && let Some(key) = app.automatic_music_key()
            && self.pending(key)
        {
            self.ended = Some((key, intent.generation));
        }
    }

    pub fn duplicate(&mut self, app: &mut App, request: &MusicRequest) -> bool {
        if let Some(open) = &self.open
            && open.request == *request
            && open.generation == app.nav.generation
        {
            return true;
        }
        self.open = None;
        app.set_music_loading(None);
        false
    }

    pub fn browse(
        &mut self,
        app: &mut App,
        request: MusicRequest,
        library: &mut Library,
    ) -> Result<(), Error> {
        let sections = |group| -> LocalBoxFuture<'static, ResultPage> {
            let account = library.browse_session.clone();
            Box::pin(async move {
                ResultPage::Sections(group, browse::sections(group, account.as_ref()).await)
            })
        };
        let folder = |title, target: Target| -> LocalBoxFuture<'static, ResultPage> {
            let account = library.browse_session.clone();
            Box::pin(async move {
                let result = target.fetch(account.as_ref()).await;
                ResultPage::Folder(target, title, result)
            })
        };
        let work = match request {
            MusicRequest::LikedSongs => {
                let Some(account) = library.browse_session.clone() else {
                    app.notice = "Liked Songs requires signed-in Browse".into();
                    return Ok(());
                };
                Box::pin(async move {
                    ResultPage::Liked(crate::youtube::catalog::liked(&account).await)
                }) as LocalBoxFuture<'static, ResultPage>
            }
            MusicRequest::Sections { group } => {
                if library.browse_session.is_none()
                    && !library.feeds.contains_key(&group)
                    && let Some(body) = library.cache.as_ref().and_then(|cache| cache.menu(group))
                    && let Ok(shelves) = browse::parse(body.as_bytes())
                    && !shelves.is_empty()
                {
                    library.feeds.insert(group, shelves);
                }
                if let Some(shelves) = library.feeds.get(&group) {
                    app.show_sections(group, shelves.iter().map(|s| s.title.clone()).collect());
                    return Ok(());
                }
                sections(group)
            }
            MusicRequest::Shelf { group, index } => {
                if let Some(page) = library.shelf(group, index) {
                    app.show_music(page);
                } else {
                    app.notice = FULL.into();
                }
                return Ok(());
            }
            MusicRequest::Folder { page, index } => {
                let (title, target) = library.folder(page, index).ok_or(Error::Response)?;
                if let Some(page) = library.cached_folder(&target) {
                    app.show_music(page);
                    return Ok(());
                }
                folder(title, target)
            }
            MusicRequest::RefreshBrowse { page } => {
                let (title, source) = library.browse_source(page).ok_or(Error::Response)?;
                match source {
                    BrowseSource::Folder(target) => folder(title, target),
                    BrowseSource::Shelf { group, .. } => sections(group),
                }
            }
            _ => return Err(Error::Response),
        };
        app.set_music_loading(Some("YouTube Music"));
        self.open = Some(Opening {
            request,
            generation: app.nav.generation,
            selection: app.highlighted_playlist(),
            work,
        });
        Ok(())
    }

    pub fn catalog(
        &mut self,
        app: &mut App,
        request: MusicRequest,
        key: CatalogQuery,
        query: Query,
        account: Option<browse::BrowseSession>,
    ) {
        app.layer = None;
        app.set_music_loading(Some(query.action.label()));
        self.open = Some(Opening {
            request,
            generation: app.nav.generation,
            selection: app.highlighted_playlist(),
            work: Box::pin(async move {
                let rows = query.catalog(account.as_ref()).await;
                ResultPage::Catalog(key, query, rows)
            }),
        });
    }

    pub fn refresh_playlist(
        &mut self,
        app: &mut App,
        key: usize,
        source: super::Source,
        account: &mut impl Account,
    ) {
        let list = Box::new(PlaylistRead::new(source));
        let read = account.read(list.query());
        app.set_music_loading(Some("playlist"));
        self.open = Some(Opening {
            request: MusicRequest::RefreshPlaylist { page: key },
            generation: app.nav.generation,
            selection: app.highlighted_playlist(),
            work: Box::pin(async move { ResultPage::Playlist(list, read.await) }),
        });
    }

    pub fn entries(&mut self, app: &mut App, collection: usize, index: u16, batch: Batch) {
        app.layer = None;
        app.set_music_loading(Some("playlist"));
        self.open = Some(Opening {
            request: MusicRequest::Entries { collection, index },
            generation: app.nav.generation,
            selection: app.highlighted_playlist(),
            work: Box::pin(async move { ResultPage::First(collection, index, batch.await) }),
        });
    }

    pub fn sync(&mut self, app: &mut App, library: &Library, account: &mut impl Account) {
        let visible = app.music_page().and_then(|page| page.key);
        app.set_music_tail(visible.and_then(|key| self.tails.get(&key)).map(|tail| {
            if tail.paused {
                "Incomplete"
            } else {
                "Loading..."
            }
        }));
        if let Some(open) = &self.open {
            if app.music_loading().is_some()
                && app.layer.is_none()
                && open.generation == app.nav.generation
                && open.selection == app.highlighted_playlist()
                && app.browse_request_current(&open.request)
            {
                return;
            }
            self.open = None;
            app.set_music_loading(None);
        }
        let intent = app.player.intent();
        let playing = app
            .automatic_music_key()
            .filter(|key| !intent.stopped || self.ended == Some((*key, intent.generation)));
        // Finish a useful in-flight read before changing priority. Switching
        // windows should not spend quota twice on the same continuation.
        if let Some((key, _)) = &self.active
            && [playing, visible].contains(&Some(*key))
            && self.tails.get(key).is_some_and(|tail| !tail.paused)
        {
            return;
        }
        // Prioritise a nearly empty queue, then the list the user is browsing.
        let urgent = playing.filter(|_| {
            app.player
                .queue()
                .len()
                .saturating_sub(app.player.current())
                <= 3
        });
        let target = [urgent, visible, playing]
            .into_iter()
            .flatten()
            .find(|key| self.tails.get(key).is_some_and(|tail| !tail.paused));
        self.active = target.and_then(|key| {
            let source = library.source(key)?.clone();
            let page = Some(self.tails.get(&key)?.token.as_str());
            let read: Batch = Box::pin(account.read(Read { source, page }));
            Some((key, read))
        });
    }

    pub async fn next(&mut self, account: &mut impl Account) -> Result<Option<ResultPage>, Error> {
        if let Some(open) = &mut self.open {
            let result = open.work.as_mut().await;
            let (mut list, batch) = match result {
                ResultPage::Playlist(list, Ok(batch)) if batch.next.is_some() => (list, batch),
                other => return Ok(Some(other)),
            };
            if list.push(batch).is_err() {
                return Ok(Some(ResultPage::Playlist(list, Err(Error::Response))));
            }

            let read = account.read(list.query());
            open.work = Box::pin(async move { ResultPage::Playlist(list, read.await) });
            return Ok(None);
        }
        tokio::select! {
            result = async {
                if let Some((key, read)) = &mut self.active {
                    return ResultPage::More(*key, read.await);
                }
                std::future::pending().await
            } => Ok(Some(result)),
            result = self.preload.advance(account) => result.map(|()| None),
        }
    }

    fn failure(&mut self, app: &mut App, error: Error) -> Result<(), Error> {
        error.warn();
        if matches!(error, Error::Forbidden | Error::Busy) {
            self.ended = None;
            self.preload.stop();
            for tail in self.tails.values_mut() {
                tail.paused = true;
            }
        }
        app.notice = match error {
            Error::Network => "Connection failed. Reopen playlist to retry",
            Error::Response => "Incomplete response. Reopen playlist to retry",
            Error::Forbidden => "Unavailable. Check your channel, API access and quota",
            Error::Busy => "YouTube is busy or rate limited. Try again later",
            other => return Err(other),
        }
        .into();
        Ok(())
    }

    pub fn complete(
        &mut self,
        result: ResultPage,
        app: &mut App,
        library: &mut Library,
    ) -> Result<(), Error> {
        let refresh = match self.open.take().map(|open| open.request) {
            Some(MusicRequest::RefreshBrowse { page }) => Some(page),
            _ => None,
        };
        app.set_music_loading(None);
        match result {
            ResultPage::Liked(Ok(rows)) if rows.is_empty() => {
                app.notice = "No playable liked songs found".into()
            }
            ResultPage::Liked(Ok(rows)) => {
                if let Some(page) = library.listening_page("Liked Songs  /  YouTube Music", rows) {
                    app.show_music(page);
                    app.notice = "Liked Songs   /   Up to 100 songs".into();
                } else {
                    app.notice = FULL.into();
                }
            }
            ResultPage::Liked(Err(reason)) => app.notice = reason.into(),
            ResultPage::Playlist(_, Err(error)) => {
                let retry = matches!(error, Error::Network | Error::Response);
                self.failure(app, error)?;
                if retry {
                    app.notice = "Refresh failed. Kept previous playlist".into();
                }
            }
            ResultPage::Playlist(mut list, Ok(batch)) => {
                if let Err(message) = list.push(batch) {
                    app.notice = message.into();
                    return Ok(());
                }
                let page = list.page;
                let key = app
                    .music_page()
                    .and_then(|p| p.key)
                    .ok_or(Error::Response)?;
                if library.source(key) != Some(&page.source) {
                    return Err(Error::Response);
                }
                let root = page.source == super::Source::Playlists;
                if library.reconcile(app, page).is_some() {
                    if root {
                        self.collection_updated = true;
                        self.preload.invalidate();
                    }
                    self.discard_tail(key);
                    app.notice = if root {
                        "Playlists synchronized"
                    } else {
                        "Playlist refreshed"
                    }
                    .into();
                } else {
                    app.notice = FULL.into();
                }
            }
            ResultPage::Sections(group, result) => match result {
                Ok(feed) if feed.shelves.is_empty() => {
                    app.notice = "No music sections available. Try again later".into()
                }
                Ok(Feed {
                    mut shelves,
                    public_body,
                }) => {
                    let fresh = if let Some(page) = refresh {
                        let (title, source) = library.browse_source(page).ok_or(Error::Response)?;
                        let BrowseSource::Shelf { occurrence, .. } = source else {
                            return Err(Error::Response);
                        };
                        // The provider can reorder sections and repeat titles.
                        let Some((index, shelf)) = shelves
                            .iter_mut()
                            .enumerate()
                            .filter(|(_, shelf)| shelf.title == title)
                            .nth(occurrence)
                        else {
                            app.notice = "Section missing from update. Kept previous list".into();
                            return Ok(());
                        };
                        let Some(page) =
                            library.store_browse(title, std::mem::take(&mut shelf.cards), source)
                        else {
                            app.notice = FULL.into();
                            return Ok(());
                        };
                        shelf.page = Some(page.clone());
                        Some((index, page))
                    } else {
                        None
                    };
                    if let Some(body) = public_body {
                        if let Some(cache) = &mut library.cache {
                            cache.record_menu(group, body);
                        }
                    } else {
                        app.notice = VERIFIED.into();
                    }
                    let titles = shelves.iter().map(|s| s.title.clone()).collect();
                    if let Some((index, page)) = fresh {
                        app.refresh_sections(group, titles, index);
                        app.replace_music(page);
                    } else {
                        app.show_sections(group, titles);
                    }
                    library.feeds.insert(group, shelves);
                }
                Err(message) => {
                    crate::diagnostics::log::warn("browse", "sections_failed");
                    app.notice = message.into();
                }
            },
            ResultPage::Folder(target, title, result) => match result {
                Ok(cards) if cards.is_empty() => {
                    app.notice = "No audio tracks available here".into()
                }
                Ok(cards) => {
                    let personal = target.is_personal();
                    if let Some(page) =
                        library.store_browse(title, cards, BrowseSource::Folder(target))
                    {
                        if refresh.is_some() {
                            app.replace_music(page);
                        } else {
                            app.show_music(page);
                        }
                        if personal {
                            app.notice = VERIFIED.into();
                        }
                    } else {
                        app.notice = FULL.into();
                    }
                }
                Err(message) => {
                    crate::diagnostics::log::warn("browse", "collection_failed");
                    app.notice = message.into();
                }
            },
            ResultPage::Catalog(key, query, result) => match result {
                Ok(rows) if rows.is_empty() => {
                    app.notice = if matches!(key, CatalogQuery::Search(_)) {
                        "No music found. Try another search"
                    } else {
                        "No songs found. Try another search or selection"
                    }
                    .into()
                }
                Ok(rows) => {
                    if let Some(page) = library.store_catalog(key, rows, query.action, query.title)
                    {
                        app.show_music(page);
                        if library.browse_session.is_some() {
                            app.notice = VERIFIED.into();
                        }
                    } else {
                        app.notice = FULL.into();
                    }
                }
                Err(message) => {
                    crate::diagnostics::log::warn("browse", "catalog_failed");
                    app.notice = message.into();
                }
            },
            ResultPage::First(collection, index, result) => {
                let page = match result {
                    Ok(page) => page,
                    Err(error) => return self.failure(app, error),
                };
                let next = page.next.clone();
                let Some(display) = library.first_songs(page, collection) else {
                    app.notice = FULL.into();
                    return Ok(());
                };
                if let Some(token) = next {
                    let key = display.key.ok_or(Error::Response)?;
                    self.tails.insert(
                        key,
                        Tail {
                            seen: HashSet::from([token.clone()]),
                            token,
                            paused: false,
                        },
                    );
                }
                if app.music_page().is_some_and(|p| !p.songs()) {
                    app.show_music_parent(
                        library.display(collection).ok_or(Error::Response)?,
                        index,
                    );
                }
                app.show_music(display);
            }
            ResultPage::More(key, result) => {
                self.active = None;
                let waiting = self.ended.filter(|(source, _)| *source == key);
                if waiting.is_some() {
                    self.ended = None;
                }
                let tail = self.tails.get_mut(&key).ok_or(Error::Response)?;
                tail.paused = true;
                let page = match result {
                    Ok(page) => page,
                    Err(error) => return self.failure(app, error),
                };
                let next = page.next.clone();
                if let Some(token) = &next
                    && (tail.seen.len() >= 256 || tail.seen.contains(token))
                {
                    return self.failure(app, Error::Response);
                }
                let Some(display) = library.more_songs(key, page) else {
                    app.notice = FULL.into();
                    return Ok(());
                };
                if let Some(token) = next {
                    tail.seen.insert(token.clone());
                    tail.token = token;
                    tail.paused = false;
                } else {
                    self.tails.remove(&key);
                }
                let intent = app.player.intent();
                let resume = intent.stopped && waiting == Some((key, intent.generation));
                app.extend_music(&display, resume);
                if resume && app.player.intent().stopped && self.pending(key) {
                    // This batch may consist entirely of unavailable songs.
                    self.ended = waiting;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibes::provider::Item;

    #[test]
    fn search_caches_mixed_cards_with_session_scoped_folder_targets() {
        use vibes::navigation::SearchTab;
        let mut app = App::music(Default::default(), true);
        let mut library = Library::default();
        let body = br#"[{"title":"Band","folder":"artist","key":"UC0123456789012345678901"},
            {"title":"First","id":"aZ03x-_9876","artist":"Example","album":"New"},
            {"title":"New","folder":"album","key":"MPRE1234","detail":"Band 2026"},
            {"title":"Mix","folder":"playlist","key":"PL0123456789"}]"#;
        let search = CatalogQuery::Search("Band".into());
        let query = Query::new(&search, &library).unwrap();
        let result = ResultPage::Catalog(search.clone(), query, browse::search(body, true));
        Loading::default()
            .complete(result, &mut app, &mut library)
            .unwrap();
        let page = library.cached_catalog(&search).unwrap();
        assert_eq!(app.music_page(), Some(page.as_ref()));
        let key = page.key.unwrap();
        assert_eq!(page.search_folders[&0], SearchTab::Artists);
        assert_eq!(page.search_folders[&2], SearchTab::Albums);
        assert_eq!(page.search_folders[&3], SearchTab::Playlists);
        assert_eq!(
            page.row(Item::Folder(2)).unwrap().channel.as_deref(),
            Some("Band 2026")
        );
        assert!(library.folder(key, 3).unwrap().1.is_personal());
        assert!(library.folder(key, 1).is_none());
        assert_eq!(library.track(1).unwrap().title, "First");
        assert!(library.track(2).is_none());
        assert!(app.player.queue().is_empty());
        assert!(
            browse::search(br#"[{"title":"Mood","folder":"mood","key":"mood"}]"#, false).is_err()
        );
    }

    #[test]
    fn browse_mixed_shelf_opens_folders_without_playing_and_retains_good_results() {
        let mut app = App::music(Default::default(), true);
        app.resize(120, 35);
        app.set_browse_groups(&browse::GROUPS);
        let mut library = Library::default();
        let mut loading = Loading::default();
        let body = r#"[{"title":"Today","cards":[{"title":"New","folder":"album","key":"MPRE1234"},
            {"title":"First","id":"aZ03x-_9876","artist":"Example","album":"New"}]}]"#;
        let feed = Feed {
            shelves: browse::parse(body.as_bytes()).unwrap(),
            public_body: Some(body.into()),
        };
        loading
            .complete(ResultPage::Sections(0, Ok(feed)), &mut app, &mut library)
            .unwrap();
        loading
            .browse(&mut app, MusicRequest::Sections { group: 0 }, &mut library)
            .unwrap();
        assert!(!loading.opening());
        loading
            .browse(
                &mut app,
                MusicRequest::Shelf { group: 0, index: 0 },
                &mut library,
            )
            .unwrap();
        let page = app.music_page().unwrap().key.unwrap();
        loading
            .browse(&mut app, MusicRequest::RefreshBrowse { page }, &mut library)
            .unwrap();
        assert!(loading.opening());
        loading
            .complete(
                ResultPage::Sections(0, Err("offline")),
                &mut app,
                &mut library,
            )
            .unwrap();
        let page = app.music_page().unwrap();
        assert_eq!(page.title, "Today");
        let key = page.key.unwrap();
        let request = MusicRequest::Folder {
            page: key,
            index: 0,
        };
        assert_eq!(app.view().selected(), Some(Item::Folder(0)));
        assert!(app.browse_request_current(&request));
        let Item::Track(id) = page.rows[1].item else {
            panic!("expected a song")
        };
        let (title, target) = library.folder(key, 0).unwrap();
        let mut shelves = browse::parse(body.as_bytes()).unwrap();
        let card = shelves[0].cards.pop().unwrap();
        loading
            .complete(
                ResultPage::Folder(target.clone(), title, Ok(vec![card])),
                &mut app,
                &mut library,
            )
            .unwrap();
        assert!(!app.browse_request_current(&request));
        let page = library.cached_folder(&target).unwrap().key.unwrap();
        let depth = app.nav.parents.len();
        loading
            .browse(&mut app, MusicRequest::RefreshBrowse { page }, &mut library)
            .unwrap();
        assert!(loading.opening());
        let updated = browse::parse(body.replace("First", "Second").as_bytes()).unwrap()[0]
            .cards
            .pop()
            .unwrap();
        loading
            .complete(
                ResultPage::Folder(target.clone(), "New".into(), Ok(vec![updated])),
                &mut app,
                &mut library,
            )
            .unwrap();
        assert_eq!(app.nav.parents.len(), depth);
        assert_eq!(app.music_page().unwrap().rows[0].title, "Second");
        assert_eq!(
            library.cached_folder(&target).unwrap().key,
            app.music_page().unwrap().key
        );
        assert!(app.player.queue().is_empty());
        app.show_music(library.shelf(0, 0).unwrap());
        app.play_music(id);
        assert_eq!(app.player.queue().len(), 1);
    }

    #[test]
    fn liked_songs_require_signed_in_browse_and_keep_playback_on_failure() {
        let mut app = App::music(Default::default(), true);
        let mut library = Library::default();
        let mut loading = Loading::default();
        loading
            .browse(&mut app, MusicRequest::LikedSongs, &mut library)
            .unwrap();
        assert!(!loading.opening());
        assert!(app.notice.contains("signed-in Browse"));
        let row = crate::youtube::api::Row {
            title: "Test song".into(),
            track: crate::youtube::external::TrackId::parse("aZ03x-_9876".into()),
            ..Default::default()
        };
        let page = || ResultPage::Liked(Ok(vec![row.clone()]));
        loading.complete(page(), &mut app, &mut library).unwrap();
        let list = app.music_page().unwrap();
        let key = list.key;
        let Item::Track(id) = list.rows[0].item else {
            panic!("expected song")
        };
        app.play_music(id);
        let playing = app.player.intent();
        loading
            .complete(ResultPage::Liked(Err("offline")), &mut app, &mut library)
            .unwrap();
        assert_eq!(app.music_page().unwrap().key, key);
        assert_eq!(app.notice, "offline");
        loading.complete(page(), &mut app, &mut library).unwrap();
        assert_eq!(app.music_page().unwrap().key, key);
        assert!(app.player.intent() == playing);
    }

    #[test]
    fn refresh_follows_the_open_section_across_reordering_and_keeps_playback() {
        let mut app = App::music(Default::default(), true);
        app.resize(120, 35);
        app.set_browse_groups(&browse::GROUPS);
        let mut library = Library::default();
        let mut loading = Loading::default();
        let feed = |sections: &[(&str, &str)]| {
            let body = sections
                .iter()
                .map(|(name, song)| {
                    serde_json::json!({
                        "title": name, "cards": [{"title": song, "id": "aZ03x-_9876", "artist": "Artist", "album": "Album"}]
                    })
                })
                .collect::<Vec<_>>();
            ResultPage::Sections(
                0,
                Feed::from_response(serde_json::to_vec(&body).unwrap(), false),
            )
        };
        loading
            .complete(
                feed(&[("Today", "First"), ("Today", "Second")]),
                &mut app,
                &mut library,
            )
            .unwrap();
        loading
            .browse(
                &mut app,
                MusicRequest::Shelf { group: 0, index: 1 },
                &mut library,
            )
            .unwrap();
        let page = app.music_page().unwrap().key.unwrap();
        let Item::Track(id) = app.music_page().unwrap().rows[0].item else {
            panic!("song")
        };
        app.play_music(id);
        let playing = app.player.intent();
        let depth = app.nav.parents.len();
        let refresh = MusicRequest::RefreshBrowse { page };
        loading
            .browse(&mut app, refresh.clone(), &mut library)
            .unwrap();
        loading
            .complete(feed(&[("Today", "First")]), &mut app, &mut library)
            .unwrap();
        assert_eq!(app.music_page().unwrap().key, Some(page));
        assert_eq!(library.shelf(0, 1).unwrap().key, Some(page));
        assert!(app.notice.contains("Kept previous list"));
        loading.browse(&mut app, refresh, &mut library).unwrap();
        loading
            .complete(
                feed(&[("New", "Other"), ("Today", "First"), ("Today", "Updated")]),
                &mut app,
                &mut library,
            )
            .unwrap();
        let fresh = app.music_page().unwrap();
        assert_eq!(fresh.rows[0].title, "Updated");
        assert_eq!(library.shelf(0, 2).unwrap().key, fresh.key);
        assert_eq!(app.nav.parents.len(), depth);
        assert_eq!(app.player.intent(), playing);
    }
}
