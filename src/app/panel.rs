//! Freeze menu choices while a background load or song change is in flight.
use super::*;
use crate::{
    library::{MAX_LISTS, Playlist},
    navigation::SortBy,
};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct MenuPanel {
    pub(crate) title: String,
    pub(crate) rows: Vec<(String, Choice)>,
    generation: u64,
    selection: Option<Item>,
    tracks: Vec<u16>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Choice {
    Run(Action),
    Settings,
    LikedSongs,
    ListeningHistory,
    Adjust(Setting),
    ConfirmClearListening,
    ClearListening,
    SortMenu,
    Order(Option<SortBy>),
    Name(Option<u16>),
    ConfirmDelete(u16),
    Delete(u16),
    RemoveEntry(usize, u16),
    ShareSong(u16),
    ConfirmRemove(u16, u16),
    RemoveSong(u16, u16),
    Like(u16),
    Favourite(u16),
    Rate(u16),
    Stars(u16, u8),
    History,
    Stats,
    ConfirmClear,
    Clear,
    Dismiss,
    Listen(u16),
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Setting {
    Theme,
    Timer,
    Speed,
    Normalize,
    Quality,
    Record,
    SaveQueue,
    RecordHistory,
}

fn on(value: bool) -> &'static str {
    if value { "On" } else { "Off" }
}
impl App {
    fn panel(&mut self, title: impl Into<String>, rows: Vec<(String, Choice)>) {
        self.show_panel(title, rows, vec![]);
    }

    fn show_panel(
        &mut self,
        title: impl Into<String>,
        rows: Vec<(String, Choice)>,
        tracks: Vec<u16>,
    ) {
        self.layer = Some(Layer::Panel(
            MenuPanel {
                title: title.into(),
                rows,
                generation: self.nav.generation,
                selection: self.view().selected(),
                tracks,
            },
            0,
        ));
    }
    fn menu_action_available(&self, action: Action) -> bool {
        // Enter is handled separately from configurable commands in App::allowed.
        if action == Open {
            self.focus == Pane::List && matches!(self.view().selected(), Some(Item::Track(_)))
        } else {
            self.allowed(action)
        }
    }

    pub(super) fn open_menu(&mut self) {
        use Choice::*;
        let mut rows = vec![];
        let mut tracks = vec![];
        let mut title = "MENU".to_string();
        if self.focus == Pane::List {
            if let Some(Item::Track(id)) = self.view().selected() {
                title = format!("SONG   /   {}", self.title_of(Item::Track(id)));
                tracks = self.view().edit_tracks();
                let marked = tracks.len();
                for (a, text) in [
                    (
                        Open,
                        if self.external_music() {
                            "Open"
                        } else {
                            "Play"
                        },
                    ),
                    (PlayNext, "Play next"),
                    (Append, "Append to queue"),
                    (AddSelection, "Add to playlist"),
                ] {
                    if self.menu_action_available(a) {
                        let label = if a != Open && marked > 0 {
                            format!("{text}   /   {marked} marked")
                        } else {
                            text.into()
                        };
                        rows.push((label, Run(a)));
                    }
                }
                if !self.is_spotify()
                    && self
                        .music_page()
                        .and_then(|p| p.row(Item::Track(id)))
                        .is_some_and(|r| r.available)
                {
                    rows.push(("Share   /   Copy song link".into(), ShareSong(id)));
                }
                if self.public_comments()
                    && !self.is_spotify()
                    && let Some(page) = self.music_page()
                    && page.collection.is_some()
                    && page.mix.is_none()
                    && let Some(key) = page.key
                {
                    rows.push(("Remove from playlist".into(), RemoveEntry(key, id)));
                }
                if let Some(lib) = &self.library {
                    rows.push((
                        format!("Liked   /   {}", on(lib.likes.contains(&id))),
                        Like(id),
                    ));
                    rows.push((
                        format!("Favourite   /   {}", on(lib.favourites.contains(&id))),
                        Favourite(id),
                    ));
                    rows.push((
                        format!(
                            "Rating   /   {}",
                            lib.ratings
                                .get(&id)
                                .map_or_else(|| "None".into(), |r| format!("{r} of 5"))
                        ),
                        Rate(id),
                    ));
                    if let Route::Shelf(_, Some(list)) = self.view().route
                        && lib.lists.contains_key(&list)
                    {
                        rows.push(("Remove from playlist".into(), ConfirmRemove(list, id)));
                    }
                }
            }
            if self.allowed(Sort) {
                rows.push(("Sort by".into(), SortMenu));
            }
        }
        if let Some(lib) = &self.library {
            rows.push(("Local library and playlists".into(), Run(Playlists)));
            rows.push(("New playlist".into(), Name(None)));
            let id = match self.view().route {
                Route::Shelf(_, Some(id)) => Some(id),
                Route::Shelf(_, None) => match self.view().selected() {
                    Some(Item::Playlist(id)) => Some(id),
                    _ => None,
                },
                _ => None,
            };
            if let Some(id) = id
                && let Some(list) = lib.lists.get(&id)
            {
                rows.push((format!("Rename   /   {}", list.name), Name(Some(id))));
                rows.push((format!("Delete   /   {}", list.name), ConfirmDelete(id)));
            }
            rows.push(("Listening history".into(), History));
            rows.push(("Listening statistics".into(), Stats));
        }
        if let Some(music) = &self.music {
            if music.likes {
                rows.push(("Liked Songs   /   YouTube Music".into(), LikedSongs));
            }
            if music.listening.is_some() {
                rows.push((
                    "Listening history   /   This device".into(),
                    ListeningHistory,
                ));
            }
        }
        rows.push(("Settings".into(), Settings));
        rows.push(("Keyboard help".into(), Run(Help)));
        self.show_panel(title, rows, tracks);
    }
    fn settings(&mut self) {
        use Choice::*;
        let row = |label: &str, setting| (label.into(), Adjust(setting));
        let mut rows = vec![row("Theme", Setting::Theme)];
        if !self.external_music() {
            rows.push(row("Sleep timer", Setting::Timer));
            if self.player.status != crate::playback::Status::Demo && !self.is_spotify() {
                rows.push(row("Speed", Setting::Speed));
                rows.push(row("Volume normalization", Setting::Normalize));
                if self.music.is_some() {
                    rows.push(row("Quality", Setting::Quality));
                }
            }
        }
        if let Some(lib) = &self.library {
            rows.push(row("Record history", Setting::Record));
            if !lib.history.is_empty() {
                rows.push(("Clear listening history".into(), ConfirmClear));
            }
        }
        if let Some(options) = self.music.as_ref().and_then(|music| music.listening) {
            rows.push(row("Save queue on device", Setting::SaveQueue));
            rows.push(row("Record history on device", Setting::RecordHistory));
            if options.history {
                rows.push(("Clear listening history".into(), ConfirmClearListening));
            }
        }
        if self.supported(Reload) {
            rows.push(("Reload configuration".into(), Run(Reload)));
        }
        self.panel("SETTINGS", rows);
    }

    fn sleep_minutes(&self) -> u64 {
        self.sleep.map_or(0, |deadline| {
            deadline
                .saturating_duration_since(Instant::now())
                .as_secs()
                .div_ceil(60)
        })
    }

    // Freeze the menu targets, but read values live as timers and device options change.
    pub(crate) fn setting_value(&self, setting: Setting) -> String {
        match setting {
            Setting::Theme => self.theme().name(self.config.ui.plain).into(),
            Setting::Timer => match self.sleep_minutes() {
                0 => "Off".into(),
                n => format!("{n} min"),
            },
            Setting::Speed => format!("{}%", self.player.speed),
            Setting::Normalize => on(self.player.normalize).into(),
            Setting::Quality => if self.data_saver {
                "Data saver"
            } else {
                "Best"
            }
            .into(),
            Setting::Record => on(self.library.as_ref().is_some_and(|lib| lib.record)).into(),
            Setting::SaveQueue | Setting::RecordHistory => {
                let Some(options) = self.music.as_ref().and_then(|music| music.listening) else {
                    return "Unavailable".into();
                };
                on(if matches!(setting, Setting::SaveQueue) {
                    options.queue
                } else {
                    options.record
                })
                .into()
            }
        }
    }

    fn cycle_setting(&mut self, setting: Setting) {
        match setting {
            Setting::Theme => {
                let ui = &mut self.config.ui;
                let choices = Theme::choices();
                ui.theme = choices[(ui.theme as usize + 1) % choices.len()];
            }
            Setting::Timer => {
                let current = self.sleep_minutes();
                let next = [5, 15, 30, 45, 60, 90].into_iter().find(|&n| n > current);
                self.sleep = next.map(|n| Instant::now() + Duration::from_secs(n * 60));
                self.notice =
                    next.map_or_else(|| "Timer off".into(), |n| format!("Pausing in {n} minutes"));
            }
            Setting::Speed => {
                let speeds = [50, 75, 90, 100, 110, 125, 150, 175, 200];
                self.player.speed = speeds
                    .into_iter()
                    .find(|&n| n > self.player.speed)
                    .unwrap_or(speeds[0]);
                self.notice = format!("Speed {}%", self.player.speed);
            }
            Setting::Normalize => self.player.normalize = !self.player.normalize,
            Setting::Quality => {
                self.data_saver = !self.data_saver;
                self.notice = "Quality applies on the next song".into();
            }
            Setting::Record => {
                if let Some(lib) = &mut self.library {
                    lib.record = !lib.record;
                }
            }
            Setting::SaveQueue | Setting::RecordHistory => {
                if let Some(options) = self.music.as_ref().and_then(|music| music.listening) {
                    self.music_request(if matches!(setting, Setting::SaveQueue) {
                        MusicRequest::SaveQueue(!options.queue)
                    } else {
                        MusicRequest::RecordHistory(!options.record)
                    });
                }
            }
        }
    }

    pub fn expire_sleep(&mut self, now: Instant) {
        if self.sleep.is_some_and(|t| t <= now) {
            self.sleep = None;
            if self.music.is_some() && self.player.intent().stopped {
                // Invalidate a pending playlist or radio resume after the last song.
                self.player.stop();
            } else {
                self.player.paused = true;
            }
            self.notice = "Sleep timer finished".into();
        }
    }
    pub(super) fn name_playlist(&mut self, id: Option<u16>, text: &str) -> bool {
        let Some(lib) = &mut self.library else {
            return true;
        };
        let name = text.trim();
        if !crate::library::Library::valid_name(name)
            || lib
                .titles()
                .iter()
                .any(|(&key, n)| Some(key) != id && n.to_lowercase() == name.to_lowercase())
        {
            self.notice = "Use a unique playlist name with 1 to 60 characters".into();
            return false;
        }
        let Some(key) = id.or_else(|| (0..MAX_LISTS).find(|i| !lib.lists.contains_key(i))) else {
            self.notice = "Playlist limit reached".into();
            return false;
        };
        lib.lists.entry(key).or_insert_with(Playlist::default).name = name.into();
        self.refresh_library();
        self.notice = format!("Saved {name}");
        if self.playlist_selection.is_some() {
            self.apply_tracks(Some(key), false);
        }
        true
    }
    fn confirm(&mut self, title: String, verb: &str, choice: Choice) {
        self.panel(
            title,
            vec![("Cancel".into(), Choice::Dismiss), (verb.into(), choice)],
        );
    }
    pub(super) fn choose(&mut self, panel: MenuPanel, n: usize) {
        use Choice::*;
        let Some(&(_, choice)) = panel.rows.get(n) else {
            return;
        };
        if let Run(Reload) = choice {
            self.action(Reload);
            self.layer = Some(Layer::Panel(panel, n));
            return;
        }
        let group_changed = matches!(choice, Run(PlayNext | Append | AddSelection))
            && panel.tracks != self.view().edit_tracks();
        if group_changed
            || matches!(choice, Run(_) | RemoveEntry(..) | ShareSong(_))
                && (panel.generation != self.nav.generation
                    || panel.selection != self.view().selected())
        {
            self.notice = "Selection changed. Reopen menu".into();
            return;
        }
        if let Run(action) = choice {
            if self.menu_action_available(action) {
                self.action(action);
            }
            return;
        }
        match choice {
            ShareSong(id) => self.music_request(MusicRequest::ShareLink(id)),
            RemoveEntry(page, track) => {
                self.music_request(MusicRequest::RemoveEntry { page, track })
            }
            Settings => self.settings(),
            LikedSongs => self.music_request(MusicRequest::LikedSongs),
            ListeningHistory => self.music_request(MusicRequest::ListeningHistory),
            Adjust(setting) => {
                self.cycle_setting(setting);
                self.layer = Some(Layer::Panel(panel, n));
            }
            ConfirmClearListening => self.confirm(
                "Clear history on this device?".into(),
                "Clear history",
                ClearListening,
            ),
            ClearListening => self.music_request(MusicRequest::ClearHistory),
            SortMenu => {
                let mut rows = vec![
                    ("Original order".into(), Order(None)),
                    ("Title".into(), Order(Some(SortBy::Title))),
                ];
                let view = self.view();
                let mut available = [false; 3];
                for &item in &view.rows {
                    if !matches!(item, Item::Track(_)) {
                        continue;
                    }
                    if let Some(page) = self.music_page() {
                        if let Some(row) = page.row(item) {
                            available[0] |= row.channel.as_ref().is_some_and(|s| !s.is_empty());
                            available[2] |= row.duration.is_some();
                        }
                    } else if self.is_local() {
                        if let Some(tag) = view.tag(item) {
                            available[0] |= !tag.artist.is_empty();
                            available[1] |= !tag.album.is_empty();
                            available[2] |= tag.duration.is_some();
                        }
                    } else {
                        available = [true; 3];
                        break;
                    }
                }
                let fields = [
                    ("Artist", SortBy::Artist),
                    ("Album", SortBy::Album),
                    ("Duration", SortBy::Duration),
                ];
                for ((name, order), enabled) in fields.into_iter().zip(available) {
                    if enabled {
                        rows.push((name.into(), Order(Some(order))));
                    }
                }
                self.panel("SORT BY", rows);
            }
            Order(by) => {
                self.nav.view.set_sort(by);
                self.nav.view.ensure_visible(self.page());
            }
            Dismiss => {}
            _ => self.library_choice(choice),
        }
    }
    fn library_choice(&mut self, choice: Choice) {
        use Choice::*;
        let Some(lib) = &mut self.library else { return };
        match choice {
            Name(id) => {
                let text = id
                    .and_then(|id| lib.lists.get(&id))
                    .map(|l| l.name.clone())
                    .unwrap_or_default();
                self.layer = Some(Layer::Edit(Editor::PlaylistName(id), text, 0));
                return;
            }
            ConfirmDelete(id) => {
                let Some(list) = lib.lists.get(&id) else {
                    return;
                };
                let title = format!("DELETE PLAYLIST   /   {}", list.name);
                self.confirm(title, "Delete playlist", Delete(id));
                return;
            }
            Delete(id) => {
                lib.lists.remove(&id);
                self.nav
                    .parents
                    .retain(|v| !matches!(v.route,Route::Shelf(_,Some(key)) if key==id));
                if matches!(self.view().route,Route::Shelf(_,Some(key)) if key==id) {
                    self.push(Route::Playlists);
                    self.nav.parents.pop();
                }
                self.notice = "Playlist deleted. Files kept".into();
            }
            ConfirmRemove(list, id) => {
                self.confirm(
                    format!("REMOVE   /   {}", self.title_of(Item::Track(id))),
                    "Remove from playlist",
                    RemoveSong(list, id),
                );
                return;
            }
            RemoveSong(list, id) => {
                if let Some(p) = lib.lists.get_mut(&list) {
                    p.tracks.retain(|&s| s != id);
                }
            }
            Like(id) | Favourite(id) => {
                let set = if matches!(choice, Like(_)) {
                    &mut lib.likes
                } else {
                    &mut lib.favourites
                };
                if !set.insert(id) {
                    set.remove(&id);
                }
            }
            Rate(id) => {
                self.panel(
                    "RATING",
                    (0..=5)
                        .map(|n| {
                            (
                                if n == 0 {
                                    "No rating".into()
                                } else {
                                    format!("{n} of 5")
                                },
                                Stars(id, n),
                            )
                        })
                        .collect(),
                );
                return;
            }
            Stars(id, n) => {
                if n == 0 {
                    lib.ratings.remove(&id);
                } else {
                    lib.ratings.insert(id, n);
                }
            }
            History | Stats => {
                let mut rows = vec![];
                let title = if matches!(choice, Stats) {
                    let counts = lib.counts();
                    for id in lib.songs(crate::library::TOP) {
                        rows.push((
                            format!(
                                "{} {}   /   {}",
                                counts[&id],
                                if counts[&id] == 1 { "play" } else { "plays" },
                                self.nav.view.title_of(Item::Track(id))
                            ),
                            Listen(id),
                        ));
                    }
                    let plays = lib.history.len();
                    let songs = counts.len();
                    format!(
                        "{plays} {}   /   {songs} {}",
                        if plays == 1 { "PLAY" } else { "PLAYS" },
                        if songs == 1 { "SONG" } else { "SONGS" }
                    )
                } else {
                    for &(id, time) in lib.history.iter().rev() {
                        let age = std::time::SystemTime::UNIX_EPOCH
                            .elapsed()
                            .unwrap_or_default()
                            .as_secs()
                            .saturating_sub(time);
                        let ago = match age {
                            0..60 => "Just now".into(),
                            60..3600 => format!("{}m ago", age / 60),
                            3600..86400 => format!("{}h ago", age / 3600),
                            _ => format!("{}d ago", age / 86400),
                        };
                        rows.push((
                            format!("{ago}   /   {}", self.nav.view.title_of(Item::Track(id))),
                            Listen(id),
                        ));
                    }
                    "HISTORY   /   NEWEST FIRST".into()
                };
                if rows.is_empty() {
                    rows.push(("No plays yet   /   Settings".into(), Settings));
                }
                self.panel(title, rows);
                return;
            }
            Listen(id) => {
                self.play_track(id);
                return;
            }
            ConfirmClear => {
                self.confirm(
                    "CLEAR HISTORY AND STATISTICS?".into(),
                    "Clear history",
                    Clear,
                );
                return;
            }
            Clear => lib.history.clear(),
            _ => return,
        }
        if matches!(choice, Like(_) | Favourite(_) | Stars(..) | RemoveSong(..)) {
            self.finish_list_action();
        }
        self.refresh_library();
    }
}
