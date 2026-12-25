//! Signed-in display state. Only session-local page and row numbers cross into
//! the UI. The account, provider identifiers and page tokens stay in the host.
use super::*;
use crate::navigation::SearchTab;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicRow {
    pub item: Item,
    /// Opaque, session-local equality hint for two occurrences of a song.
    /// Never used for playback or playlist writes.
    pub song_key: Option<u64>,
    pub title: String,
    pub channel: Option<String>,
    pub available: bool,
    pub duration: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MusicPage {
    pub key: Option<usize>,
    pub collection: Option<usize>,
    pub mix: Option<Action>,
    pub title: String,
    pub rows: Vec<MusicRow>,
    pub search_folders: std::collections::BTreeMap<u16, SearchTab>,
    // Only reordered pages need a separate lookup for stable queue IDs.
    pub positions: std::collections::BTreeMap<Item, usize>,
}

impl MusicPage {
    pub(super) fn matching_playlists(&self, query: &str) -> impl Iterator<Item = u16> {
        let query = query.trim().to_lowercase();
        self.rows.iter().filter_map(move |row| match row.item {
            Item::Playlist(index)
                if query.is_empty() || row.title.to_lowercase().contains(&query) =>
            {
                Some(index)
            }
            _ => None,
        })
    }

    pub(crate) fn search_tab(&self, item: Item) -> SearchTab {
        match item {
            Item::Folder(i) => self
                .search_folders
                .get(&i)
                .copied()
                .unwrap_or(SearchTab::Songs),
            _ => SearchTab::Songs,
        }
    }

    pub(crate) fn manual_mix(&self) -> bool {
        self.key.is_some() && matches!(self.mix, Some(Recommendations | Radio | Discovery))
    }

    pub(crate) fn playlist_index(&self) -> bool {
        self.key.is_some() && !self.songs()
    }

    pub fn songs(&self) -> bool {
        self.collection.is_some() || self.mix.is_some()
    }

    pub fn row(&self, item: Item) -> Option<&MusicRow> {
        let index = if self.positions.is_empty() {
            self.rows.binary_search_by_key(&item, |row| row.item).ok()?
        } else {
            *self.positions.get(&item)?
        };
        self.rows.get(index)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogQuery {
    Search(String),
    Picks(Option<u16>),
    // A cached station can reopen from Playlists without a selected song.
    Radio(Option<u16>),
    Discovery,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MusicRequest {
    ShareLink(u16),
    LikedSongs,
    ListeningHistory,
    SaveQueue(bool),
    RecordHistory(bool),
    ClearHistory,
    Sections {
        group: usize,
    },
    RefreshPlaylist {
        page: usize,
    },
    RefreshBrowse {
        page: usize,
    },
    Shelf {
        group: usize,
        index: usize,
    },
    Folder {
        page: usize,
        index: u16,
    },
    Catalog(CatalogQuery),
    RefreshCatalog {
        page: usize,
        seed: Option<u16>,
    },
    LoadDestinations,
    OnlineRelated,
    Compose {
        track: u16,
        parent: Option<usize>,
    },
    SubmitComment {
        parent: Option<usize>,
        track: u16,
        text: String,
    },
    OnlineLyrics,
    LyricFile(String),
    LoadPlaylists,
    Entries {
        collection: usize,
        index: u16,
    },
    Add {
        collection: usize,
        index: u16,
        tracks: Vec<u16>,
        from_playback: bool,
    },
    RemoveEntry {
        page: usize,
        track: u16,
    },
    Details(u16),
    External(u16),
    Revoke,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ListeningOptions {
    pub queue: bool,
    pub record: bool,
    pub history: bool,
}

#[derive(Debug, Default)]
pub(super) struct Music {
    pub(super) likes: bool,
    pub(super) listening: Option<ListeningOptions>,
    pub(super) menu: browse::Menu,
    restored: Option<u64>,
    direct: bool,
    spotify: bool,
    pub(super) loading: Option<&'static str>,
    tail_status: Option<&'static str>,
    public: Option<PublicComments>,
    related_status: Option<(u16, &'static str)>,
    pub(super) lyric_track: u16,
    pub(super) lyric_status: Option<&'static str>,
    request: Option<MusicRequest>,
    destinations: Option<Arc<MusicPage>>,
    // Keep references to source lists for queue titles, even after leaving a list.
    automatic_queue: Option<(Arc<MusicPage>, u64)>,
    tracks: std::collections::BTreeMap<u16, Arc<MusicPage>>,
}

#[derive(Debug, Default)]
struct PublicComments {
    track: Option<u16>,
    messages: Vec<Comment>,
    status: &'static str,
}

impl Music {
    fn track(&self, id: u16) -> Option<&MusicRow> {
        self.tracks.get(&id)?.row(Item::Track(id))
    }
}

impl App {
    pub fn music(config: Config, direct: bool) -> Self {
        let mut app = Self::local(vec![], false, false);
        app.config = config;
        app.pins.browse = true;
        app.context = Pane::Lyrics;
        app.music = Some(Music {
            direct,
            ..Music::default()
        });
        app.nav.view = View::new(Route::Music(Arc::default()));
        app.set_browse_groups(&[]);
        app.sync_sidebar();
        app
    }

    /// Use the signed-in player with Spotify catalog and playback controls.
    pub fn spotify(config: Config) -> Self {
        let mut app = Self::music(config, true);
        if let Some(music) = &mut app.music {
            music.spotify = true;
            music.menu.spotify();
            music.lyric_status = Some("Lyrics unavailable for Spotify");
        }
        app.context = Pane::Queue;
        app.player.set_volume(25);
        app.sync_sidebar();
        app
    }

    pub(crate) fn is_spotify(&self) -> bool {
        self.music.as_ref().is_some_and(|m| m.spotify)
    }

    pub fn streaming_library(&mut self, likes: bool, options: Option<ListeningOptions>) {
        if let Some(music) = &mut self.music
            && !music.spotify
        {
            if !self.player.paused {
                music.restored = None;
            }
            music.likes = likes;
            music.listening = options.filter(|_| music.direct);
        }
    }

    pub fn restore_music_queue(&mut self, page: &Arc<MusicPage>, current: usize, seconds: u32) {
        let ids: Vec<_> = page
            .rows
            .iter()
            .filter_map(|row| match row.item {
                Item::Track(id) if row.available => Some(id),
                _ => None,
            })
            .collect();
        if current >= ids.len() || ids.len() != page.rows.len() || !self.player.load_page(&ids) {
            return;
        }
        self.refresh_music(page, &[]);
        self.player.play(current);
        self.player.paused = true;
        self.player.status = crate::playback::Status::Paused;
        self.player.seconds = seconds;
        if let Some(music) = &mut self.music {
            music.restored = Some(self.player.intent().generation);
        }
        self.queue_cursor = current;
    }

    pub fn enable_public_comments(&mut self) {
        if let Some(music) = &mut self.music {
            music.public = Some(PublicComments::default());
        }
    }

    pub fn public_comments(&self) -> bool {
        self.music.as_ref().is_some_and(|m| m.public.is_some())
    }

    // Foreground targets only. The signed-in player schedules speculative
    // reads separately and never displays them in a hidden pane.
    pub fn comments_target(&self) -> Option<u16> {
        self.music.as_ref()?.public.as_ref()?;
        self.visible_track(Pane::Comments)
    }

    pub fn lyrics_target(&self) -> Option<u16> {
        self.visible_track(Pane::Lyrics)
    }

    fn visible_track(&self, pane: Pane) -> Option<u16> {
        let music = self.music.as_ref()?;
        if self.visible_context() != Some(pane) {
            return None;
        }
        let track = self.side_id();
        // Restoring a saved queue is not an instruction to fetch its lyrics,
        // recommendations or comments before the listener resumes.
        if music.restored == Some(self.player.intent().generation)
            && self.player.paused
            && track == self.player.playing().track.get()
        {
            return None;
        }
        music.track(track)?.available.then_some(track)
    }

    pub fn set_lyric_status(&mut self, status: Option<&'static str>) {
        if let Some(music) = &mut self.music {
            music.lyric_status = status;
        }
    }

    pub(crate) fn lyric_status(&self) -> Option<&'static str> {
        self.music.as_ref()?.lyric_status
    }

    pub(crate) fn offer_online_lyrics(&self) -> bool {
        self.external_music()
            && self.sheet().is_none()
            && self.lyric_status().is_none()
            && self.lyrics_target().is_some()
    }

    pub(crate) fn seek_lyric_selection(&self) -> bool {
        use crate::playback::Status;
        // A timed line gives an absolute position even before mpv knows the duration.
        self.lyric.is_some()
            && !self.external_music()
            && self.sheet().is_some_and(Sheet::timed)
            && !self.player.intent().stopped
            && matches!(self.player.status, Status::Playing | Status::Paused)
    }

    pub fn open_lyric_file(&mut self) {
        if self.music.is_none() {
            return;
        }
        let track = self.side_id();
        if track == 0 {
            self.notice = "Select a song first".into();
        } else {
            self.layer = Some(Layer::Edit(Editor::LyricFile(track), String::new(), 0));
        }
    }

    pub fn display_comments(
        &mut self,
        track: Option<u16>,
        messages: Vec<Comment>,
        status: &'static str,
    ) {
        if track != self.comments_target() {
            return;
        }
        if let Some(public) = self.music.as_mut().and_then(|m| m.public.as_mut()) {
            self.conversation = Default::default();
            *public = PublicComments {
                track,
                messages,
                status,
            };
            self.side_cursor = 0;
            self.invalidate_targets();
        }
    }

    pub(crate) fn comment_status(&self) -> &'static str {
        match self.music.as_ref().and_then(|m| m.public.as_ref()) {
            Some(public) if public.track == Some(self.side_id()) => public.status,
            Some(_) if self.comments_target().is_some() => "Loading comments...",
            Some(_) => "Select an available song",
            None if self.music.is_some() => "Private notes · read-only",
            None => "Private to this session",
        }
    }

    pub(crate) fn remote_notes(&self) -> &[Comment] {
        self.music
            .as_ref()
            .and_then(|m| m.public.as_ref())
            .filter(|p| p.track == Some(self.side_id()))
            .map_or(&[], |p| p.messages.as_slice())
    }

    pub fn set_music_tail(&mut self, status: Option<&'static str>) {
        if let Some(music) = &mut self.music {
            music.tail_status = status;
        }
    }

    pub(crate) fn music_tail(&self) -> Option<&'static str> {
        self.music.as_ref()?.tail_status
    }

    pub fn music_loading(&self) -> Option<&'static str> {
        self.music.as_ref()?.loading
    }

    pub fn set_music_loading(&mut self, label: Option<&'static str>) {
        if let Some(music) = &mut self.music {
            music.loading = label;
        }
    }

    pub fn music_page(&self) -> Option<&MusicPage> {
        match self.view().route() {
            Route::Music(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn external_music(&self) -> bool {
        self.music.as_ref().is_some_and(|m| !m.direct)
    }

    pub fn take_music_request(&mut self) -> Option<MusicRequest> {
        self.music.as_mut()?.request.take()
    }

    /// Only a visible playlist selection can start a speculative metadata read.
    pub fn highlighted_playlist(&self) -> Option<(usize, u16)> {
        if self.small() || self.layer.is_some() || self.focus != Pane::List {
            return None;
        }
        let Item::Playlist(index) = self.view().selected()? else {
            return None;
        };
        Some((self.music_page()?.key?, index))
    }

    pub fn show_music(&mut self, page: Arc<MusicPage>) {
        let replace = page.manual_mix() && self.music_page().is_some_and(|p| p.mix == page.mix);
        self.display_music(page, replace);
    }

    pub fn replace_music(&mut self, page: Arc<MusicPage>) {
        self.display_music(page, true);
    }

    fn display_music(&mut self, page: Arc<MusicPage>, replace: bool) {
        self.invalidate_targets();
        if let Some(music) = &mut self.music {
            if page.playlist_index() {
                music.destinations = Some(page.clone());
            }
            for row in &page.rows {
                if let Item::Track(id) = row.item {
                    music.tracks.entry(id).or_insert_with(|| page.clone());
                }
            }
        }
        self.layer = None;
        self.filter_draft = None;
        self.owner = None;
        // Replace the unloaded retry state in place. Reopening the root keeps local filters.
        if replace || (!page.songs() && self.music_page().is_some_and(|p| !p.songs())) {
            if self.music_page().is_some_and(|p| p.key != page.key) {
                if replace {
                    // Refresh replaces the results in place.
                    self.nav.generation += 1;
                }
                self.nav.view = View::new(Route::Music(page));
            }
            self.sync_sidebar();
            self.focus = Pane::List;
        } else {
            self.push(Route::Music(page));
        }
    }

    pub fn refresh_music(&mut self, page: &Arc<MusicPage>, playlists: &[Option<u16>]) {
        self.invalidate_targets();
        if let Some(music) = &mut self.music {
            if !page.songs()
                && let Some(old) = music.destinations.replace(page.clone())
                && !Arc::ptr_eq(&old, page)
                && let (Some(picker), Some(layer)) = (&mut self.playlist_selection, &mut self.layer)
            {
                picker.refresh(layer, &old, page, playlists);
            }
            for row in &page.rows {
                if let Item::Track(id) = row.item {
                    music.tracks.insert(id, page.clone());
                }
            }
        }
        if page.songs() {
            self.refresh_queue_titles();
        }
        let mut lost = self.nav.view.refresh_music(page, playlists);
        for view in &mut self.nav.parents {
            view.refresh_music(page, playlists);
        }
        // Preserve the highlighted match as more tracks arrive, even while
        // a quit confirmation temporarily covers the filter.
        let height = self.page();
        if let Some(view) = &mut self.filter_draft {
            lost = view.refresh_music(page, playlists);
            view.ensure_visible(height);
        }
        if lost && self.focus == Pane::List && self.notice.is_empty() {
            self.notice = if self.list_view().rows.is_empty() {
                "Selection cleared. No rows left"
            } else {
                "Selection moved. Previous row no longer listed"
            }
            .into();
        }
    }

    pub fn automatic_music_key(&self) -> Option<usize> {
        let (page, revision) = self.music.as_ref()?.automatic_queue.as_ref()?;
        (*revision == self.player.revision()).then_some(page.key)?
    }

    /// A growing source can extend its own untouched queue. An edit or
    /// selecting another source transfers ownership back to the user.
    pub fn extend_music(&mut self, page: &Arc<MusicPage>, resume: bool) {
        if page.key.is_some()
            && self.automatic_music_key() == page.key
            && let Some((old, revision)) =
                self.music.as_mut().and_then(|m| m.automatic_queue.as_mut())
        {
            let start = self.player.queue().len();
            let tracks: Vec<_> = page
                .rows
                .iter()
                .skip(old.rows.len())
                .filter_map(|row| match row.item {
                    Item::Track(id) if row.available => Some(id),
                    _ => None,
                })
                .collect();
            if !tracks.is_empty() && !self.player.extend_page(&tracks) {
                self.notice = "Queue limit reached".into();
            } else {
                *old = page.clone();
                *revision = self.player.revision();
                if resume && !tracks.is_empty() {
                    self.player.play(start);
                    self.queue_cursor = start;
                }
            }
        }
        self.refresh_music(page, &[]);
    }

    /// Extend the active queue without navigating or editing a playlist.
    pub fn append_radio(&mut self, page: &Arc<MusicPage>) -> bool {
        let tracks: Vec<_> = page
            .rows
            .iter()
            .filter_map(|row| match row.item {
                Item::Track(id) if row.available => Some(id),
                _ => None,
            })
            .collect();
        let revision = self.player.revision();
        if !self.player.append(&tracks) {
            return false;
        }
        if let Some((_, saved)) = self
            .music
            .as_mut()
            .and_then(|music| music.automatic_queue.as_mut())
            && *saved == revision
        {
            *saved = self.player.revision();
        }
        self.refresh_music(page, &[]);
        self.notice = format!("Radio added {} songs", tracks.len());
        true
    }

    pub fn playlist_saved(&mut self, tracks: &[u16], from_playback: bool) {
        if !from_playback && !tracks.is_empty() {
            self.clear_added_marks(tracks);
            self.finish_list_action();
        }
    }

    pub fn playlist_added(
        &mut self,
        page: Arc<MusicPage>,
        tracks: &[u16],
        count: usize,
        from_playback: bool,
    ) {
        self.refresh_music(&page, &[]);
        if !from_playback {
            self.clear_added_marks(tracks);
            if count > 0 {
                self.finish_list_action();
            }
        }
        self.notice = if count == 0 {
            format!("Already in session copy of {}", page.title)
        } else {
            format!("Added {count} to session copy of {}", page.title)
        };
    }

    pub fn show_destinations(&mut self, collection: Arc<MusicPage>) {
        if let Some(music) = &mut self.music {
            music.destinations = Some(collection);
            self.layer = Some(Layer::Playlists(0));
        }
    }

    pub fn show_music_parent(&mut self, collection: Arc<MusicPage>, index: u16) {
        self.show_music(collection);
        if let Some(at) = self
            .view()
            .rows
            .iter()
            .position(|&i| i == Item::Playlist(index))
        {
            self.nav.view.cursor = at;
            self.show_results();
        }
    }

    pub(crate) fn destination_page(&self) -> Option<&MusicPage> {
        self.music.as_ref()?.destinations.as_deref()
    }

    pub(super) fn same_song(&self, a: u16, b: u16) -> bool {
        let key = |id| self.music.as_ref()?.track(id)?.song_key;
        a == b || key(a).zip(key(b)).is_some_and(|(x, y)| x == y)
    }

    pub(crate) fn track_duration(&self, id: u16) -> Option<u32> {
        self.music.as_ref()?.track(id)?.duration
    }

    pub(crate) fn track_channel(&self, id: u16) -> Option<&str> {
        self.music
            .as_ref()?
            .track(id)?
            .channel
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    }

    pub(crate) fn title_of(&self, item: Item) -> std::borrow::Cow<'_, str> {
        if let Item::Track(id) = item
            && let Some(row) = self.music.as_ref().and_then(|m| m.track(id))
        {
            return row.title.as_str().into();
        }
        self.view().title_of(item)
    }

    pub fn related_target(&self) -> Option<u16> {
        self.visible_track(Pane::Related)
    }

    pub fn display_related(
        &mut self,
        seed: u16,
        page: Option<&Arc<MusicPage>>,
        status: &'static str,
    ) {
        if self.related_target() != Some(seed) {
            return;
        }
        let Some(music) = &mut self.music else { return };
        music.related_status = Some((seed, status));
        let mut items = Vec::new();
        if let Some(page) = page {
            for row in &page.rows {
                if let Item::Track(id) = row.item
                    && row.available
                {
                    music.tracks.entry(id).or_insert_with(|| page.clone());
                    items.push(row.item);
                }
            }
        }
        self.group_related(&items);
    }

    pub(crate) fn related_status(&self) -> &'static str {
        match &self.music {
            Some(m) if m.spotify => "Related tracks unavailable for Spotify",
            None => "No related tracks",
            Some(_) if self.related_target().is_none() => "Select an available song",
            Some(music) => music
                .related_status
                .filter(|(id, _)| *id == self.side_id())
                .map_or("YouTube Music recommendations", |(_, s)| s),
        }
    }

    fn music_mix(&mut self, action: Action) {
        let seed = match self.view().selected() {
            Some(Item::Track(id)) => id,
            _ => self.player.playing().track.get(),
        };
        let seed = self
            .music
            .as_ref()
            .and_then(|music| music.track(seed))
            .filter(|row| row.available)
            .map(|_| seed);
        let query = match action {
            Recommendations => CatalogQuery::Picks(seed),
            Discovery => CatalogQuery::Discovery,
            Radio => CatalogQuery::Radio(seed),
            _ => unreachable!("only catalog mixes have a seed"),
        };
        self.music_request(MusicRequest::Catalog(query));
    }

    // Let an explicit Refresh use the song chosen before opening this mix.
    // Moving between mixes must not pick up their highlighted rows as seeds.
    fn refresh_seed(&self) -> Option<u16> {
        let source = self.nav.parents.last()?;
        let Route::Music(page) = source.route() else {
            return None;
        };
        let Item::Track(id) = source.selected()? else {
            return None;
        };
        if page.manual_mix() || !page.row(Item::Track(id))?.available {
            return None;
        }
        Some(id)
    }

    pub(super) fn music_request(&mut self, request: MusicRequest) {
        if let Some(music) = &mut self.music {
            music.request = Some(request);
        }
    }

    pub(super) fn music_supported(&self, a: Action) -> bool {
        if self.is_spotify()
            && matches!(
                a,
                Radio | Recommendations | Discovery | RevokeAccess | Reload | LocalLyrics
            )
        {
            return false;
        }
        let loaded = self.music_page().is_some_and(|p| p.key.is_some());
        match a {
            PreviousCategory | NextCategory => {
                self.view().is_music_search() && self.focus == Pane::List
            }
            Transliteration => false,
            AddToPlaylist if self.playlist_playing().is_some() => true,
            AddToPlaylist | AddSelection => {
                self.destination_page().is_some() || self.music_page().is_some_and(|p| p.songs())
            }
            Follow => self.sheet().is_some_and(Sheet::timed),
            Artist => self.music_page().is_some_and(|p| p.songs()),
            PageUp | PageDown => false,
            Sort => loaded,
            Refresh => self.music_page().is_some_and(|p| {
                p.key.is_some()
                    && (p.collection.is_some()
                        || (!self.is_spotify()
                            && (p.playlist_index() || p.manual_mix() || p.mix == Some(Browse))))
            }),
            Remove | Queue | Jump | Next | Previous | Louder | Quieter | Mute | Seek | Rewind
            | Range | Append | PlayNext | MoveUp | MoveDown | Undo | Shuffle | Repeat => {
                !self.external_music()
            }
            _ => true,
        }
    }

    pub(crate) fn label(&self, a: Action) -> &'static str {
        if self.music.is_some() {
            match a {
                Library => return "Playlists",
                Artist => return "Show song details",
                WriteComment if self.public_comments() && self.conversation.open => {
                    return "Write a public reply";
                }
                WriteComment if self.public_comments() => return "Write a public comment",
                Pause if self.external_music() => return "Open in YouTube Music",
                _ => {}
            }
        }
        a.label()
    }

    pub(super) fn choose_search_tab(&mut self, tab: SearchTab) {
        if self.view().is_music_search() {
            self.focus = Pane::List;
            self.owner = None;
            self.nav.view.choose_search_tab(tab);
            let height = self.page();
            self.nav.view.ensure_visible(height);
        }
    }

    pub(super) fn music_action(&mut self, action: Action) -> bool {
        let Some(page) = self.music_page() else {
            return false;
        };
        match action {
            Open if self.focus == Pane::Comments && self.public_comments() => {
                if self.conversation.open {
                    self.compose(true);
                } else {
                    self.open_thread();
                }
            }
            Open if self.focus == Pane::Related && self.related().is_empty() => {
                if self.related_target().is_some() {
                    self.music_request(MusicRequest::OnlineRelated);
                }
            }
            Open if self.focus == Pane::Lyrics => {
                if self.seek_lyric_selection() {
                    return false;
                } else if self.offer_online_lyrics() {
                    self.music_request(MusicRequest::OnlineLyrics);
                }
            }
            Home | Library | Playlists if page.playlist_index() => {
                self.focus = Pane::List;
                self.set_music_loading(None);
            }
            Home | Library | Playlists => self.music_request(MusicRequest::LoadPlaylists),
            PreviousCategory | NextCategory => {
                if self.focus == Pane::List {
                    self.choose_search_tab(self.view().adjacent_tab(action == NextCategory));
                }
            }
            Cancel
                if self.focus == Pane::List
                    && self.view().range.is_none()
                    && self.view().marks.is_empty()
                    && self.view().search_tab != SearchTab::All =>
            {
                self.choose_search_tab(SearchTab::All);
            }
            MusicSearch => self.layer = Some(Layer::Edit(Editor::MusicSearch, String::new(), 0)),
            Recommendations | Radio | Discovery => self.music_mix(action),
            Refresh => {
                if let Some(key) = page.key {
                    if page.collection.is_some() || page.playlist_index() {
                        self.music_request(MusicRequest::RefreshPlaylist { page: key });
                        return true;
                    }
                    if page.mix == Some(Browse) {
                        self.music_request(MusicRequest::RefreshBrowse { page: key });
                        return true;
                    }
                    self.music_request(MusicRequest::RefreshCatalog {
                        page: key,
                        seed: if page.mix == Some(Discovery) {
                            None
                        } else {
                            self.refresh_seed()
                        },
                    });
                }
            }
            WriteComment
                if self.public_comments()
                    && !self
                        .music
                        .as_ref()
                        .and_then(|m| m.track(self.side_id()))
                        .is_some_and(|r| r.available) =>
            {
                self.notice = "Select an available song first".into()
            }
            WriteComment if self.side_id() == 0 => self.notice = "Select a song first".into(),
            RevokeAccess => self.music_request(MusicRequest::Revoke),
            Filter if self.focus == Pane::List && page.key.is_none() => {
                self.music_request(MusicRequest::LoadPlaylists)
            }
            Artist => {
                if self.focus == Pane::List
                    && let Some(Item::Track(id)) = self.view().selected()
                {
                    self.music_request(MusicRequest::Details(id));
                }
            }
            Open if self.focus == Pane::List && page.key.is_none() => {
                self.music_request(MusicRequest::LoadPlaylists)
            }
            Open if self.focus == Pane::List => match self.view().selected() {
                Some(Item::Folder(index)) => {
                    if let Some(page) = page.key {
                        self.music_request(MusicRequest::Folder { page, index });
                    }
                }
                Some(Item::Playlist(index)) => {
                    if let Some(collection) = page.key {
                        self.music_request(MusicRequest::Entries { collection, index });
                    }
                }
                Some(Item::Track(id)) => self.play_music(id),
                _ => self.notice = "No selection".into(),
            },
            Pause if self.external_music() || self.player.queue().is_empty() => {
                if let Some(Item::Track(id)) = self.view().selected() {
                    self.play_music(id);
                } else {
                    self.notice = "Open a playlist and select a song".into();
                }
            }
            _ => return false,
        }
        true
    }

    pub fn play_music(&mut self, id: u16) {
        let Some(page) = self.music_page() else {
            return;
        };
        if !page.row(Item::Track(id)).is_some_and(|row| row.available) {
            self.notice = if self.is_spotify() {
                "Track unavailable on Spotify"
            } else {
                "No YouTube Music link for this entry"
            }
            .into();
        } else if self.external_music() {
            self.music_request(MusicRequest::External(id));
            self.finish_list_action();
        } else {
            // Browsing never changes playback. On explicit play, replace an
            // untouched page queue, but preserve edits and duplicate entries.
            let Route::Music(list) = self.view().route() else {
                return;
            };
            let list = list.clone();
            let switch = self
                .music
                .as_ref()
                .and_then(|music| music.automatic_queue.as_ref())
                .is_some_and(|(previous, revision)| {
                    !Arc::ptr_eq(previous, &list) && *revision == self.player.revision()
                });
            if self.player.queue().is_empty() || switch {
                let tracks: Vec<_> = page
                    .rows
                    .iter()
                    .filter_map(|row| match row.item {
                        Item::Track(t) if row.available => Some(t),
                        _ => None,
                    })
                    .collect();
                if !self.player.load_page(&tracks) {
                    self.notice = "Queue limit reached".into();
                    return;
                }
                if let Some(music) = &mut self.music {
                    music.automatic_queue = Some((list, self.player.revision()));
                }
            }
            self.play_track(id);
            self.queue_cursor = self.player.current();
        }
    }
}
