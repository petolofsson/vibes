use super::*;

impl App {
    pub(super) fn move_cursor(&mut self, a: Action, count: usize) {
        let page = self.page();
        let filtering = self.filtering_list();
        if self.music.is_some() && !filtering && matches!(a, PageUp | PageDown) {
            return;
        }
        let step = if matches!(a, PageUp | PageDown) {
            page * count
        } else {
            count
        };
        let moved = |at: usize, len: usize| {
            let end = len.saturating_sub(1);
            match a {
                First => 0,
                Last => end,
                Up | PageUp => at.saturating_sub(step),
                _ => at.saturating_add(step).min(end),
            }
        };
        match self.focus {
            Pane::Browse => self.browse = moved(self.browse, self.browse_len()),
            Pane::List => {
                let v = self.list_view_mut();
                if !filtering && v.selected() == Some(Item::More) && matches!(a, Down | PageDown) {
                    self.request(Read::More);
                    return;
                }
                v.cursor = moved(v.cursor, v.rows.len());
                v.ensure_visible(page);
            }
            Pane::Comments if self.conversation.open => {
                self.conversation.anchor = None;
                self.conversation.offset = moved(self.conversation.offset, self.thread_limit() + 1)
            }
            Pane::Comments => self.side_cursor = moved(self.side_cursor, self.notes().count()),
            Pane::Related => self.side_cursor = moved(self.side_cursor, self.related().len()),
            Pane::Queue => self.queue_cursor = moved(self.queue_cursor, self.player.queue().len()),
            Pane::Lyrics => {
                if let Some(s) = self.sheet() {
                    self.lyric = Some(moved(self.line(), s.lines.len()))
                }
            }
        }
    }

    pub(crate) fn at_playlists(&self) -> bool {
        matches!(self.view().route, Route::Playlists | Route::Shelf(_, None))
            || self.music_page().is_some_and(|page| page.playlist_index())
    }

    pub(super) fn sync_sidebar(&mut self) {
        use browse::Entry::{Command, Playlist};
        let entry = match self.view().route {
            Route::Music(ref page) => {
                let Some(action) = page.mix else { return };
                Command(action)
            }
            Route::Home | Route::Local(_) => Command(Home),
            Route::Library => Command(Library),
            Route::Playlists | Route::Shelf(_, None) => Command(Playlists),
            Route::Search(_) => Command(Filter),
            Route::Mix {
                station, discovery, ..
            } => Command(if discovery {
                Discovery
            } else if station {
                Radio
            } else {
                Recommendations
            }),
            Route::Collection(Item::Playlist(id)) | Route::Shelf(_, Some(id)) => Playlist(id),
            _ => return,
        };
        if let Some(index) = self.browse_entries().iter().position(|&row| row == entry) {
            self.browse = index;
        } else if self.music.is_none() {
            self.browse = 0;
        }
    }
    pub(super) fn push(&mut self, route: Route) {
        // Wait for the playlist to open before saving the parent for Back.
        // A cancelled or failed request should leave the matches intact.
        let opens_playlist = match &route {
            Route::Collection(Item::Playlist(_)) => true,
            Route::Music(page) => page.collection.is_some(),
            _ => false,
        };
        if opens_playlist && self.at_playlists() {
            self.finish_list_action();
        }
        let route = match (self.view().route.names(), route) {
            (Some(names), Route::Home) => Route::Local(names.clone()),
            (Some(names), Route::Playlists) => Route::Shelf(names.clone(), None),
            (Some(names), Route::Collection(Item::Playlist(id))) => {
                Route::Shelf(names.clone(), Some(id))
            }
            (_, route) => route,
        };
        if !matches!(route, Route::Local(_)) || self.view().route != route {
            let mut view = View::new(route);
            view.tags = self.view().tags.clone();
            if let Some(lib) = &self.library {
                view.sync_library(lib);
            }
            self.nav.push_view(view);
        }
        self.sync_sidebar();
        self.focus = Pane::List;
    }
    pub(super) fn mix(&mut self, action: Action) {
        let station = action == Radio;
        let discovery = action == Discovery;
        let mut seed = self.player.playing().track.get();
        if (station || seed == 0)
            && self.focus == Pane::List
            && let Some(Item::Track(id)) = self.view().selected()
        {
            seed = id
        }
        if seed == 0 {
            self.notice = "Select a track first".into();
            return;
        }
        let local = self.view().route.names().cloned();
        let mut rows = self.mixes.get(seed, station || discovery, local.as_deref());
        if discovery {
            let items: Vec<_> = rows
                .iter()
                .rev()
                .copied()
                .filter(|&i| {
                    i != Item::Track(seed)
                        && !self
                            .player
                            .queue()
                            .iter()
                            .any(|e| i == Item::Track(e.track.get()))
                })
                .collect();
            rows = if items.is_empty() {
                rows.iter()
                    .rev()
                    .copied()
                    .filter(|&i| i != Item::Track(seed))
                    .collect()
            } else {
                items.into()
            };
        }
        if rows.is_empty() {
            self.notice = "Open more tracks for recommendations".into();
            return;
        }
        self.push(Route::Mix {
            seed,
            station,
            discovery,
            rows,
            local,
        });
        if station {
            let v = &mut self.nav.view;
            v.marks = v
                .rows
                .iter()
                .filter_map(|i| {
                    if let Item::Track(id) = i {
                        Some(*id)
                    } else {
                        None
                    }
                })
                .collect();
        }
    }
    fn open_entry(&mut self, at: usize) {
        use crate::playback::Status;
        if self.music.is_some() && at == self.player.current() {
            if self.player.status.failed() {
                // Same retry as the play button. A different occurrence starts at zero.
                self.player.toggle();
                return;
            }
            // Repeated clicks or Enter during startup must keep the in-flight lookup.
            if !self.player.paused
                && self.player.seconds == 0
                && matches!(self.player.status, Status::Loading | Status::Buffering(_))
            {
                return;
            }
        }
        self.player.play(at);
    }

    pub(super) fn finish_list_action(&mut self) {
        if !self.view().filter.is_empty() {
            self.nav.view.finish_filter();
            self.nav.view.ensure_visible(self.page());
        }
    }

    pub(super) fn play_track(&mut self, id: u16) {
        if let Some(at) = self.player.queue().iter().position(|e| e.track.get() == id) {
            self.open_entry(at)
        } else if self.player.append(&[id]) {
            self.player.play(self.player.queue().len() - 1)
        } else {
            self.notice = "Queue limit reached".into();
            return;
        }
        self.finish_list_action();
        self.lyric = None;
    }
    fn open_related(&mut self) {
        let Some(&Item::Track(id)) = self.related().get(self.side_cursor) else {
            return;
        };
        if self.external_music() {
            self.music_request(MusicRequest::External(id));
            return;
        }
        let at = if let Some(at) = self.queued_related() {
            at
        } else {
            // Keep the remaining songs after this recommendation.
            let next = (self.player.current() + 1).min(self.player.queue().len());
            if !self.player.insert(&[id], true) {
                self.notice = "Queue limit reached".into();
                return;
            }
            next
        };
        self.open_entry(at);
        self.queue_cursor = at;
        self.lyric = None;
    }

    pub(super) fn open(&mut self) {
        match self.focus {
            Pane::Browse => self.open_browse_entry(),
            Pane::List => match self.view().selected() {
                Some(Item::More) => self.request(Read::More),
                Some(Item::Track(id)) => self.play_track(id),
                Some(item) => self.push(Route::Collection(item)),
                None => self.notice = "No selection".into(),
            },
            Pane::Comments => self.action(WriteComment),
            Pane::Related => self.open_related(),
            Pane::Lyrics => {
                if let Some(when) = self
                    .sheet()
                    .and_then(|s| s.lines.get(self.line()))
                    .and_then(|l| l.0)
                {
                    self.seek(when);
                    self.lyric = None;
                }
            }
            Pane::Queue => {
                self.open_entry(self.queue_cursor);
                self.lyric = None
            }
        }
    }
    pub(super) fn move_focus(&mut self, left: bool) {
        // An outward step must also preserve the pane that Esc returns to.
        self.focus = match (self.focus, left) {
            (Pane::List, true) => Pane::Browse,
            (Pane::List, false) => self.context,
            (Pane::Browse, true) => return,
            (Pane::Browse, false) | (_, true) => Pane::List,
            (_, false) => return,
        };
        self.owner = None;
        if self.focus == self.context {
            self.refresh_side();
        }
    }

    pub(super) fn toggle_focus(&mut self, pane: Pane) {
        self.focus = if self.focus == pane { Pane::List } else { pane };
        if self.focus == self.context {
            self.refresh_side();
        }
    }

    pub(super) fn dismiss_context(&mut self) {
        self.focus = self.owner.take().unwrap_or(Pane::List);
    }
}
