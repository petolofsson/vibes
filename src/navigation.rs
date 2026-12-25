use crate::provider::{self, Item, NIGHT, PAGE, PLAYLISTS};
use std::{borrow::Cow, collections::BTreeSet, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchTab {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl SearchTab {
    pub(crate) const TABS: [Self; 5] = [
        Self::All,
        Self::Songs,
        Self::Albums,
        Self::Artists,
        Self::Playlists,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Songs => "Songs",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Playlists => "Playlists",
        }
    }
}

pub type Names = std::sync::Arc<[String]>;
pub const LOCAL_START: u16 = 1001;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Music(Arc<crate::app::music::MusicPage>),
    Local(Names),
    Shelf(Names, Option<u16>),
    Mix {
        seed: u16,
        station: bool,
        discovery: bool,
        rows: std::sync::Arc<[Item]>,
        local: Option<Names>,
    },
    Home,
    Library,
    Playlists,
    Search(String),
    Collection(Item),
}

impl Route {
    pub fn names(&self) -> Option<&Names> {
        match self {
            Self::Local(names) | Self::Shelf(names, _) => Some(names),
            Self::Mix { local, .. } => local.as_ref(),
            _ => None,
        }
    }
    pub fn title(&self) -> String {
        match self {
            Self::Music(page) => page.title.clone(),
            Self::Local(_) => "Local files".into(),
            Self::Shelf(_, None) => "Session playlists".into(),
            Self::Shelf(_, Some(id)) => Item::Playlist(*id).title().into_owned(),
            Self::Mix {
                station, discovery, ..
            } => if *discovery {
                "Discovery"
            } else if *station {
                "Track radio"
            } else {
                "Top Picks"
            }
            .into(),
            Self::Home => "Home".into(),
            Self::Library => "Library".into(),
            Self::Playlists => "Playlists".into(),
            Self::Search(_) => "Search".into(),
            Self::Collection(item) => item.title().into_owned(),
        }
    }
    fn items(&self) -> Vec<Item> {
        match self {
            Self::Music(page) => page.rows.iter().map(|row| row.item).collect(),
            Self::Mix { rows, .. } => rows.to_vec(),
            Self::Shelf(_, None) => (0..3).map(Item::Playlist).collect(),
            Self::Shelf(_, Some(_)) => vec![],
            Self::Local(names) => (0..names.len() as u16)
                .map(|i| Item::Track(LOCAL_START + i))
                .collect(),
            Self::Home => vec![
                Item::Album(NIGHT),
                Item::Artist(0),
                Item::Playlist(0),
                Item::Playlist(1),
                Item::Playlist(2),
                Item::Album(1),
                Item::Album(2),
            ],
            Self::Library => [Item::Album(NIGHT)]
                .into_iter()
                .chain((101..=107).map(Item::Track))
                .chain((0..5).map(Item::Artist))
                .chain((1..=24).map(Item::Track))
                .collect(),
            Self::Playlists => (0..3).map(Item::Playlist).collect(),
            Self::Search(q) => provider::search(q),
            Self::Collection(Item::Artist(id)) => provider::albums()
                .filter(|i| i.artist() == Some(*id))
                .collect(),
            Self::Collection(Item::Playlist(id)) => provider::playlist(*id),
            Self::Collection(Item::Album(id)) => provider::album_tracks(*id),
            Self::Collection(_) => vec![],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortBy {
    #[default]
    Title,
    Artist,
    Album,
    Duration,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tags {
    pub artist: String,
    pub album: String,
    pub duration: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub tags: Arc<[Tags]>,
    pub sort_by: SortBy,
    titles: Option<Arc<std::collections::BTreeMap<u16, String>>>,
    pub(crate) route: Route,
    // Catalog results are immutable for this route, including while paged or suspended.
    catalog: Arc<[Item]>,
    pub search_tab: SearchTab,
    pub(crate) search_counts: [usize; 5],
    search_positions: [Option<(Item, usize)>; 5],
    pub filter: String,
    pub sorted: bool,
    pub loaded: usize,
    pub total: usize,
    pub rows: Vec<Item>,
    pub cursor: usize,
    pub top: usize,
    pub marks: BTreeSet<u16>,
    pub range: Option<usize>,
    pub(crate) matching_only: bool,
    additions: Vec<Item>,
    before_filter: Option<(Item, usize)>,
    before_filter_tab: SearchTab,
}

impl View {
    pub fn new(route: Route) -> Self {
        let items = route.items();
        let loaded = if matches!(route, Route::Music(_)) {
            items.len()
        } else {
            PAGE
        };
        let mut v = Self {
            catalog: items.into(),
            titles: None,
            tags: Arc::default(),
            sort_by: SortBy::Title,
            route,
            search_tab: SearchTab::All,
            search_counts: [0; 5],
            search_positions: [None; 5],
            filter: String::new(),
            sorted: false,
            loaded,
            total: 0,
            rows: vec![],
            cursor: 0,
            top: 0,
            marks: BTreeSet::new(),
            matching_only: false,
            range: None,
            additions: vec![],
            before_filter: None,
            before_filter_tab: SearchTab::All,
        };
        v.rebuild(None);
        v
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    pub(crate) fn sync_library(&mut self, lib: &crate::library::Library) {
        let anchor = self.anchor();
        if let Route::Shelf(_, list) = self.route {
            let titles = lib.titles();
            let items: Vec<_> = match list {
                None => titles.keys().copied().map(Item::Playlist).collect(),
                Some(id) => lib.songs(id).into_iter().map(Item::Track).collect(),
            };
            if self.catalog.as_ref() == items && self.titles.as_deref() == Some(&titles) {
                return;
            }
            self.catalog = items.into();
            self.titles = Some(Arc::new(titles));
            self.marks
                .retain(|id| self.catalog.contains(&Item::Track(*id)));
        } else if !matches!(self.route, Route::Local(_)) || self.loaded == self.catalog.len() {
            return;
        }
        self.loaded = self.catalog.len();
        self.rebuild(anchor);
    }
    pub fn heading(&self) -> String {
        match (&self.route, &self.titles) {
            (Route::Shelf(_, None), Some(_)) => "Local library".into(),
            (Route::Shelf(_, Some(id)), Some(names)) => names.get(id).cloned().unwrap_or_default(),
            _ => self.route.title(),
        }
    }
    pub fn set_tags(&mut self, entries: Arc<[Tags]>) {
        self.tags = entries;
        if self.sorted || !self.filter.is_empty() {
            self.rebuild(self.anchor());
        }
    }
    pub fn tag(&self, item: Item) -> Option<&Tags> {
        let Item::Track(id) = item else { return None };
        self.tags.get(usize::from(id.checked_sub(LOCAL_START)?))
    }
    pub fn title_of(&self, item: Item) -> Cow<'_, str> {
        if let Item::Playlist(id) = item
            && let Some(name) = self.titles.as_ref().and_then(|titles| titles.get(&id))
        {
            return name.as_str().into();
        }
        if let Route::Music(page) = &self.route {
            return page
                .row(item)
                .map_or_else(|| "Queue empty".into(), |r| r.title.as_str().into());
        }
        match (self.route.names(), item) {
            (_, Item::Track(0)) => "Queue empty".into(),
            (Some(names), Item::Track(id)) => id
                .checked_sub(LOCAL_START)
                .and_then(|offset| names.get(usize::from(offset)))
                .map_or_else(|| "Untitled".into(), |name| Cow::Borrowed(name.as_str())),
            _ => item.title(),
        }
    }

    pub fn selected(&self) -> Option<Item> {
        self.rows.get(self.cursor).copied()
    }

    fn loaded_items(&self) -> impl Iterator<Item = Item> {
        self.catalog
            .iter()
            .chain(&self.additions)
            .take(self.loaded)
            .copied()
    }

    /// Returns true if the highlighted item disappeared from this view.
    pub(crate) fn refresh_music(
        &mut self,
        page: &Arc<crate::app::music::MusicPage>,
        playlists: &[Option<u16>],
    ) -> bool {
        if !matches!(&self.route, Route::Music(old) if old.key == page.key && old.mix.is_none()) {
            return false;
        }
        let remap = |item| match item {
            Item::Playlist(i) if !playlists.is_empty() => playlists
                .get(i as usize)
                .copied()
                .flatten()
                .map(Item::Playlist),
            _ => Some(item),
        };
        let selected = self.selected();
        let offset = self.cursor.saturating_sub(self.top);
        let target = selected.and_then(remap);
        self.before_filter = self
            .before_filter
            .and_then(|(item, offset)| Some((remap(item)?, offset)));
        self.marks.retain(|id| page.row(Item::Track(*id)).is_some());
        self.route = Route::Music(page.clone());
        self.catalog = self.route.items().into();
        self.loaded = self.catalog.len();
        let old = std::mem::take(&mut self.rows);
        let cursor = self.cursor;
        let matching_only = self.matching_only;
        self.rebuild(target.map(|item| (item, offset)));
        self.matching_only = matching_only && !self.marks.is_empty();
        if selected.is_none() || target.is_some() && self.selected() == target {
            return false;
        }

        // Find the next surviving neighbor in the old filtered order,
        // then look backwards. A new row can reuse the old index.
        let positions: std::collections::BTreeMap<_, _> = self
            .rows
            .iter()
            .copied()
            .enumerate()
            .map(|(i, item)| (item, i))
            .collect();
        if let Some(&next) = old[cursor + 1..]
            .iter()
            .chain(old[..cursor].iter().rev())
            .copied()
            .filter_map(remap)
            .find_map(|item| positions.get(&item))
        {
            self.cursor = next;
            self.top = next.saturating_sub(offset);
        }
        true
    }

    fn sync_playlist(&mut self, additions: &[Item]) {
        if self.additions.len() == additions.len() {
            return;
        }
        let anchor = self.anchor();
        self.additions = additions.to_vec();
        self.loaded = self.loaded.max(PAGE);
        self.rebuild(anchor);
    }

    pub(crate) fn is_music_search(&self) -> bool {
        matches!(&self.route, Route::Music(p) if p.mix == Some(crate::actions::Action::MusicSearch))
    }

    pub(crate) fn search_tabs(&self) -> impl Iterator<Item = SearchTab> + '_ {
        SearchTab::TABS
            .into_iter()
            .filter(|&t| t == SearchTab::All || self.search_counts[t as usize] > 0)
    }

    pub(crate) fn adjacent_tab(&self, next: bool) -> SearchTab {
        let tabs = SearchTab::TABS;
        let index = self.search_tab as usize;
        let step = if next { 1 } else { tabs.len() - 1 };
        (1..=tabs.len())
            .map(|n| tabs[(index + n * step) % tabs.len()])
            .find(|&t| t == SearchTab::All || self.search_counts[t as usize] > 0)
            .unwrap_or_default()
    }

    pub(crate) fn choose_search_tab(&mut self, tab: SearchTab) {
        if tab != self.search_tab && self.search_tabs().any(|t| t == tab) {
            self.search_positions[self.search_tab as usize] = self.anchor();
            self.search_tab = tab;
            self.rebuild(self.search_positions[tab as usize]);
        }
    }

    pub(crate) fn search_heading(&self, index: usize) -> Option<SearchTab> {
        if self.search_tab != SearchTab::All || !self.is_music_search() {
            return None;
        }
        let Route::Music(page) = &self.route else {
            return None;
        };
        if index == 0 {
            return Some(SearchTab::All);
        }
        let tab = page.search_tab(self.rows[index]);
        (index == 1 || tab != page.search_tab(self.rows[index - 1])).then_some(tab)
    }

    // Keep the entire provider snapshot for filtering, marks and full category lists.
    fn group_search(&mut self, rows: &mut Vec<Item>, top: Option<Item>) {
        let Route::Music(page) = &self.route else {
            return;
        };
        self.search_counts = [0; 5];
        self.search_counts[0] = rows.len();
        for &item in rows.iter() {
            self.search_counts[page.search_tab(item) as usize] += 1;
        }
        if self.search_counts[self.search_tab as usize] == 0 {
            self.search_tab = SearchTab::All;
        }
        if self.search_tab != SearchTab::All {
            rows.retain(|&item| page.search_tab(item) == self.search_tab);
        } else if let Some(top) = top {
            let all = std::mem::take(rows);
            rows.push(top);
            for tab in self.search_tabs().skip(1) {
                let limit = if tab == SearchTab::Songs { 3 } else { 2 };
                rows.extend(
                    all.iter()
                        .copied()
                        .filter(|&item| item != top && page.search_tab(item) == tab)
                        .take(limit),
                );
            }
        }
    }

    fn rebuild(&mut self, anchor: Option<(Item, usize)>) {
        self.total = self.catalog.len() + self.additions.len();
        self.loaded = self.loaded.min(self.total);
        let mut rows: Vec<_> = self.loaded_items().collect();
        if !self.filter.is_empty() {
            let filter = self.filter.to_lowercase();
            if self.route.names().is_some() || matches!(self.route, Route::Music(_)) {
                rows.retain(|i| {
                    self.title_of(*i).to_lowercase().contains(&filter)
                        || self.tag(*i).is_some_and(|t| {
                            t.artist.to_lowercase().contains(&filter)
                                || t.album.to_lowercase().contains(&filter)
                        })
                        || matches!(&self.route, Route::Music(page) if page.row(*i)
                        .and_then(|row| row.channel.as_ref())
                        .is_some_and(|channel| channel.to_lowercase().contains(&filter)))
                });
            } else {
                rows.retain(|i| i.matches(&filter));
            }
        }
        let top = rows.first().copied();
        if self.sorted {
            rows.sort_by_cached_key(|&item| self.sort_key(item))
        }
        if self.is_music_search() {
            self.group_search(&mut rows, top);
        }
        if self.loaded < self.total {
            rows.push(Item::More)
        }
        self.rows = rows;
        self.matching_only = false;
        self.range = None;
        self.cursor = 0;
        self.top = 0;
        if let Some((id, offset)) = anchor
            && let Some(n) = self.rows.iter().position(|&i| i == id)
        {
            self.cursor = n;
            self.top = n.saturating_sub(offset);
        }
    }

    pub fn more(&mut self) {
        let first_new = self.rows.len().saturating_sub(1);
        let top = self.top;
        self.loaded += PAGE;
        self.rebuild(None);
        self.cursor = first_new.min(self.rows.len().saturating_sub(1));
        self.top = top.min(self.cursor);
    }

    fn anchor(&self) -> Option<(Item, usize)> {
        self.selected()
            .map(|i| (i, self.cursor.saturating_sub(self.top)))
    }
    pub fn filter(&mut self, text: String) {
        if self.filter.is_empty() {
            self.before_filter_tab = self.search_tab;
            self.before_filter = self.anchor()
        }
        self.filter = text;
        let anchor = if self.filter.is_empty() {
            self.search_tab = self.before_filter_tab;
            self.before_filter.take()
        } else {
            None
        };
        self.rebuild(anchor);
    }

    // Finishing a list action keeps the match in view. Manually clearing the
    // filter instead returns to the row from before the search.
    pub(crate) fn finish_filter(&mut self) {
        if self.filter.is_empty() {
            return;
        }
        let anchor = self.anchor();
        self.before_filter = None;
        self.filter.clear();
        self.rebuild(anchor);
        // All shows only a few songs. A deeper match needs the full Songs tab.
        if self.is_music_search()
            && let Some((Item::Track(id), _)) = anchor
            && self.selected() != Some(Item::Track(id))
        {
            self.search_tab = SearchTab::Songs;
            self.rebuild(anchor);
        }
    }

    fn sort_key(&self, item: Item) -> (bool, u32, String, String) {
        let row = if let Route::Music(page) = &self.route {
            page.row(item)
        } else {
            None
        };
        let tag = self.tag(item);
        let demo = self.route.names().is_none() && !matches!(self.route, Route::Music(_));
        let title = self.title_of(item).to_lowercase();
        let text = match self.sort_by {
            SortBy::Title => return (false, 0, String::new(), title),
            SortBy::Artist => row
                .and_then(|r| r.channel.clone())
                .or_else(|| tag.map(|t| t.artist.clone()))
                .or_else(|| demo.then(|| item.subtitle().into_owned())),
            SortBy::Album => tag.map(|t| t.album.clone()).or_else(|| match item {
                Item::Track(id @ 108..) if demo => {
                    Some(Item::Album(1 + (id - 101) / 6).title().into_owned())
                }
                Item::Track(1..=24) if demo => Some(Item::Album(NIGHT).title().into_owned()),
                _ => None,
            }),
            SortBy::Duration => {
                let duration = row
                    .and_then(|r| r.duration)
                    .or_else(|| tag.and_then(|t| t.duration))
                    .or_else(|| match item {
                        Item::Track(id) if demo => Some(provider::track(id).1),
                        _ => None,
                    });
                return (
                    duration.is_none(),
                    duration.unwrap_or_default(),
                    String::new(),
                    title,
                );
            }
        }
        .unwrap_or_default()
        .to_lowercase();
        (text.is_empty(), 0, text, title)
    }
    pub fn sort(&mut self) {
        self.set_sort((!self.sorted || self.sort_by != SortBy::Title).then_some(SortBy::Title));
    }
    pub fn set_sort(&mut self, by: Option<SortBy>) {
        self.sorted = by.is_some();
        self.sort_by = by.unwrap_or_default();
        self.rebuild(self.anchor());
    }

    pub fn ensure_visible(&mut self, height: usize) {
        self.top = visible_top(self.top, self.cursor, height);
        if matches!(
            self.route,
            Route::Music(_) | Route::Playlists | Route::Shelf(_, None)
        ) {
            self.top = self.top.min(self.rows.len().saturating_sub(height));
        }
    }
    pub fn range(&mut self) {
        self.matching_only = false;
        if self.selected().is_none() {
            self.range = None;
            return;
        }
        if let Some(start) = self.range.take() {
            let (lo, hi) = (start.min(self.cursor), start.max(self.cursor));
            for item in &self.rows[lo..=hi] {
                if let Item::Track(id) = item {
                    self.marks.insert(*id);
                }
            }
        } else {
            self.range = Some(self.cursor)
        }
    }
    pub(crate) fn marked_count(&self) -> usize {
        if self.marks.is_empty() {
            usize::from(matches!(self.selected(), Some(Item::Track(_))))
        } else {
            self.marks.len()
        }
    }

    pub fn marked(&self) -> Vec<u16> {
        if self.marks.is_empty() {
            return match self.selected() {
                Some(Item::Track(id)) => vec![id],
                _ => vec![],
            };
        }
        // Include hidden marks in the same stable order as the unfiltered list.
        let mut tracks = self.marked_in(self.loaded_items());
        if self.sorted {
            tracks.sort_by_cached_key(|&id| self.sort_key(Item::Track(id)));
        }
        tracks
    }

    fn marked_in(&self, rows: impl Iterator<Item = Item>) -> Vec<u16> {
        rows.filter_map(|item| match item {
            Item::Track(id) if self.marks.contains(&id) => Some(id),
            _ => None,
        })
        .collect()
    }

    pub(crate) fn edit_tracks(&self) -> Vec<u16> {
        if self.matching_only && !self.marks.is_empty() {
            self.marked_in(self.rows.iter().copied())
        } else {
            self.marked()
        }
    }

    pub(crate) fn can_switch_mark_scope(&self, hidden: usize) -> bool {
        hidden > 0 && (self.matching_only || hidden < self.marks.len())
    }

    pub fn hidden(&self) -> usize {
        if self.marks.is_empty() {
            return 0;
        }
        // A track can occur more than once. Index the visible IDs once in
        // 8 KiB of scratch space instead of scanning the rows for every mark.
        let mut visible = [0u64; (u16::MAX as usize + 1) / 64];
        let bit = |id: u16| (usize::from(id / 64), 1u64 << (id % 64));
        for &row in &self.rows {
            if let Item::Track(id) = row {
                let (word, mask) = bit(id);
                visible[word] |= mask;
            }
        }
        self.marks
            .iter()
            .filter(|&&id| {
                let (word, mask) = bit(id);
                visible[word] & mask == 0
            })
            .count()
    }
}

pub fn visible_top(old: usize, cursor: usize, height: usize) -> usize {
    old.min(cursor)
        .max(cursor.saturating_sub(height.saturating_sub(1)))
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Browse,
    #[default]
    List,
    Lyrics,
    Comments,
    Related,
    Queue,
}

#[derive(Debug)]
pub struct Navigation {
    pub view: View,
    pub parents: Vec<View>,
    pub generation: u64,
    additions: [Vec<Item>; PLAYLISTS.len()],
}
impl Default for Navigation {
    fn default() -> Self {
        Self {
            view: View::new(Route::Collection(Item::Album(NIGHT))),
            parents: vec![View::new(Route::Home)],
            generation: 0,
            additions: Default::default(),
        }
    }
}
impl Navigation {
    // Only the active view and newly opened views need the session's latest additions.
    fn sync_playlist(&mut self) {
        if let Route::Collection(Item::Playlist(id)) | Route::Shelf(_, Some(id)) = self.view.route
            && self.view.titles.is_none()
            && let Some(additions) = self.additions.get(id as usize)
        {
            self.view.sync_playlist(additions);
        }
    }
    pub(crate) fn add_to_playlist(&mut self, id: usize, tracks: &[u16]) -> usize {
        let additions = &mut self.additions[id];
        let mut present: BTreeSet<_> = if self.view.route.names().is_some() {
            vec![]
        } else {
            provider::playlist(id as u16)
        }
        .into_iter()
        .chain(additions.iter().copied())
        .collect();
        let before = additions.len();
        additions.extend(
            tracks
                .iter()
                .copied()
                .map(Item::Track)
                .filter(|i| present.insert(*i)),
        );
        let added = additions.len() - before;
        self.sync_playlist();
        added
    }
    pub fn push(&mut self, route: Route) {
        self.push_view(View::new(route))
    }
    pub fn push_view(&mut self, view: View) {
        self.generation += 1;
        if self.parents.len() >= 64 {
            self.parents.remove(0);
        }
        self.parents.push(std::mem::replace(&mut self.view, view));
        self.sync_playlist();
    }
    pub fn pop(&mut self) -> bool {
        let Some(parent) = self.parents.pop() else {
            return false;
        };
        self.view = parent;
        self.generation += 1;
        self.sync_playlist();
        true
    }
}
