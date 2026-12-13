//! Own the open request and at most one continuation in the player loop.
//! Dropping a future cancels it. Only a complete list can reach disk.
use super::{
    Account, Error, Page, Read,
    preload::{Batch, Preload},
};
use crate::youtube::{
    api::Row,
    catalog::{
        Query,
        browse::{self, Card, Feed, Target},
    },
    library::Library,
};
use futures_util::future::LocalBoxFuture;
use std::collections::{HashMap, HashSet};
use vibes::app::{
    App,
    music::{CatalogQuery, MusicRequest},
};

pub(super) const FULL: &str = "Session library full. Close and sign in again";

pub(super) enum ResultPage {
    Sections(usize, Result<Feed, &'static str>),
    Folder(Target, String, Result<Vec<Card>, &'static str>),
    Catalog(CatalogQuery, Query, Result<Vec<Row>, &'static str>),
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
        let work: LocalBoxFuture<'static, ResultPage> = match request {
            MusicRequest::Sections { group, refresh } => {
                if !refresh
                    && !library.feeds.contains_key(&group)
                    && let Some(body) = library.cache.as_ref().and_then(|cache| cache.menu(group))
                    && let Ok(shelves) = browse::parse(body.as_bytes())
                    && !shelves.is_empty()
                {
                    library.feeds.insert(group, shelves);
                }
                if !refresh && let Some(shelves) = library.feeds.get(&group) {
                    app.show_sections(group, shelves.iter().map(|s| s.title.clone()).collect());
                    return Ok(());
                }
                Box::pin(async move { ResultPage::Sections(group, browse::sections(group).await) })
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
                Box::pin(async move {
                    let result = target.fetch().await;
                    ResultPage::Folder(target, title, result)
                })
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
    ) {
        app.layer = None;
        app.set_music_loading(Some(query.action.label()));
        self.open = Some(Opening {
            request,
            generation: app.nav.generation,
            selection: app.highlighted_playlist(),
            work: Box::pin(async move {
                let rows = query.fetch().await;
                ResultPage::Catalog(key, query, rows)
            }),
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
            return Ok(Some(open.work.as_mut().await));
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
        self.open = None;
        app.set_music_loading(None);
        match result {
            ResultPage::Sections(group, result) => match result {
                Ok(feed) if feed.shelves.is_empty() => {
                    app.notice = "No music sections available. Try again later".into()
                }
                Ok(Feed { shelves, body }) => {
                    if let Some(cache) = &mut library.cache {
                        cache.record_menu(group, body);
                    }
                    app.show_sections(group, shelves.iter().map(|s| s.title.clone()).collect());
                    library.feeds.insert(group, shelves);
                }
                Err(message) => app.notice = message.into(),
            },
            ResultPage::Folder(target, title, result) => match result {
                Ok(cards) if cards.is_empty() => {
                    app.notice = "No audio tracks available here".into()
                }
                Ok(cards) => {
                    if let Some(page) = library.store_browse(title, cards, Some(target)) {
                        app.show_music(page);
                    } else {
                        app.notice = FULL.into();
                    }
                }
                Err(message) => app.notice = message.into(),
            },
            ResultPage::Catalog(key, query, result) => match result {
                Ok(rows) if rows.is_empty() => {
                    app.notice = "No songs found. Try another search or selection".into()
                }
                Ok(rows) => {
                    if let Some(page) = library.store_catalog(key, rows, query.action, query.title)
                    {
                        app.show_music(page);
                    } else {
                        app.notice = FULL.into();
                    }
                }
                Err(message) => app.notice = message.into(),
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
            body: body.into(),
        };
        loading
            .complete(ResultPage::Sections(0, Ok(feed)), &mut app, &mut library)
            .unwrap();
        loading
            .browse(
                &mut app,
                MusicRequest::Sections {
                    group: 0,
                    refresh: false,
                },
                &mut library,
            )
            .unwrap();
        assert!(!loading.opening());
        loading
            .browse(
                &mut app,
                MusicRequest::Sections {
                    group: 0,
                    refresh: true,
                },
                &mut library,
            )
            .unwrap();
        assert!(loading.opening());
        loading
            .complete(
                ResultPage::Sections(0, Err("offline")),
                &mut app,
                &mut library,
            )
            .unwrap();
        loading
            .browse(
                &mut app,
                MusicRequest::Shelf { group: 0, index: 0 },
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
        assert!(library.cached_folder(&target).is_some());
        assert!(app.player.queue().is_empty());
        app.show_music(library.shelf(0, 0).unwrap());
        app.play_music(id);
        assert_eq!(app.player.queue().len(), 1);
    }
}
