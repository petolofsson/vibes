//! A bounded, account-local mapping between UI rows and validated API results.
//! Original API rows stay immutable. Display lists may include session-only additions.
use super::{
    api::{Page, Read, Row, Source},
    cache::Cache,
    catalog::browse::{BrowseSession, Card, Shelf, Target},
};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::{sync::Arc, time::Duration};
use tokio::time::Instant;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use vibes::{
    actions::Action,
    app::music::{CatalogQuery, MusicPage, MusicRow},
    provider::Item,
};

pub(super) const MAX_LISTS: usize = 256;
const SEARCH_TTL: Duration = Duration::from_secs(5 * 60);
pub(super) const MAX_TRACKS: usize = 30_000;
pub(super) const MAX_TEXT: usize = 16 * 1024 * 1024;
const _: () = assert!(MAX_TRACKS <= u16::MAX as usize);

pub(super) fn text_bytes(rows: &[Row]) -> usize {
    rows.iter()
        .map(|r| {
            2 * (r.title.len()
                + r.channel.as_ref().map_or(0, String::len)
                + r.artist.as_ref().map_or(0, String::len))
                + r.entry.as_ref().map_or(0, String::len)
                + r.etag.as_ref().map_or(0, String::len)
                + r.album.as_ref().map_or(0, String::len)
                + r.description.iter().map(String::len).sum::<usize>()
        })
        .sum()
}

#[derive(Clone)]
pub(super) enum BrowseSource {
    Shelf { group: usize, occurrence: usize },
    Folder(Target),
}

enum Origin {
    Account(Source),
    Catalog(CatalogQuery, Instant),
    Browse(BrowseSource),
    Continuation,
}

struct Stored {
    local_rows: usize,
    folders: HashMap<u16, Target>,
    origin: Origin,
    rows: Arc<Vec<Row>>,
}

#[derive(Default)]
pub(super) struct Library {
    pub cache: Option<Cache>,
    pub browse_session: Option<BrowseSession>,
    pub feeds: HashMap<usize, Vec<Shelf>>,
    lists: Vec<(Stored, Arc<MusicPage>)>,
    tracks: Vec<(usize, usize)>,
    song_keys: RandomState,
    text: usize,
}

impl Library {
    pub fn source(&self, key: usize) -> Option<&Source> {
        match &self.lists.get(key)?.0.origin {
            Origin::Account(source) => Some(source),
            Origin::Catalog(..) | Origin::Browse(..) | Origin::Continuation => None,
        }
    }

    pub fn display(&self, key: usize) -> Option<Arc<MusicPage>> {
        self.lists.get(key).map(|(_, view)| view.clone())
    }

    pub fn cached(&self, source: &Source) -> Option<Arc<MusicPage>> {
        self.lists
            .iter()
            .find(|(data, _)| matches!(&data.origin, Origin::Account(id) if id == source))
            .map(|(_, view)| view.clone())
    }

    pub fn track(&self, id: u16) -> Option<&Row> {
        let &(key, index) = self.tracks.get(usize::from(id.checked_sub(1)?))?;
        self.lists.get(key)?.0.rows.get(index)
    }

    pub fn entries(&self, key: usize, index: u16) -> Option<Read<'static>> {
        let playlist = self
            .lists
            .get(key)?
            .0
            .rows
            .get(usize::from(index))?
            .playlist
            .clone()?;
        Some(Read {
            source: Source::Entries(playlist),
            page: None,
        })
    }

    // Copy only display metadata. New session IDs refer to the original API rows
    // and stay ordered so MusicPage::row can keep using binary search.
    pub fn add(&mut self, key: usize, tracks: &[u16]) -> Option<(Arc<MusicPage>, usize)> {
        let target = self.display(key)?;
        target.collection?;
        let mut present = std::collections::HashSet::new();
        for row in &target.rows {
            if let Item::Track(id) = row.item
                && let Some(track) = &self.track(id)?.track
            {
                present.insert(track);
            }
        }
        let mut additions = Vec::new();
        let mut bytes = self.text;
        for &id in tracks {
            let track = self.track(id)?.track.as_ref()?;
            if !present.insert(track) {
                continue;
            }
            let &(source, offset) = self.tracks.get(usize::from(id.checked_sub(1)?))?;
            let row = display_row(&self.song_keys, self.track(id)?, Item::Track(id));
            bytes += row.title.len() + row.channel.as_ref().map_or(0, String::len);
            additions.push((source, offset, row));
        }
        let count = additions.len();
        if self.tracks.len() + count > MAX_TRACKS
            || target.rows.len() + count > vibes::playback::MAX_QUEUE
            || bytes > MAX_TEXT
        {
            return None;
        }
        drop(target);
        let (data, display) = self.lists.get_mut(key)?;
        if count > 0 {
            data.local_rows += count;
            let page = Arc::make_mut(display);
            for (source, offset, mut row) in additions {
                self.tracks.push((source, offset));
                row.item = Item::Track(self.tracks.len() as u16);
                if !page.positions.is_empty() {
                    page.positions.insert(row.item, page.rows.len());
                }
                page.rows.push(row);
            }
            self.text = bytes;
        }
        Some((display.clone(), count))
    }

    // Queue snapshots, history and likes have playable rows but no playlist
    // ownership or remote refresh capability.
    pub fn listening_page(&mut self, title: &str, rows: Vec<Row>) -> Option<Arc<MusicPage>> {
        if let Some((_, page)) = self.lists.iter().rev().find(|(stored, page)| {
            matches!(stored.origin, Origin::Continuation)
                && page.mix == Some(Action::Queue)
                && page.title == title
                && *stored.rows == rows
        }) {
            return Some(page.clone());
        }
        self.insert(
            Stored {
                local_rows: 0,
                folders: HashMap::new(),
                origin: Origin::Continuation,
                rows: Arc::new(rows),
            },
            None,
            Some(Action::Queue),
            title.to_owned(),
        )
    }

    pub fn store(&mut self, page: Page, collection: Option<usize>) -> Option<Arc<MusicPage>> {
        if page.next.is_some() || page.rows.len() > vibes::playback::MAX_QUEUE {
            return None;
        }
        if let Some(view) = self.cached(&page.source) {
            return Some(view);
        }
        let source = page.source;
        let rows = Arc::new(page.rows);
        let display = self.store_rows(source.clone(), rows.clone(), collection)?;
        if let Some(cache) = &mut self.cache {
            cache.record(&source, rows);
        }
        Some(display)
    }

    // A partial playlist is visible in this session only. Never let a
    // cancelled or failed continuation replace a complete disk snapshot.
    pub fn first_songs(&mut self, page: Page, collection: usize) -> Option<Arc<MusicPage>> {
        if page.next.is_none() {
            return self.store(page, Some(collection));
        }
        self.store_rows(page.source, Arc::new(page.rows), Some(collection))
    }

    pub fn more_songs(&mut self, key: usize, page: Page) -> Option<Arc<MusicPage>> {
        if self.source(key)? != &page.source {
            return None;
        }
        let (data, view) = self.lists.get_mut(key)?;
        let bytes = self.text + text_bytes(&page.rows);
        if view.collection.is_none()
            || view.rows.len() != data.rows.len()
            || bytes > MAX_TEXT
            || self.tracks.len() + page.rows.len() > MAX_TRACKS
            || view.rows.len() + page.rows.len() > vibes::playback::MAX_QUEUE
        {
            return None;
        }
        let rows = Arc::make_mut(&mut data.rows);
        let display = Arc::make_mut(view);
        for row in page.rows {
            self.tracks.push((key, rows.len()));
            display.rows.push(display_row(
                &self.song_keys,
                &row,
                Item::Track(self.tracks.len() as u16),
            ));
            rows.push(row);
        }
        self.text = bytes;
        if page.next.is_none()
            && let Some(cache) = &mut self.cache
        {
            cache.record(&page.source, data.rows.clone());
        }
        Some(view.clone())
    }

    pub fn restore(
        &mut self,
        source: &Source,
        collection: Option<usize>,
    ) -> Option<Arc<MusicPage>> {
        let rows = self.cache.as_ref()?.get(source)?;
        self.store_rows(source.clone(), rows, collection)
    }

    fn store_rows(
        &mut self,
        source: Source,
        rows: Arc<Vec<Row>>,
        collection: Option<usize>,
    ) -> Option<Arc<MusicPage>> {
        let title = match &source {
            Source::Playlists => "Your playlists".to_string(),
            Source::Entries(id) => {
                let parent = &self.lists.get(collection?)?.0;
                let playlist = parent
                    .rows
                    .iter()
                    .find(|r| r.playlist.as_ref() == Some(id))?;
                display_title(&playlist.title).to_owned()
            }
        };
        self.insert(
            Stored {
                local_rows: 0,
                folders: HashMap::new(),
                origin: Origin::Account(source),
                rows,
            },
            collection,
            None,
            title,
        )
    }

    // Keep old track numbers addressable even when YouTube removes an entry
    // that is still in the queue. Only a genuinely new occurrence needs an ID.
    pub fn reconcile(&mut self, app: &mut vibes::app::App, page: Page) -> Option<()> {
        if page.next.is_some() || page.rows.len() > vibes::playback::MAX_QUEUE {
            return None;
        }
        let source = page.source;
        let rows = Arc::new(page.rows);
        if let Some(view) = self.cached(&source) {
            let key = view.key?;
            let mut display = (*view).clone();
            let mut remap = Vec::new();
            if source == Source::Playlists {
                let old = &self.lists[key].0.rows;
                let text = self.text - text_bytes(old) + text_bytes(&rows);
                if text > MAX_TEXT {
                    return None;
                }
                let indices: HashMap<_, _> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (r.playlist.as_ref(), i as u16))
                    .collect();
                remap = old
                    .iter()
                    .map(|r| indices.get(&r.playlist.as_ref()).copied())
                    .collect();
                display.rows = rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| display_row(&self.song_keys, r, Item::Playlist(i as u16)))
                    .collect();
                self.lists[key].0.rows = rows.clone();
                self.text = text;
                for (list, page) in &mut self.lists {
                    if let Origin::Account(Source::Entries(id)) = &list.origin
                        && let Some(i) = indices.get(&Some(id))
                        && let title = display_title(&rows[usize::from(*i)].title)
                        && title != page.title
                        && self.text - page.title.len() + title.len() <= MAX_TEXT
                    {
                        self.text = self.text - page.title.len() + title.len();
                        Arc::make_mut(page).title = title.to_owned();
                        app.refresh_music(page, &[]);
                    }
                }
            } else {
                // The disk cache is optional. Only the displayed provider rows
                // identify current occurrences, since old tracks stay playable.
                let split = view.rows.len().checked_sub(self.lists[key].0.local_rows)?;
                let (remote, local) = view.rows.split_at(split);
                let mut previous = HashMap::new();
                for item in remote.iter().rev() {
                    let Item::Track(id) = item.item else {
                        return None;
                    };
                    let row = self.track(id)?;
                    previous
                        .entry((&row.entry, &row.track))
                        .or_insert_with(Vec::new)
                        .push(item.item);
                }
                let mut additions = vec![];
                let mut items = Vec::with_capacity(rows.len());
                for row in rows.iter() {
                    let item = if let Some(item) = previous
                        .get_mut(&(&row.entry, &row.track))
                        .and_then(Vec::pop)
                    {
                        item
                    } else {
                        additions.push(row.clone());
                        Item::Track(u16::try_from(self.tracks.len() + additions.len()).ok()?)
                    };
                    items.push(display_row(&self.song_keys, row, item));
                }
                // Session-only additions never reach the provider snapshot.
                if !local.is_empty() {
                    let present: std::collections::HashSet<_> =
                        items.iter().filter_map(|row| row.song_key).collect();
                    items.extend(
                        local
                            .iter()
                            .filter(|row| !row.song_key.is_some_and(|id| present.contains(&id)))
                            .cloned(),
                    );
                }
                let text = self.text + text_bytes(&additions);
                if items.len() > vibes::playback::MAX_QUEUE
                    || self.tracks.len() + additions.len() > MAX_TRACKS
                    || text > MAX_TEXT
                {
                    return None;
                }
                if !additions.is_empty() {
                    let raw = Arc::make_mut(&mut self.lists[key].0.rows);
                    self.tracks
                        .extend((raw.len()..raw.len() + additions.len()).map(|i| (key, i)));
                    raw.extend(additions);
                }
                self.text = text;
                self.lists[key].0.local_rows = items.len() - rows.len();
                display.positions = items
                    .iter()
                    .enumerate()
                    .map(|(i, row)| (row.item, i))
                    .collect();
                display.rows = items;
            }
            let display = Arc::new(display);
            self.lists[key].1 = display.clone();
            app.refresh_music(&display, &remap);
        }
        if let Some(cache) = &mut self.cache {
            cache.record(&source, rows);
        }
        Some(())
    }

    // The last successful manual mix owns its section until Refresh. A new
    // selection, automatic queue refill or failed fetch must not replace it.
    pub fn cached_catalog(&self, key: &CatalogQuery) -> Option<Arc<MusicPage>> {
        use CatalogQuery::*;
        self.lists.iter().rev().find_map(|(data, view)| {
            let Origin::Catalog(query, created) = &data.origin else {
                return None;
            };
            let hit = match (query, key) {
                (Search(a), Search(b)) => a == b && created.elapsed() < SEARCH_TTL,
                (Picks(_), Picks(_)) | (Radio(_), Radio(_)) | (Discovery, Discovery) => true,
                _ => false,
            };
            hit.then(|| view.clone())
        })
    }

    pub fn mix_query(&self, page: usize, seed: Option<u16>) -> Option<CatalogQuery> {
        use CatalogQuery::*;
        let Origin::Catalog(query, _) = &self.lists.get(page)?.0.origin else {
            return None;
        };
        match query {
            Picks(original) => Some(Picks(seed.or(*original))),
            Radio(original) => Some(Radio(seed.or(*original))),
            Discovery => Some(Discovery),
            Search(_) => None,
        }
    }

    pub fn radio(&mut self, rows: Vec<Row>) -> Option<Arc<MusicPage>> {
        self.insert(
            Stored {
                local_rows: 0,
                folders: HashMap::new(),
                origin: Origin::Continuation,
                rows: Arc::new(rows),
            },
            None,
            Some(Action::Radio),
            "Radio".into(),
        )
    }

    pub fn store_catalog(
        &mut self,
        key: CatalogQuery,
        cards: Vec<Card>,
        action: Action,
        title: String,
    ) -> Option<Arc<MusicPage>> {
        self.store_cards(title, cards, Origin::Catalog(key, Instant::now()), action)
    }

    pub fn shelf(&mut self, group: usize, index: usize) -> Option<Arc<MusicPage>> {
        let shelves = self.feeds.get(&group)?;
        let shelf = shelves.get(index)?;
        if let Some(page) = &shelf.page {
            return Some(page.clone());
        }
        let occurrence = shelves[..index]
            .iter()
            .filter(|s| s.title == shelf.title)
            .count();
        let source = BrowseSource::Shelf { group, occurrence };
        let page = self.store_browse(shelf.title.clone(), shelf.cards.clone(), source)?;
        let shelf = self.feeds.get_mut(&group)?.get_mut(index)?;
        shelf.cards = Vec::new();
        shelf.page = Some(page.clone());
        Some(page)
    }

    pub fn browse_source(&self, page: usize) -> Option<(String, BrowseSource)> {
        let (stored, view) = self.lists.get(page)?;
        let Origin::Browse(source) = &stored.origin else {
            return None;
        };
        Some((view.title.clone(), source.clone()))
    }

    pub fn folder(&self, page: usize, index: u16) -> Option<(String, Target)> {
        let data = &self.lists.get(page)?.0;
        Some((
            data.rows.get(usize::from(index))?.title.clone(),
            data.folders.get(&index)?.clone(),
        ))
    }

    pub fn cached_folder(&self, target: &Target) -> Option<Arc<MusicPage>> {
        self.lists.iter().rev().find_map(|(data, page)| {
            matches!(&data.origin, Origin::Browse(BrowseSource::Folder(key)) if target == key)
                .then(|| page.clone())
        })
    }

    pub fn store_browse(
        &mut self,
        title: String,
        cards: Vec<Card>,
        parent: BrowseSource,
    ) -> Option<Arc<MusicPage>> {
        self.store_cards(title, cards, Origin::Browse(parent), Action::Browse)
    }

    fn store_cards(
        &mut self,
        title: String,
        cards: Vec<Card>,
        origin: Origin,
        action: Action,
    ) -> Option<Arc<MusicPage>> {
        let mut folders = HashMap::new();
        let mut rows = Vec::new();
        for card in cards {
            rows.push(match card {
                Card::Song(row) => row,
                Card::Folder(title, target, detail) => {
                    let artist = detail.or_else(|| Some(target.label().into()));
                    folders.insert(u16::try_from(rows.len()).ok()?, target);
                    Row {
                        title,
                        artist,
                        ..Row::default()
                    }
                }
            });
        }
        self.insert(
            Stored {
                local_rows: 0,
                origin,
                folders,
                rows: Arc::new(rows),
            },
            None,
            Some(action),
            title,
        )
    }

    fn insert(
        &mut self,
        page: Stored,
        collection: Option<usize>,
        mix: Option<Action>,
        title: String,
    ) -> Option<Arc<MusicPage>> {
        let songs = !matches!(page.origin, Origin::Account(Source::Playlists));
        let key = self.lists.len();
        let key_bytes = match &page.origin {
            Origin::Catalog(CatalogQuery::Search(query), _) => query.len(),
            Origin::Browse(BrowseSource::Folder(target)) => target.key.len(),
            _ => 0,
        } + page.folders.values().map(|t| t.key.len()).sum::<usize>();
        let text = self.text + text_bytes(&page.rows) + title.len() + key_bytes;
        if key >= MAX_LISTS
            || page.rows.len() > vibes::playback::MAX_QUEUE
            || text > MAX_TEXT
            || (songs && self.tracks.len() + page.rows.len() > MAX_TRACKS)
        {
            return None;
        }
        let mut search_folders = std::collections::BTreeMap::new();
        if mix == Some(Action::MusicSearch) {
            for (&index, target) in &page.folders {
                search_folders.insert(index, target.category()?);
            }
        }
        let mut positions = std::collections::BTreeMap::new();
        let rows = page
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let display = display_row(
                    &self.song_keys,
                    row,
                    if page.folders.contains_key(&(index as u16)) {
                        Item::Folder(index as u16)
                    } else if songs {
                        self.tracks.push((key, index));
                        Item::Track(self.tracks.len() as u16)
                    } else {
                        Item::Playlist(index as u16)
                    },
                );
                if !page.folders.is_empty() {
                    positions.insert(display.item, index);
                }
                display
            })
            .collect();
        let display = Arc::new(MusicPage {
            search_folders,
            key: Some(key),
            positions,
            collection,
            mix,
            title,
            rows,
        });
        self.text = text;
        self.lists.push((page, display.clone()));
        Some(display)
    }
}

fn display_row(song_keys: &RandomState, row: &Row, item: Item) -> MusicRow {
    MusicRow {
        item,
        song_key: row.track.as_ref().map(|track| song_keys.hash_one(track)),
        title: display_title(&row.title).to_owned(),
        duration: row.duration,
        channel: row.artist.as_ref().or(row.channel.as_ref()).cloned(),
        available: row.track.is_some() || row.playlist.is_some() || matches!(item, Item::Folder(_)),
    }
}

pub(super) fn details(entry: &Row) -> Vec<String> {
    let mut lines = vec!["Title".into()];
    wrap(&mut lines, display_title(&entry.title));
    if let Some(artist) = &entry.artist {
        lines.extend([String::new(), "Artist".into()]);
        wrap(&mut lines, artist);
    } else {
        lines.extend([String::new(), "Channel".into()]);
        wrap(
            &mut lines,
            entry.channel.as_deref().unwrap_or("Unavailable"),
        );
    }
    if let Some(album) = &entry.album {
        lines.extend([String::new(), "Album".into()]);
        wrap(&mut lines, album);
    }
    if !entry.description.is_empty() {
        lines.extend([String::new(), "Description excerpt".into()]);
        for line in &entry.description {
            if lines.len() >= 17 {
                break;
            }
            wrap(&mut lines, line);
        }
    }
    lines.truncate(17);
    lines
}

fn wrap(lines: &mut Vec<String>, text: &str) {
    let mut line = String::from("  ");
    for word in text.split_whitespace() {
        if line.len() > 2 {
            if line.width() + 1 + word.width() > 66 {
                lines.push(line);
                line = String::from("  ");
            } else {
                line.push(' ');
            }
        }
        for part in word.graphemes(true) {
            if line.width() + part.width() > 66 {
                lines.push(line);
                line = String::from("  ");
            }
            line.push_str(part);
        }
    }
    lines.push(line);
}

fn display_title(title: &str) -> &str {
    match title.trim() {
        "" => "(untitled)",
        name => name,
    }
}

pub(super) fn clipped(title: &str, limit: usize) -> String {
    let title = display_title(title);
    if title.width() <= limit {
        return title.into();
    }
    let mut width = 0;
    for (index, part) in title.grapheme_indices(true) {
        width += part.width();
        if width + 3 > limit {
            return format!("{}...", &title[..index]);
        }
    }
    title.into()
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const LISTS: &[u8] = br#"{"items":[
        {"id":"PLprivate1","snippet":{"title":"Same name"}},
        {"id":"PLprivate2","snippet":{"title":"Same name"}}
    ]}"#;

    fn start() -> Library {
        let mut library = Library::default();
        let response = Read::default().parse(LISTS).unwrap();
        library.store(response, None).unwrap();
        library
    }

    #[tokio::test(start_paused = true)]
    async fn search_reuse_is_scoped_to_the_session_query_and_five_minute_window() {
        let mut library = start();
        let key = CatalogQuery::Search("First".into());
        let rows = library
            .entries(0, 0)
            .unwrap()
            .parse(br#"{"items":[{"snippet":{"title":"First"}}]}"#)
            .unwrap()
            .rows;
        let first = library
            .store_catalog(
                key.clone(),
                rows.into_iter().map(Card::Song).collect(),
                Action::MusicSearch,
                "Results".into(),
            )
            .unwrap();
        assert!(Library::default().cached_catalog(&key).is_none());
        assert!(library.mix_query(first.key.unwrap(), None).is_none());
        assert!(
            library
                .cached_catalog(&CatalogQuery::Search("Second".into()))
                .is_none()
        );
        assert!(
            library
                .cached_catalog(&CatalogQuery::Picks(Some(1)))
                .is_none()
        );
        tokio::time::advance(Duration::from_secs(299)).await;
        assert!(Arc::ptr_eq(&first, &library.cached_catalog(&key).unwrap()));
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(library.cached_catalog(&key).is_none());
        assert!(Arc::ptr_eq(
            &first,
            &library.display(first.key.unwrap()).unwrap()
        ));
        assert_eq!(library.track(1).unwrap().title, "First");
    }

    #[tokio::test(start_paused = true)]
    async fn manual_mixes_survive_selection_changes_time_and_automatic_radio() {
        use CatalogQuery::*;
        let mut library = start();
        let rows = library
            .entries(0, 0)
            .unwrap()
            .parse(br#"{"items":[{"snippet":{"title":"First"}}]}"#)
            .unwrap()
            .rows;
        let mixes = [
            (Picks(Some(1)), Picks(None), Action::Recommendations),
            (Radio(Some(1)), Radio(None), Action::Radio),
            (Discovery, Discovery, Action::Discovery),
        ];
        for (original, _, action) in &mixes {
            library
                .store_catalog(
                    original.clone(),
                    rows.iter().cloned().map(Card::Song).collect(),
                    *action,
                    action.label().into(),
                )
                .unwrap();
        }
        let automatic = library.radio(rows).unwrap();
        assert!(library.mix_query(automatic.key.unwrap(), None).is_none());
        tokio::time::advance(Duration::from_secs(1800)).await;
        for (original, revisit, action) in mixes {
            let page = library.cached_catalog(&revisit).unwrap();
            assert_eq!(page.mix, Some(action));
            let key = page.key.unwrap();
            assert_eq!(library.mix_query(key, None), Some(original));
            let expected = match action {
                Action::Recommendations => Picks(Some(2)),
                Action::Radio => Radio(Some(2)),
                _ => Discovery,
            };
            assert_eq!(library.mix_query(key, Some(2)), Some(expected));
            assert!(Library::default().cached_catalog(&revisit).is_none());
        }
        assert!(library.cached_catalog(&Picks(Some(2))).is_some());
        assert!(library.cached_catalog(&Radio(Some(2))).is_some());
    }

    #[test]
    fn session_additions_keep_details_and_deduplicate_across_lists() {
        let mut library = start();
        let first = library.entries(0, 0).unwrap().parse(br#"{"items":[
            {"snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}}
        ]}"#).unwrap();
        library.store(first, Some(0)).unwrap();
        let second = library
            .entries(0, 1)
            .unwrap()
            .parse(br#"{"items":[]}"#)
            .unwrap();
        let original = library.store(second, Some(0)).unwrap();
        let original_key = library.display(1).unwrap().rows[0].song_key;
        assert!(original_key.is_some());
        let (updated, count) = library.add(2, &[1, 1]).unwrap();
        assert_eq!(count, 1);
        assert!(original.rows.is_empty());
        assert_eq!(updated.rows[0].item, Item::Track(2));
        assert_eq!(updated.rows[0].song_key, original_key);
        assert_eq!(library.track(2).unwrap().title, "First");
        assert_eq!(library.add(2, &[1]).unwrap().1, 0);
        assert_eq!(library.add(1, &[2]).unwrap().1, 0);
        assert!(library.add(0, &[1]).is_none());
        assert!(library.add(2, &[0]).is_none());
        assert_eq!(library.display(2).unwrap().rows.len(), 1);
    }

    #[test]
    fn opening_duplicate_names_loads_only_the_selected_list() {
        let mut library = start();
        let second = library.lists[0].0.rows[1].playlist.clone().unwrap();
        let query = library.entries(0, 1).unwrap();
        assert!(query.source == Source::Entries(second));
        assert!(query.page.is_none());
        let entries = query
            .parse(
                br#"{"items":[
            {"id":"ignored","snippet":{"title":"Song\u001b]52;c;PRIVATE\u0007 one"}},
            {"snippet":{"title":"Song one"}}
        ]}"#,
            )
            .unwrap();
        let view = library.store(entries, Some(0)).unwrap();
        assert_eq!(view.rows[0].title, "Song one");
        assert_ne!(view.rows[0].item, view.rows[1].item);
        assert!(library.entries(view.key.unwrap(), 0).is_none());
    }

    #[test]
    fn uncommitted_reads_and_empty_lists_cannot_replace_the_parent() {
        let mut library = start();
        let parent = library.display(0).unwrap();
        let query = library.entries(0, 0).unwrap();
        assert!(query.clone().parse(b"{}").is_err());
        let empty = query.parse(br#"{"items":[]}"#).unwrap();
        let page = library.store(empty, Some(0)).unwrap();
        assert!(library.entries(page.key.unwrap(), 0).is_none());
        assert!(Arc::ptr_eq(&library.display(0).unwrap(), &parent));
        assert!(library.track(0).is_none() && library.track(1).is_none());
    }

    #[test]
    fn entries_use_video_owner_and_keep_incomplete_rows() {
        let mut library = start();
        let page = library
            .entries(0, 0)
            .unwrap()
            .parse(
                br#"{"items":[
            {"snippet":{"title":"Private video","channelTitle":"Playlist owner"}},
            {"snippet":{"title":"Morning - Radio edit","channelTitle":"Playlist owner",
                "videoOwnerChannelTitle":"Northwind\u001b[0m Records",
                "description":"Night Drive\r\n\u001b]52;c;HIDDEN\nPAYLOAD\u0007\tAlbum: Wind"}}]
        }"#,
            )
            .unwrap();
        let display = library.store(page, Some(0)).unwrap();
        assert!(display.rows[0].channel.is_none() && !display.rows[0].available);
        assert!(
            details(library.track(1).unwrap())
                .join("")
                .contains("Unavailable")
        );
        assert_eq!(
            display.rows[1].channel.as_deref(),
            Some("Northwind Records")
        );
        assert_eq!(
            details(library.track(2).unwrap()),
            [
                "Title",
                "  Morning - Radio edit",
                "",
                "Channel",
                "  Northwind Records",
                "",
                "Description excerpt",
                "  Night Drive",
                "  Album: Wind",
            ]
        );
    }

    #[test]
    fn details_are_bounded_with_wide_and_missing_fields() {
        let library = start();
        let body = serde_json::to_vec(&json!({"items":[
            {"snippet":{"title":"風と波🎹", "videoOwnerChannelTitle":"Foam"}},
            {"snippet":{"title":"Morning", "channelTitle":"Wrong source"}},
            {"snippet":{"title":"Silence", "videoOwnerChannelTitle":"  ", "description":" \n "}},
            {"snippet":{"title":"海".repeat(160), "videoOwnerChannelTitle":"波".repeat(160), "description":"潮".repeat(5000)}}
        ]})).unwrap();
        let page = library.entries(0, 0).unwrap().parse(&body).unwrap();
        assert!(page.rows[1].channel.is_none());
        assert!(page.rows[2].channel.is_none() && page.rows[2].description.is_empty());
        assert_eq!(page.rows[3].description[0].chars().count(), 160);
        let lines = details(&page.rows[3]);
        assert_eq!(lines.len(), 17);
        assert!(lines.last().unwrap().contains('潮'));
        assert!(lines.iter().all(|l| l.width() <= 66));
    }

    #[test]
    fn cache_is_bounded_and_repeated_pages_reuse_the_same_tracks() {
        let mut library = start();
        let query = library.entries(0, 1).unwrap();
        let data = br#"{"items":[{"snippet":{"title":"One","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}}]}"#;
        let view = library
            .store(query.clone().parse(data).unwrap(), Some(0))
            .unwrap();
        let Item::Track(id) = view.rows[0].item else {
            panic!()
        };
        library.tracks.resize(MAX_TRACKS, (0, 0));
        let other = library.entries(0, 0).unwrap().parse(data).unwrap();
        assert!(library.store(other, Some(0)).is_none());
        assert!(Arc::ptr_eq(
            &view,
            &library.store(query.parse(data).unwrap(), Some(0)).unwrap()
        ));
        assert!(
            library
                .track(id)
                .unwrap()
                .track
                .as_ref()
                .unwrap()
                .link()
                .ends_with("aZ03x-_9876")
        );
    }
}
