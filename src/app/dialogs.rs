use super::*;

use std::borrow::Cow;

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
    revision: u64,
    query: String,
    indices: Vec<usize>,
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

    // Refresh on edits only. Redrawing must never mutate the projection.
    pub(super) fn refresh_queue_filter(&mut self) {
        let Some(Layer::Edit(Editor::PaneFilter, text, _)) = &self.layer else {
            self.queue_filter = None;
            return;
        };
        self.queue_filter = (self.focus == Pane::Queue && !text.trim().is_empty()).then(|| {
            let query = text.trim().to_lowercase();
            QueueFilter {
                revision: self.player.revision(),
                indices: self.queue_indices(&query),
                query,
            }
        });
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
        if self.is_local() || self.music_page().is_some() {
            "session only"
        } else {
            "demo only"
        }
    }
    pub(crate) fn destination_name(&self, index: usize) -> &str {
        if let Some(page) = self.destination_page() {
            return page.rows.get(index).map_or("", |row| row.title.as_str());
        }
        PLAYLISTS[index]
    }

    pub(super) fn modal(&mut self, event: KeyEvent, action: Option<Action>) {
        let Some(mut layer) = self.layer.take() else {
            return;
        };
        let mut edited = false;
        let key = chord(event).unwrap_or_default();
        if let Layer::ConfirmQuit(previous) = &mut layer {
            match action {
                Some(Open) => self.quit = true,
                Some(Cancel) => self.layer = previous.take().map(|layer| *layer),
                _ => self.layer = Some(layer),
            }
            return;
        }
        let delta = match action {
            Some(Cancel) => {
                self.queue_filter = None;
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
        let enter = action == Some(Open);
        if self.small() && enter {
            self.layer = Some(layer);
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
                        Editor::Filter => self.nav.view.filter(text.clone()),
                        Editor::Destination => {
                            if let Some(&id) = self.playlist_matches(text).get(*n) {
                                self.preview(Some(usize::from(id)), false);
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
                    && (matches!(key.as_str(), "Home" | "End") || delta != 0)
                {
                    let end = if matches!(kind, Editor::Destination) {
                        self.playlist_matches(text).len()
                    } else {
                        self.pane_matches(text).len()
                    }
                    .saturating_sub(1);
                    *n = match key.as_str() {
                        "Home" => 0,
                        "End" => end,
                        _ => n.saturating_add_signed(delta).min(end),
                    };
                } else if key == "Backspace" {
                    edited = true;
                    text.truncate(
                        text.grapheme_indices(true)
                            .next_back()
                            .map_or(0, |(i, _)| i),
                    );
                    *n = 0;
                } else if let KeyCode::Char(c) = event.code
                    && (event.modifiers - KeyModifiers::SHIFT).is_empty()
                {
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
            Layer::Help(n) => {
                if enter || action == Some(Help) {
                    return;
                }
                *n = n.saturating_add_signed(delta).min(self.help().count() - 1)
            }
            Layer::Playlists(n) => {
                if action == Some(Filter) {
                    self.layer = Some(Layer::Edit(Editor::Destination, String::new(), *n));
                    return;
                }
                if enter {
                    self.preview(Some(*n), false);
                    return;
                }
                let count = self
                    .destination_page()
                    .map_or(PLAYLISTS.len(), |page| page.rows.len());
                let end = count.saturating_sub(1);
                *n = match action {
                    Some(First) => 0,
                    Some(Last) => end,
                    _ => n.saturating_add_signed(delta).min(end),
                };
            }
            Layer::Themes(n) => {
                if enter {
                    self.config.ui.theme = Theme::ALL[*n];
                    self.config.ui.follow_terminal = false;
                    return;
                }
                *n = n.saturating_add_signed(delta).min(Theme::ALL.len() - 1)
            }
            Layer::Preview(p) => {
                if enter {
                    if p.choice != 0 {
                        self.confirm(p)
                    }
                    return;
                }
                let choices = if p.hidden > 0 && p.hidden < p.tracks.len() {
                    2
                } else {
                    1
                };
                p.choice = p.choice.saturating_add_signed(delta).min(choices);
            }
        }
        self.layer = Some(layer);
        if edited {
            self.refresh_queue_filter();
        }
    }
    pub(super) fn preview(&mut self, playlist: Option<usize>, next: bool) {
        let tracks = self.view().marked();
        if let Some(page) = self.music_page()
            && tracks
                .iter()
                .any(|&id| !page.row(Item::Track(id)).is_some_and(|r| r.available))
        {
            self.notice = "Selection contains unavailable entries".into();
            return;
        }
        let mut preview = Preview {
            tracks,
            hidden: self.view().hidden(),
            choice: 0,
            playlist,
            next,
            after: self.player.playing().id,
            revision: self.player.revision(),
            generation: self.nav.generation,
        };
        if preview.playlist.is_some() && preview.tracks.len() == 1 && preview.hidden == 0 {
            preview.choice = 1;
            self.confirm(&preview);
        } else {
            self.layer = Some(Layer::Preview(preview));
        }
    }
    fn confirm(&mut self, p: &Preview) {
        if (p.next && p.after != self.player.playing().id)
            || p.revision != self.player.revision()
            || p.generation != self.nav.generation
            || p.tracks != self.view().marked()
            || p.hidden != self.view().hidden()
        {
            self.notice = "Selection changed. Review again".into();
            return;
        }
        let tracks: Vec<_> = p
            .tracks
            .iter()
            .copied()
            .filter(|&t| p.choice == 1 || self.view().rows.contains(&Item::Track(t)))
            .collect();
        if let Some(id) = p.playlist {
            if let Some(page) = self.destination_page() {
                if let Some(collection) = page.key
                    && let Some(Item::Playlist(index)) = page.rows.get(id).map(|row| row.item)
                {
                    self.music_request(MusicRequest::Add {
                        collection,
                        index,
                        tracks,
                    });
                }
                return;
            }
            let added = self.nav.add_to_playlist(id, &tracks);
            self.notice = if added == 0 {
                format!("Already in {}", PLAYLISTS[id])
            } else {
                format!(
                    "Added {added} to {} ({})",
                    PLAYLISTS[id],
                    self.destination_scope()
                )
            };
        } else if self.player.insert(&tracks, p.next) {
            self.notice = format!(
                "Added {} - {} in queue - {} Undo",
                tracks.len(),
                self.player.queue().len(),
                self.config.format_key(self.config.keys.key(Undo))
            );
        } else {
            self.notice = "Queue limit reached".into();
            return;
        }
        for t in tracks {
            self.nav.view.marks.remove(&t);
        }
    }
}
