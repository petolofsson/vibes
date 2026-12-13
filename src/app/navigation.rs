use super::*;

impl App {
    pub(super) fn move_cursor(&mut self, a: Action, count: usize) {
        let page = self.page();
        if self.music.is_some() && matches!(a, PageUp | PageDown) {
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
                let v = &mut self.nav.view;
                if v.selected() == Some(Item::More) && matches!(a, Down | PageDown) {
                    self.request(Read::More);
                    return;
                }
                v.cursor = moved(v.cursor, v.rows.len());
                v.ensure_visible(page);
            }
            Pane::Comments if self.conversation.open => {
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

    pub(crate) fn browse_title(&self, index: usize) -> String {
        if self.music.is_some() {
            return self.music_browse_title(index);
        }
        let action = self.sidebar()[index];
        match index {
            _ if action == Queue => format!("Queue   {:>3}", self.player.queue().len()),
            _ if action == RevokeAccess => "Account".into(),
            0 if self.is_local() => "Local files".into(),
            3..=5 => PLAYLISTS[index - 3].into(),
            _ => action.label().into(),
        }
    }

    pub(crate) fn at_playlists(&self) -> bool {
        matches!(self.view().route, Route::Playlists | Route::Shelf(_, None))
            || self.music_page().is_some_and(|page| page.playlist_index())
    }

    pub(super) fn sync_sidebar(&mut self) {
        let action = match self.view().route {
            Route::Music(ref page) => {
                if let Some(action) = page.mix
                    && let Some(index) = (0..self.browse_len())
                        .find(|&i| self.browse_entry(i) == Some(browse::Entry::Command(action)))
                {
                    self.browse = index;
                }
                return;
            }
            Route::Home | Route::Local(_) => Home,
            Route::Library => Library,
            Route::Playlists | Route::Shelf(_, None) => Playlists,
            Route::Search(_) => Filter,
            Route::Mix {
                station, discovery, ..
            } => {
                if discovery {
                    Discovery
                } else if station {
                    Radio
                } else {
                    Recommendations
                }
            }
            Route::Collection(Item::Playlist(i)) | Route::Shelf(_, Some(i)) => {
                self.browse = 3 + i as usize;
                return;
            }
            _ => return,
        };
        self.browse = self
            .sidebar()
            .iter()
            .position(|&a| a == action)
            .unwrap_or_default();
    }
    pub(super) fn push(&mut self, route: Route) {
        let route = match (self.view().route.names(), route) {
            (Some(names), Route::Home) => Route::Local(names.clone()),
            (Some(names), Route::Playlists) => Route::Shelf(names.clone(), None),
            (Some(names), Route::Collection(Item::Playlist(id))) => {
                Route::Shelf(names.clone(), Some(id))
            }
            (_, route) => route,
        };
        if !matches!(route, Route::Local(_)) || self.view().route != route {
            self.nav.push(route);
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
        if self.music.is_some() && self.player.status.failed() && at == self.player.current() {
            // Same retry as the play button. A different occurrence starts at zero.
            self.player.toggle();
        } else {
            self.player.play(at);
        }
    }

    pub(super) fn play_track(&mut self, id: u16) {
        if let Some(at) = self.player.queue().iter().position(|e| e.track.get() == id) {
            self.open_entry(at)
        } else if self.player.append(&[id]) {
            self.player.play(self.player.queue().len() - 1)
        } else {
            self.notice = "Queue limit reached".into()
        }
        self.lyric = None;
    }
    pub(super) fn open(&mut self) {
        match self.focus {
            Pane::Browse if self.music.is_some() => self.open_browse_entry(),
            Pane::Browse => match self.browse {
                3..=5 => self.push(Route::Collection(Item::Playlist(self.browse as u16 - 3))),
                n => self.action(self.sidebar()[n]),
            },
            Pane::List => match self.view().selected() {
                Some(Item::More) => self.request(Read::More),
                Some(Item::Track(id)) => self.play_track(id),
                Some(item) => self.push(Route::Collection(item)),
                None => self.notice = "No selection".into(),
            },
            Pane::Comments => self.action(WriteComment),
            Pane::Related if !self.external_music() => self.enqueue_related(),
            Pane::Related => {
                if let Some(Item::Track(id)) = self.related().get(self.side_cursor).copied() {
                    self.music_request(MusicRequest::External(id));
                }
            }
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
    pub(super) fn cycle(&mut self, reverse: bool) {
        if !(self.split() || self.sidebar_fits() && self.rail) {
            self.focus = Pane::List;
            return;
        }
        let mut panes = vec![Pane::List];
        if self.split() && self.context != Pane::List {
            panes.push(self.context)
        }
        if self.sidebar_fits() && self.rail {
            panes.push(Pane::Browse)
        }
        let n = panes.iter().position(|p| *p == self.focus).unwrap_or(0);
        self.focus = panes[(n + if reverse { panes.len() - 1 } else { 1 }) % panes.len()];
    }

    pub(super) fn dismiss_context(&mut self) {
        (self.focus, self.context) = self.owner.take().unwrap_or((Pane::List, self.context));
    }
}
