use super::*;

use std::borrow::Cow;

impl Layer {
    // A provider reply can arrive while a quit prompt covers the editor.
    fn under_prompt(&mut self) -> &mut Layer {
        match self {
            Layer::ConfirmQuit(Some(previous)) => previous.as_mut(),
            layer => layer,
        }
    }
}

pub(crate) enum PaneMatches<'a> {
    Queue(&'a App, Option<Cow<'a, [usize]>>),
    Other(Vec<(usize, String)>),
}

impl PaneMatches<'_> {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Queue(a, None) => a.player.queue().len(),
            Self::Queue(_, Some(indices)) => indices.len(),
            Self::Other(rows) => rows.len(),
        }
    }

    fn index(&self, row: usize) -> Option<usize> {
        match self {
            Self::Queue(a, None) => (row < a.player.queue().len()).then_some(row),
            Self::Queue(_, Some(indices)) => indices.get(row).copied(),
            Self::Other(rows) => rows.get(row).map(|r| r.0),
        }
    }

    pub(crate) fn label(&self, row: usize) -> Cow<'_, str> {
        match self {
            Self::Queue(a, indices) => {
                let i = indices.as_ref().map_or(row, |ids| ids[row]);
                a.title_of(Item::Track(a.player.queue()[i].track.get()))
            }
            Self::Other(rows) => Cow::Borrowed(&rows[row].1),
        }
    }
}

#[derive(Debug)]
pub(super) struct QueueFilter {
    needs_choice: bool,
    revision: u64,
    query: String,
    indices: Vec<usize>,
}

/// Capture both sources before any destination read. A natural track change
/// must never redirect an open picker to the next song.
#[derive(Debug)]
pub(crate) struct PlaylistPicker {
    generation: u64,
    needs_choice: bool,
    playing: Option<u16>,
    selected: Vec<u16>,
    pub(crate) from_playback: bool,
    pub(crate) can_switch: bool,
}

impl PlaylistPicker {
    pub(super) fn refresh(
        &mut self,
        layer: &mut Layer,
        old: &music::MusicPage,
        new: &music::MusicPage,
        remap: &[Option<u16>],
    ) {
        let (query, cursor) = match layer.under_prompt() {
            Layer::Playlists(n) => ("", n),
            Layer::Edit(Editor::Destination, text, n) => (text.as_str(), n),
            _ => return,
        };
        // The provider maps collection rows. The cursor indexes filtered rows.
        // Never infer identity from a title or a reused position.
        let position = old
            .matching_playlists(query)
            .nth(*cursor)
            .filter(|_| old.key == new.key && !self.needs_choice)
            .and_then(|id| remap.get(usize::from(id)).copied().flatten())
            .and_then(|id| new.matching_playlists(query).position(|item| item == id));
        self.needs_choice = position.is_none();
        *cursor = position.unwrap_or(0);
    }

    pub(crate) fn tracks(&self) -> &[u16] {
        if self.from_playback {
            self.playing.as_slice()
        } else {
            &self.selected
        }
    }
}

impl App {
    fn queue_indices(&self, query: &str) -> Vec<usize> {
        self.player
            .queue()
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                self.title_of(Item::Track(entry.track.get()))
                    .to_lowercase()
                    .contains(query)
                    .then_some(i)
            })
            .collect()
    }

    // Refresh on edits and provider changes. Redrawing never mutates the projection.
    pub(super) fn refresh_filter(&mut self) {
        if matches!(self.layer, Some(Layer::Edit(Editor::Destination, ..))) {
            self.choose_row();
            return;
        }
        if let Some(Layer::Edit(Editor::Filter, text, _)) = &self.layer {
            let mut view = self.view().clone();
            view.filter(text.clone());
            view.ensure_visible(self.page());
            self.filter_draft = Some(view);
            return;
        }
        let Some(Layer::Edit(Editor::PaneFilter, text, _)) = &self.layer else {
            self.queue_filter = None;
            return;
        };
        self.queue_filter = (self.focus == Pane::Queue && !text.trim().is_empty()).then(|| {
            let query = text.trim().to_lowercase();
            QueueFilter {
                needs_choice: false,
                revision: self.player.revision(),
                indices: self.queue_indices(&query),
                query,
            }
        });
    }

    // The title of a queued track can change without a queue edit.
    pub(super) fn refresh_queue_titles(&mut self) {
        let Some(mut filter) = self.queue_filter.take() else {
            return;
        };
        let indices = self.queue_indices(&filter.query);
        let layer = self.layer.as_mut().map(Layer::under_prompt);
        if let Some(Layer::Edit(Editor::PaneFilter, _, cursor)) = layer
            && filter.revision == self.player.revision()
            && !filter.needs_choice
            && let Some(index) = filter.indices.get(*cursor)
        {
            // Queue positions distinguish repeated occurrences of one recording.
            let selected = indices.binary_search(index).ok();
            filter.needs_choice = selected.is_none();
            *cursor = selected.unwrap_or(0);
        }
        filter.indices = indices;
        filter.revision = self.player.revision();
        self.queue_filter = Some(filter);
    }

    pub(crate) fn pane_matches(&self, text: &str) -> PaneMatches<'_> {
        let q = text.trim().to_lowercase();
        let mut results = Vec::new();
        let mut add = |index, name: &str| {
            if name.to_lowercase().contains(&q) {
                results.push((index, name.to_owned()));
            }
        };
        match self.focus {
            Pane::Queue => {
                // Keep occurrence indices, including duplicates. An empty query
                // already has the desired order and needs no scan or allocation.
                let indices = (!q.is_empty()).then(|| {
                    // Background extensions and explicit edits invalidate the order.
                    match &self.queue_filter {
                        Some(c) if c.revision == self.player.revision() && c.query == q => {
                            Cow::Borrowed(c.indices.as_slice())
                        }
                        _ => Cow::Owned(self.queue_indices(&q)),
                    }
                });
                return PaneMatches::Queue(self, indices);
            }
            Pane::Related => {
                for (i, &item) in self.related().iter().enumerate() {
                    add(i, &self.title_of(item));
                }
            }
            Pane::Comments => {
                for (i, note) in self.notes().enumerate() {
                    add(i, note);
                }
            }
            Pane::Lyrics => {
                if let Some(sheet) = self.sheet() {
                    for (i, line) in sheet.lines.iter().enumerate() {
                        add(i, &line.1);
                    }
                }
            }
            Pane::Browse => {
                for i in 0..self.browse_len() {
                    add(i, &self.browse_title(i));
                }
            }
            Pane::List => {}
        }
        PaneMatches::Other(results)
    }
    pub(crate) fn destination_scope(&self) -> &'static str {
        if self.library.is_some() {
            "local library"
        } else if self.music.is_some() && !self.is_spotify() {
            "YouTube Music"
        } else if self.is_local() || self.music_page().is_some() {
            "session only"
        } else {
            "demo only"
        }
    }
    pub(crate) fn playlist_playing(&self) -> Option<u16> {
        let intent = self.player.intent();
        if self.external_music()
            || intent.stopped
            || self.player.status.failed()
            || (intent.paused && self.player.status == crate::playback::Status::Loading)
        {
            return None;
        }
        let id = intent.entry.track.get();
        (id != 0).then_some(id)
    }

    pub(crate) fn playlist_picker(&self) -> Option<&PlaylistPicker> {
        self.playlist_selection.as_ref()
    }

    pub(crate) fn needs_choice(&self, layer: &Layer) -> bool {
        match layer {
            Layer::Playlists(_) | Layer::Edit(Editor::Destination, ..) => {
                self.playlist_picker().is_some_and(|p| p.needs_choice)
            }
            Layer::Edit(Editor::PaneFilter, ..) => {
                self.queue_filter.as_ref().is_some_and(|f| f.needs_choice)
            }
            _ => false,
        }
    }

    pub(super) fn choose_row(&mut self) {
        if let Some(filter) = &mut self.queue_filter {
            filter.needs_choice = false;
        }
        if let Some(picker) = &mut self.playlist_selection {
            picker.needs_choice = false;
        }
    }

    pub fn open_playing_playlist(&mut self) -> bool {
        use crate::playback::Status;
        if self.layer.is_some()
            || !self.public_comments()
            || self.is_spotify()
            || !matches!(self.player.status, Status::Playing | Status::Paused)
            || self.playlist_playing().is_none()
            || self.destination_page().is_none()
        {
            return false;
        }
        self.open_destinations(AddToPlaylist);
        true
    }

    pub(super) fn open_destinations(&mut self, action: Action) {
        if self.music.is_some() && !self.is_spotify() && !self.public_comments() {
            self.notice = "Read-only session. Sign in without --read-only to save songs".into();
            return;
        }
        self.invalidate_targets();
        let playing = self.playlist_playing();
        let selected = self.view().edit_tracks();
        let from_playback = action == AddToPlaylist && playing.is_some();
        if !from_playback && selected.is_empty() {
            self.notice = "Select tracks first".into();
            return;
        }
        let can_switch = playing.is_some_and(|id| match selected.as_slice() {
            [] => false,
            [other] => !self.same_song(id, *other),
            _ => true,
        });
        self.playlist_selection = Some(PlaylistPicker {
            generation: self.nav.generation,
            needs_choice: false,
            playing,
            selected,
            from_playback,
            can_switch,
        });
        if self
            .library
            .as_ref()
            .is_some_and(|lib| lib.lists.is_empty())
        {
            self.layer = Some(Layer::Edit(Editor::PlaylistName(None), String::new(), 0));
        } else if self.music.is_some() && self.destination_page().is_none() {
            self.music_request(MusicRequest::LoadDestinations);
        } else {
            self.layer = Some(Layer::Playlists(0));
        }
    }

    pub(super) fn filtering_list(&self) -> bool {
        matches!(self.layer, Some(Layer::Edit(Editor::Filter, ..)))
    }

    pub(super) fn list_view_mut(&mut self) -> &mut View {
        if self.filtering_list() {
            self.filter_draft.as_mut().unwrap_or(&mut self.nav.view)
        } else {
            &mut self.nav.view
        }
    }

    pub(crate) fn list_view(&self) -> &View {
        if self.filtering_list() {
            self.filter_draft.as_ref().unwrap_or_else(|| self.view())
        } else {
            self.view()
        }
    }

    pub(crate) fn pane_edit_suspended(&self, layer: &Layer) -> bool {
        self.titles_only()
            && matches!(
                layer,
                Layer::Edit(Editor::PaneFilter | Editor::Comment(_), ..)
            )
    }

    pub(super) fn modal(&mut self, action: Option<Action>, typed: Option<char>) {
        let Some(mut layer) = self.layer.take() else {
            return;
        };
        let mut edited = false;
        if let Layer::ConfirmQuit(previous) = &mut layer {
            match action {
                Some(Open) => self.quit = true,
                Some(Cancel) => self.layer = previous.take().map(|layer| *layer),
                _ => self.layer = Some(layer),
            }
            return;
        }
        if action == Some(Cancel)
            && let Layer::Help(state) = &mut layer
            && state.query.take().is_some()
        {
            state.offset = 0;
            self.layer = Some(layer);
            return;
        }
        let delta = match action {
            Some(Cancel) => {
                self.queue_filter = None;
                self.filter_draft = None;
                self.playlist_selection = None;
                self.draft = None;
                return;
            }
            Some(Quit) => {
                self.layer = Some(Layer::ConfirmQuit(Some(Box::new(layer))));
                return;
            }
            Some(Down) => 1,
            Some(Up) => -1,
            _ => 0,
        };
        if matches!(action, Some(Focus | PrevFocus))
            && matches!(
                layer,
                Layer::Playlists(_) | Layer::Edit(Editor::Destination, ..)
            )
            && let Some(picker) = &mut self.playlist_selection
            && picker.can_switch
        {
            picker.from_playback = !picker.from_playback;
            self.layer = Some(layer);
            return;
        }
        let enter = action == Some(Open);
        let hidden = self.small() || self.pane_edit_suspended(&layer);
        let needs_choice = self.needs_choice(&layer);
        if enter && (hidden || needs_choice) {
            self.layer = Some(layer);
            return;
        }
        if needs_choice && matches!(action, Some(Up | Down | First | Last)) {
            if !hidden {
                self.choose_row();
            }
            // The first arrow restores the highlight without skipping a row.
            if hidden || delta != 0 {
                self.layer = Some(layer);
                return;
            }
        }
        if enter && let Layer::Panel(panel, n) = layer {
            self.choose(panel, n);
            return;
        }
        match &mut layer {
            Layer::Edit(kind, text, n) => {
                if matches!(kind, Editor::Comment(_)) && self.public_comments() {
                    if delta != 0 {
                        *n = usize::from(delta > 0);
                    }
                    if enter && (*n == 0 || text.trim().is_empty()) {
                        self.layer = Some(layer);
                        return;
                    }
                }
                if enter {
                    match kind {
                        Editor::PlaylistName(id) => {
                            if !self.name_playlist(*id, text) {
                                self.layer = Some(layer);
                            }
                            return;
                        }
                        Editor::PaneFilter => {
                            if let Some(index) = self.pane_matches(text).index(*n) {
                                self.queue_filter = None;
                                match self.focus {
                                    Pane::Queue => self.queue_cursor = index,
                                    Pane::Browse => self.browse = index,
                                    Pane::Lyrics => self.lyric = Some(index),
                                    Pane::Related | Pane::Comments => {
                                        self.conversation = Default::default();
                                        self.side_cursor = index;
                                    }
                                    Pane::List => {}
                                }
                            } else {
                                self.layer = Some(layer);
                            }
                        }
                        Editor::Filter => {
                            // Keep the exact row and scroll position the user picked.
                            if let Some(view) = self.filter_draft.take() {
                                self.nav.view = view;
                                self.nav.view.ensure_visible(self.page());
                            }
                        }
                        Editor::Destination => {
                            if let Some(&id) = self.playlist_matches(text).get(*n) {
                                self.apply_tracks(Some(id), false);
                            } else {
                                self.layer = Some(layer);
                            }
                        }
                        Editor::MusicSearch => {
                            if !text.trim().is_empty() {
                                self.music_request(MusicRequest::Catalog(
                                    music::CatalogQuery::Search(text.trim().to_owned()),
                                ));
                            } else {
                                self.layer = Some(layer);
                            }
                        }
                        Editor::LyricFile(track) => {
                            if self.side_id() != *track {
                                self.notice = "Song changed. Reopen Lyrics".into();
                            } else if !text.is_empty() {
                                self.music_request(MusicRequest::LyricFile(std::mem::take(text)));
                            }
                        }
                        Editor::Comment(track) => {
                            if !text.trim().is_empty() {
                                if self.public_comments() {
                                    let Some(draft) = self.draft.take() else {
                                        return;
                                    };
                                    if self.comments_target() != Some(*track) {
                                        self.notice = "Song changed. Nothing posted".into();
                                        return;
                                    }
                                    self.music_request(MusicRequest::SubmitComment {
                                        parent: draft.parent,
                                        track: *track,
                                        text: text.trim().to_owned(),
                                    });
                                    return;
                                }
                                if self.comments.len() == 64 {
                                    self.comments.pop_back();
                                }
                                self.comments.push_front((*track, text.trim().to_owned()));
                                self.side_cursor = 0;
                                self.notice = "Saved for this session only".into();
                            }
                        }
                    }
                    return;
                }
                if matches!(kind, Editor::Destination | Editor::PaneFilter)
                    && (matches!(action, Some(First | Last)) || delta != 0)
                {
                    let end = if matches!(kind, Editor::Destination) {
                        self.playlist_matches(text).len()
                    } else {
                        self.pane_matches(text).len()
                    }
                    .saturating_sub(1);
                    *n = match action {
                        Some(First) => 0,
                        Some(Last) => end,
                        _ => n.saturating_add_signed(delta).min(end),
                    };
                } else if action == Some(Erase) {
                    edited = true;
                    text.truncate(
                        text.grapheme_indices(true)
                            .next_back()
                            .map_or(0, |(i, _)| i),
                    );
                    *n = 0;
                } else if let Some(c) = typed {
                    edited = true;
                    text.push(c);
                    *text = if matches!(kind, Editor::Comment(_)) {
                        crate::clean_draft(text)
                    } else {
                        clean(text)
                    };
                    *n = 0;
                }
            }
            Layer::ConfirmQuit(_) => unreachable!("quit prompt handled before other dialogs"),
            Layer::Help(state) => {
                if enter || action == Some(Help) {
                    return;
                }
                if action == Some(Filter) {
                    state.query.get_or_insert_default();
                } else if let Some(query) = &mut state.query
                    && (typed.is_some() || action == Some(Erase))
                {
                    if let Some(c) = typed {
                        query.push(c);
                        *query = clean(query);
                    } else if let Some((i, _)) = query.grapheme_indices(true).next_back() {
                        query.truncate(i);
                    }
                    state.offset = 0;
                } else if !self.small() {
                    let layout = self.help_layout(state);
                    let end = layout.max_offset();
                    let top = state.offset.min(end);
                    state.offset = match action {
                        Some(First) => 0,
                        Some(Last) => end,
                        Some(PageUp) => top.saturating_sub(layout.visible()),
                        Some(PageDown) => (top + layout.visible()).min(end),
                        _ => top.saturating_add_signed(delta).min(end),
                    };
                }
            }
            Layer::Playlists(n) => {
                if action == Some(Filter) {
                    self.layer = Some(Layer::Edit(Editor::Destination, String::new(), *n));
                    return;
                }
                if enter && let Some(&id) = self.playlist_matches("").get(*n) {
                    self.apply_tracks(Some(id), false);
                    return;
                }
                let count = self.playlist_matches("").len();
                let end = count.saturating_sub(1);
                *n = match action {
                    Some(First) => 0,
                    Some(Last) => end,
                    _ => n.saturating_add_signed(delta).min(end),
                };
            }
            Layer::Panel(panel, n) => {
                let end = panel.rows.len().saturating_sub(1);
                *n = match action {
                    Some(First) => 0,
                    Some(Last) => end,
                    Some(PageDown) => (*n + 8).min(end),
                    Some(PageUp) => n.saturating_sub(8),
                    _ => n.saturating_add_signed(delta).min(end),
                };
            }
            Layer::Themes(n) => {
                if enter {
                    self.config.ui.theme = Theme::choices()[*n];
                    return;
                }
                *n = n
                    .saturating_add_signed(delta)
                    .min(Theme::choices().len() - 1)
            }
        }
        self.layer = Some(layer);
        if edited {
            self.refresh_filter();
        }
    }
    pub(super) fn queue_feedback(&mut self, next: bool, count: usize) {
        self.queue_notice = Some(QueueNotice {
            revision: self.player.revision(),
            next,
            count,
        });
    }

    pub(super) fn apply_tracks(&mut self, playlist: Option<u16>, next: bool) {
        let (tracks, from_playback) = if playlist.is_some() {
            let Some(picker) = self.playlist_selection.take() else {
                return;
            };
            if picker.from_playback {
                (picker.playing.into_iter().collect(), true)
            } else {
                if picker.generation != self.nav.generation
                    || picker.selected != self.view().edit_tracks()
                {
                    self.notice = "Selection changed. Choose a playlist again".into();
                    return;
                }
                (picker.selected, false)
            }
        } else {
            (self.view().edit_tracks(), false)
        };
        if tracks.is_empty() {
            self.notice = "Select tracks first".into();
            return;
        }
        if !from_playback
            && let Some(page) = self.music_page()
            && tracks
                .iter()
                .any(|&id| !page.row(Item::Track(id)).is_some_and(|r| r.available))
        {
            self.notice = "Selection contains unavailable entries".into();
            return;
        }
        if let Some(index) = playlist {
            if let Some(lib) = &mut self.library {
                let Some(list) = lib.lists.get_mut(&index) else {
                    return;
                };
                let before = list.tracks.len();
                for &id in &tracks {
                    if !list.tracks.contains(&id) {
                        list.tracks.push(id);
                    }
                }
                let added = list.tracks.len() - before;
                self.notice = if added == 0 {
                    format!("Already in {}", list.name)
                } else {
                    format!("Added {added} to {}", list.name)
                };
                if !from_playback && added > 0 {
                    self.finish_list_action();
                    self.clear_added_marks(&tracks);
                }
                self.refresh_library();
                return;
            }
            if let Some(page) = self.destination_page() {
                if let Some(collection) = page.key
                    && page.row(Item::Playlist(index)).is_some()
                {
                    self.music_request(MusicRequest::Add {
                        collection,
                        index,
                        tracks,
                        from_playback,
                    });
                }
                return;
            }
            let id = usize::from(index);
            let added = self.nav.add_to_playlist(id, &tracks);
            if added > 0 && !from_playback {
                self.finish_list_action();
            }
            self.notice = if added == 0 {
                format!("Already in {}", PLAYLISTS[id])
            } else {
                format!(
                    "Added {added} to {} ({})",
                    PLAYLISTS[id],
                    self.destination_scope()
                )
            };
        } else if self.player.insert(&tracks, next) {
            self.queue_feedback(next, tracks.len());
            self.finish_list_action();
        } else {
            self.notice = "Queue limit reached".into();
            return;
        }
        if !from_playback {
            self.clear_added_marks(&tracks);
        }
    }

    pub(super) fn clear_added_marks(&mut self, tracks: &[u16]) {
        self.nav.view.matching_only = false;
        for t in tracks {
            self.nav.view.marks.remove(t);
        }
    }
}
