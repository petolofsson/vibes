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
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Choice {
    Run(Action),
    Settings,
    LikedSongs,
    ListeningHistory,
    SaveQueue(bool),
    RecordHistory(bool),
    ConfirmClearListening,
    ClearListening,
    Timer,
    Minutes(u64),
    Speed,
    Percent(u16),
    Normalize,
    Quality,
    SortMenu,
    Order(Option<SortBy>),
    Name(Option<u16>),
    ConfirmDelete(u16),
    Delete(u16),
    ConfirmRemove(u16, u16),
    RemoveSong(u16, u16),
    Like(u16),
    Favourite(u16),
    Rate(u16),
    Stars(u16, u8),
    Record,
    History,
    Stats,
    ConfirmClear,
    Clear,
    Dismiss,
    Listen(u16),
}
fn on(value: bool) -> &'static str {
    if value { "On" } else { "Off" }
}
impl App {
    fn panel(&mut self, title: impl Into<String>, rows: Vec<(String, Choice)>) {
        self.layer = Some(Layer::Panel(
            MenuPanel {
                title: title.into(),
                rows,
                generation: self.nav.generation,
                selection: self.view().selected(),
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
        let mut title = "MENU".to_string();
        if self.focus == Pane::List {
            if let Some(Item::Track(id)) = self.view().selected() {
                title = format!("SONG   /   {}", self.title_of(Item::Track(id)));
                let marked = self.view().marked_count();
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
        self.panel(title, rows);
    }
    fn settings(&mut self) {
        use Choice::*;
        let mut rows = vec![("Theme".into(), Run(Theme))];
        if !self.external_music() {
            let timer = self.sleep.map_or_else(
                || "Off".into(),
                |t| {
                    format!(
                        "{} min",
                        t.saturating_duration_since(Instant::now())
                            .as_secs()
                            .div_ceil(60)
                    )
                },
            );
            rows.push((format!("Sleep timer   /   {timer}"), Timer));
            if self.player.status != crate::playback::Status::Demo && !self.is_spotify() {
                rows.push((format!("Speed   /   {}%", self.player.speed), Speed));
                rows.push((
                    format!("Volume normalization   /   {}", on(self.player.normalize)),
                    Normalize,
                ));
                if self.music.is_some() {
                    rows.push((
                        format!(
                            "Quality   /   {}",
                            if self.data_saver {
                                "Data saver"
                            } else {
                                "Best"
                            }
                        ),
                        Quality,
                    ));
                }
            }
        }
        if let Some(lib) = &self.library {
            rows.push((format!("Record history   /   {}", on(lib.record)), Record));
            if !lib.history.is_empty() {
                rows.push(("Clear listening history".into(), ConfirmClear));
            }
        }
        if let Some(options) = self.music.as_ref().and_then(|music| music.listening) {
            rows.push((
                format!("Save queue on device   /   {}", on(options.queue)),
                SaveQueue(!options.queue),
            ));
            rows.push((
                format!("Record history on device   /   {}", on(options.record)),
                RecordHistory(!options.record),
            ));
            if options.history {
                rows.push(("Clear listening history".into(), ConfirmClearListening));
            }
        }
        if self.supported(Reload) {
            rows.push(("Reload configuration".into(), Run(Reload)));
        }
        self.panel("SETTINGS", rows);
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
    pub(super) fn choose(&mut self, panel: &MenuPanel, n: usize) {
        use Choice::*;
        let Some(&(_, choice)) = panel.rows.get(n) else {
            return;
        };
        if let Run(action) = choice {
            if panel.generation != self.nav.generation || panel.selection != self.view().selected()
            {
                self.notice = "Selection changed. Reopen menu".into();
                return;
            }
            if self.menu_action_available(action) {
                self.action(action);
            }
            return;
        }
        match choice {
            Settings => self.settings(),
            LikedSongs => self.music_request(MusicRequest::LikedSongs),
            ListeningHistory => self.music_request(MusicRequest::ListeningHistory),
            SaveQueue(on) => self.music_request(MusicRequest::SaveQueue(on)),
            RecordHistory(on) => self.music_request(MusicRequest::RecordHistory(on)),
            ConfirmClearListening => self.confirm(
                "Clear history on this device?".into(),
                "Clear history",
                ClearListening,
            ),
            ClearListening => self.music_request(MusicRequest::ClearHistory),
            Timer => self.panel(
                "PAUSE AFTER",
                [0, 5, 15, 30, 45, 60, 90]
                    .into_iter()
                    .map(|n| {
                        (
                            if n == 0 {
                                "Off".into()
                            } else {
                                format!("{n} minutes")
                            },
                            Minutes(n),
                        )
                    })
                    .collect(),
            ),
            Minutes(n) => {
                self.sleep = (n > 0).then(|| Instant::now() + Duration::from_secs(n * 60));
                self.notice = if n == 0 {
                    "Timer off".into()
                } else {
                    format!("Pausing in {n} minutes")
                };
            }
            Speed => self.panel(
                "SPEED",
                [50, 75, 90, 100, 110, 125, 150, 175, 200]
                    .into_iter()
                    .map(|n| (format!("{n}%"), Percent(n)))
                    .collect(),
            ),
            Percent(n) => {
                self.player.speed = n;
                self.notice = format!("Speed {n}%");
            }
            Normalize => {
                self.player.normalize = !self.player.normalize;
                self.settings();
            }
            Quality => {
                self.data_saver = !self.data_saver;
                self.notice = "Quality applies on the next song".into();
            }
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
            Record => {
                lib.record = !lib.record;
                self.settings();
                return;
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
