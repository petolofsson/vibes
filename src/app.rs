pub(crate) mod browse;
mod dialogs;
pub(crate) mod help;
pub use help::HelpState;
pub(crate) mod info;
pub use info::Comment;
mod input;
pub mod mouse;
pub mod music;
mod navigation;
pub mod panel;
mod visibility;
use crate::{
    actions::{
        Action::{self, *},
        chord,
    },
    clean,
    config::{Config, Theme},
    discovery::Mixes,
    lyrics::Sheet,
    navigation::{Navigation, Pane, Route, View},
    playback::Player,
    provider::{Item, PLAYLISTS, WINDOW},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use music::{Music, MusicRequest};
use unicode_segmentation::UnicodeSegmentation;

/// Smallest terminal with all workflows. Narrower listening views remain available.
pub const MIN_WIDTH: u16 = 40;
pub const MIN_HEIGHT: u16 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Filter,
    PaneFilter,
    Destination,
    PlaylistName(Option<u16>),
    Comment(u16),
    LyricFile(u16),
    MusicSearch,
}
#[derive(Debug)]
pub enum Layer {
    Edit(Editor, String, usize),
    ConfirmQuit(Option<Box<Layer>>),
    Playlists(usize),
    Help(HelpState),
    Themes(usize),
    Panel(panel::MenuPanel, usize),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Search(String),
    More,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    id: u64,
    generation: u64,
    kind: Read,
}
impl Request {
    #[must_use]
    pub fn resolve(&self, view: &View) -> View {
        match &self.kind {
            Read::Search(q) => View::new(Route::Search(q.clone())),
            Read::More => {
                let mut result = view.clone();
                result.more();
                result
            }
        }
    }
}

#[derive(Default, Debug)]
pub struct Prefix {
    pub(crate) count: usize,
    pub(crate) first: String,
    pub(crate) hinted: bool,
    started: u64,
}
impl Prefix {
    pub fn active(&self) -> bool {
        self.count > 0 || !self.first.is_empty()
    }
    #[must_use]
    pub fn wake(&self) -> Option<u64> {
        self.active()
            .then_some(self.started + if self.hinted { 1500 } else { 350 })
    }
}

/// Only arrow clicks change these preferences. Focus can temporarily reveal a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidebarPins {
    pub browse: bool,
    pub info: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct QueueNotice {
    pub revision: u64,
    pub next: bool,
    pub count: usize,
}

/// A background failure must survive the next navigation key.
#[derive(Debug)]
pub struct PlaylistError {
    pub message: String,
    pub until: std::time::Instant,
}

#[derive(Debug)]
pub struct App {
    pub config: Config,
    pub player: Player,
    pub sleep: Option<std::time::Instant>,
    pub data_saver: bool,
    pub library: Option<crate::library::Library>,
    pub nav: Navigation,
    pub focus: Pane,
    context: Pane,
    owner: Option<Pane>,
    pub pins: SidebarPins,
    pub(crate) browse: usize,
    pub queue_cursor: usize,
    target_revision: u64,
    queue_filter: Option<dialogs::QueueFilter>,
    filter_draft: Option<View>,
    playlist_selection: Option<dialogs::PlaylistPicker>,
    pub(crate) queue_notice: Option<QueueNotice>,
    pub lyric: Option<usize>,
    lyrics: Option<Sheet>,
    pub(crate) alternate: bool,
    mixes: Mixes,
    pub(crate) side_cursor: usize,
    related: Option<std::sync::Arc<[Item]>>,
    comments: std::collections::VecDeque<(u16, String)>,
    pub local_album: bool,
    radio_started: bool,
    pub(crate) conversation: info::Conversation,
    pub(crate) draft: Option<info::Draft>,
    side_track: u16,
    pub layer: Option<Layer>,
    pub prefix: Prefix,
    pub notice: String,
    pub playlist_error: Option<PlaylistError>,
    pub width: u16,
    pub height: u16,
    pub quit: bool,
    pub reload: bool,
    pub pending: Option<Request>,
    pub(crate) retry: Option<Read>,
    music: Option<Music>,
    layout: visibility::Layout,
    pointer: mouse::Pointer,
    request_id: u64,
}
impl Default for App {
    fn default() -> Self {
        Self {
            config: Config::default(),
            player: Player::default(),
            library: None,
            sleep: None,
            data_saver: false,
            nav: Navigation::default(),
            focus: Pane::List,
            context: Pane::Lyrics,
            owner: None,
            pins: SidebarPins {
                browse: true,
                info: true,
            },
            browse: 0,
            queue_cursor: 0,
            target_revision: 0,
            queue_filter: None,
            filter_draft: None,
            playlist_selection: None,
            queue_notice: None,
            lyric: None,
            lyrics: Some(Sheet::demo()),
            alternate: false,
            mixes: Mixes::default(),
            side_cursor: 0,
            related: None,
            comments: Default::default(),
            local_album: false,
            radio_started: false,
            conversation: Default::default(),
            draft: None,
            side_track: 0,
            layer: None,
            prefix: Prefix::default(),
            notice: String::new(),
            playlist_error: None,
            width: 120,
            height: 35,
            quit: false,
            reload: false,
            pending: None,
            retry: None,
            music: None,
            layout: visibility::Layout::default(),
            pointer: mouse::Pointer::default(),
            request_id: 0,
        }
    }
}

impl App {
    pub fn local(names: Vec<String>, silent: bool, fixture: bool) -> Self {
        let mut app = Self::default();
        let tracks = if fixture {
            app.player
                .queue()
                .iter()
                .map(|e| e.track.get())
                .collect::<Vec<_>>()
        } else {
            let start = crate::navigation::LOCAL_START;
            let ids = (start..start + names.len() as u16).collect();
            app.nav.parents.clear();
            app.nav.view = View::new(Route::Local(names.into()));
            app.pins.browse = false;
            app.lyrics = None;
            app.context = Pane::Queue;
            ids
        };
        app.player = Player::local(&tracks, silent);
        app
    }
    pub fn install_library(&mut self, state: crate::library::Library) {
        self.player = state.restore(self.player.silent);
        self.queue_cursor = self.player.current();
        self.library = Some(state);
        self.refresh_library();
        self.nav.view.cursor = self
            .player
            .playing()
            .track
            .get()
            .saturating_sub(crate::navigation::LOCAL_START) as usize;
    }
    pub fn refresh_library(&mut self) {
        self.invalidate_targets();
        if let Some(state) = &self.library {
            for view in self.nav.parents.iter_mut().chain([&mut self.nav.view]) {
                view.sync_library(state);
            }
        }
    }
    pub fn is_local(&self) -> bool {
        self.view().route.names().is_some()
    }
    pub fn set_lyrics(&mut self, sheet: Sheet) {
        self.invalidate_targets();
        let id = self.side_id();
        if let Some(music) = &mut self.music {
            music.lyric_track = id;
            music.lyric_status = None;
        }
        self.lyrics = Some(sheet);
        self.lyric = None;
        self.alternate = false;
        self.context = Pane::Lyrics;
    }
    pub fn sheet(&self) -> Option<&Sheet> {
        self.lyrics.as_ref().filter(|_| {
            let t = self.player.playing().track.get();
            if let Some(music) = &self.music {
                music.lyric_track != 0 && self.side_id() == music.lyric_track
            } else if self.is_local() {
                t == crate::navigation::LOCAL_START
            } else {
                t == WINDOW
            }
        })
    }
    pub(crate) fn supported(&self, a: Action) -> bool {
        if a == Share {
            return self.music.is_some() && !self.is_spotify() && !self.external_music();
        }
        if matches!(a, Meter | VibesMode) {
            return self.player.status != crate::playback::Status::Demo
                && !self.external_music()
                && !self.is_spotify();
        }
        if self.titles_only()
            && matches!(
                a,
                Focus
                    | PrevFocus
                    | Browse
                    | Context
                    | Queue
                    | Lyrics
                    | Jump
                    | Comments
                    | Related
                    | WriteComment
            )
        {
            return false;
        }
        if matches!(a, PreviousCategory | NextCategory) && self.focus == self.context {
            return self.info_tabs().nth(1).is_some();
        }
        if self.music.is_some() {
            return self.music_supported(a);
        }
        match a {
            Transliteration => self.sheet().is_some_and(|s| s.alternate.is_some()),
            MusicSearch | PreviousCategory | NextCategory | Refresh | RevokeAccess
            | LocalLyrics => false,
            Library | Artist => !self.is_local(),
            Lyrics | Follow => self.lyrics.is_some(),
            _ => true,
        }
    }

    pub fn view(&self) -> &View {
        &self.nav.view
    }
    pub fn active_line(&self) -> usize {
        self.sheet().map_or(0, |s| {
            s.lines
                .partition_point(|(t, _)| t.is_some_and(|t| t <= self.player.seconds))
                .saturating_sub(1)
        })
    }
    pub fn line(&self) -> usize {
        self.lyric.unwrap_or_else(|| self.active_line())
    }
    pub fn theme(&self) -> Theme {
        match self.layer {
            Some(Layer::Themes(i)) => Theme::choices()[i],
            _ => self.config.ui.theme,
        }
    }
    pub fn reconfigure(&mut self, settings: Result<Config, String>) {
        self.reset_pointer();
        self.reload = false;
        self.prefix = Prefix::default();
        self.notice = match settings {
            Ok(config) => {
                self.config = config;
                if self.config.keys.aliases(VibesMode).is_empty() {
                    self.player.effects.disable_mode();
                }
                if self.config.keys.aliases(Meter).is_empty() {
                    self.player.effects.meter = crate::playback::MeterStyle::Off;
                }
                self.player.effects.clear_if_off();
                self.nav.view.ensure_visible(self.page());
                "Config reloaded".into()
            }
            Err(msg) => msg,
        };
    }

    fn request(&mut self, kind: Read) {
        self.request_id += 1;
        self.pending = Some(Request {
            id: self.request_id,
            generation: self.nav.generation,
            kind,
        });
    }
    pub fn complete(&mut self, request: Request, result: Result<View, ()>) {
        if self.pending.as_ref() != Some(&request) || self.nav.generation != request.generation {
            return;
        }
        self.pending = None;
        match result {
            Ok(view) => {
                if matches!(request.kind, Read::Search(_)) {
                    self.open_search(view);
                } else {
                    self.nav.view = view
                }
                self.show_results();
            }
            Err(()) => self.retry = Some(request.kind),
        }
    }

    fn open_search(&mut self, view: View) {
        self.nav.push_view(view);
        self.owner = None;
        self.browse = 3;
    }

    fn show_results(&mut self) {
        self.focus = Pane::List;
        self.nav.view.ensure_visible(self.page());
    }

    pub fn resolve_pending(&mut self) {
        // In-memory reads cannot race a navigation once taken. Page in place
        // instead of cloning marks, rows and session playlist additions.
        let Some(req) = self
            .pending
            .take_if(|r| r.generation == self.nav.generation)
        else {
            return;
        };
        match req.kind {
            Read::Search(q) => self.open_search(View::new(Route::Search(q))),
            Read::More => self.nav.view.more(),
        }
        self.show_results();
    }

    pub(crate) fn allowed(&self, a: Action) -> bool {
        if !self.supported(a) {
            return false;
        }
        match a {
            Artist if self.music.is_some() => {
                self.focus == Pane::List && matches!(self.view().selected(), Some(Item::Track(_)))
            }
            Range => {
                self.focus == Pane::List && matches!(self.view().selected(), Some(Item::Track(_)))
            }
            PlayNext if self.focus == Pane::Queue => {
                self.queue_cursor != self.player.current()
                    && self.queue_cursor < self.player.queue().len()
            }
            Append if self.focus == Pane::Related => !self.related().is_empty(),
            AddToPlaylist => self.playlist_playing().is_some() || self.allowed(AddSelection),
            Share => self.playlist_playing().is_some(),
            Append | PlayNext | AddSelection => {
                (a == AddSelection || self.focus == Pane::List)
                    && (!self.view().marks.is_empty()
                        || matches!(self.view().selected(), Some(Item::Track(_))))
            }
            Remove | MoveUp | MoveDown => {
                self.focus == Pane::Queue && !self.player.queue().is_empty()
            }
            Sort => self.focus == Pane::List,
            Artist => {
                self.focus == Pane::List && self.view().selected().and_then(Item::artist).is_some()
            }
            Follow => self.lyric.is_some(),
            Open | Cancel | Erase | Up | Down | PageDown | PageUp | First | Last => false,
            _ => true,
        }
    }
    pub(crate) fn playlist_matches(&self, filter: &str) -> Vec<u16> {
        if let Some(page) = self.destination_page() {
            return page.matching_playlists(filter).collect();
        }
        let q = filter.trim().to_lowercase();
        if let Some(lib) = &self.library {
            return lib
                .lists
                .iter()
                .filter(|(_, list)| list.name.to_lowercase().contains(&q))
                .map(|(&id, _)| id)
                .collect();
        }
        PLAYLISTS
            .iter()
            .enumerate()
            .filter(|(_, name)| name.to_lowercase().contains(&q))
            .map(|(i, _)| i as u16)
            .collect()
    }
    pub(crate) fn side_id(&self) -> u16 {
        let playing = self.player.playing().track.get();
        if self.music.is_some()
            && playing == 0
            && let Some(Item::Track(id)) = self.view().selected()
        {
            return id;
        }
        playing
    }
    pub fn notes(&self) -> impl Iterator<Item = &str> {
        let id = self.side_id();
        let private = !self.public_comments();
        self.comments
            .iter()
            .filter(move |(t, _)| private && *t == id)
            .map(|(_, text)| text.as_str())
            .chain(self.remote_notes().iter().map(|note| note.text.as_str()))
    }
    // Called only on natural completion, never on a manual skip or stop.
    pub fn after_end(&mut self) {
        if self.music.is_some() {
            return;
        }
        let t = self.player.playing().track.get();
        let album_end = if self.is_local() {
            self.local_album
        } else {
            t == 24 || (t >= 106 && (t - 106).is_multiple_of(6))
        };
        if t == 0
            || !album_end
            || self.radio_started
            || !self.player.intent().stopped
            || !self.config.ui.album_radio
        {
            return;
        }
        let mix = self
            .mixes
            .get(t, true, self.nav.view.route.names().map(|n| n.as_ref()));
        let tracks: Vec<_> = mix
            .iter()
            .filter_map(|&i| match i {
                Item::Track(id) if id != t => Some(id),
                _ => None,
            })
            .collect();
        let start = self.player.queue().len();
        if self.player.append(&tracks) {
            self.radio_started = true;
            self.player.play(start);
            self.notice = format!("Radio  /  {} tracks", tracks.len());
        }
    }
    pub(crate) fn related(&self) -> &[Item] {
        self.related.as_deref().unwrap_or_default()
    }

    pub fn refresh_side(&mut self) {
        let t = self.side_id();
        if t != self.side_track {
            self.side_track = t;
            self.conversation = Default::default();
            self.lyric = None;
            self.side_cursor = 0;
            self.related = None;
        }
        if t != 0 && self.context == Pane::Related && self.related.is_none() && self.music.is_none()
        {
            let rows = self
                .mixes
                .get(t, false, self.nav.view.route.names().map(|n| n.as_ref()));
            self.group_related(&rows);
        }
    }
    fn seek(&mut self, target: u32) {
        if self.music.is_some() {
            self.player.seek_stream(target);
        } else {
            self.player.seek_to(target);
        }
    }

    fn return_to_parent(&mut self) {
        if self.nav.pop() {
            self.owner = None;
            self.focus = Pane::List;
            self.nav.view.ensure_visible(self.page());
            self.sync_sidebar();
        }
    }

    fn action(&mut self, a: Action) {
        if !self.supported(a) {
            return;
        }
        if matches!(a, PreviousCategory | NextCategory) && self.focus == self.context {
            if let Some(tab) = self.adjacent_info_tab(a == NextCategory) {
                self.action(tab);
            }
            return;
        }
        if self.music_action(a) {
            return;
        }
        if matches!(
            a,
            Home | Recommendations
                | Radio
                | Discovery
                | Library
                | Playlists
                | Artist
                | Browse
                | Context
        ) {
            self.owner = None;
        }
        match a {
            Quit => {
                if !matches!(self.layer, Some(Layer::ConfirmQuit(_))) {
                    self.layer = Some(Layer::ConfirmQuit(self.layer.take().map(Box::new)));
                }
            }
            Cancel if self.focus == Pane::Comments && self.conversation.open => {
                self.conversation = Default::default();
            }
            Cancel => {
                if self.focus != Pane::List {
                    self.dismiss_context()
                } else if self.nav.view.range.take().is_none() {
                    if self.nav.view.marks.is_empty() {
                        self.return_to_parent();
                    } else {
                        self.nav.view.matching_only = false;
                        self.nav.view.marks.clear()
                    }
                }
            }
            Erase => {}
            Open => self.open(),
            Focus | PrevFocus => self.move_focus(a == PrevFocus),
            Browse => self.toggle_focus(Pane::Browse),
            Context => self.toggle_focus(self.context),
            Home => self.push(Route::Home),
            MusicSearch | PreviousCategory | NextCategory | Refresh | RevokeAccess => {
                unreachable!("catalog actions require the signed-in session")
            }
            Radio | Recommendations | Discovery => self.mix(a),
            WriteComment => self.compose(self.focus == Pane::Comments && self.conversation.open),
            Transliteration => self.alternate = !self.alternate,
            Library => self.push(Route::Library),
            Playlists if self.at_playlists() => self.focus = Pane::List,
            Playlists => self.push(Route::Playlists),
            Artist => {
                if let Some(id) = self.view().selected().and_then(Item::artist) {
                    self.push(Route::Collection(Item::Artist(id)))
                }
            }
            Filter => {
                let (editor, text) = if self.focus == Pane::List {
                    self.filter_draft = Some(self.view().clone());
                    (Editor::Filter, self.view().filter.clone())
                } else {
                    (Editor::PaneFilter, String::new())
                };
                self.layer = Some(Layer::Edit(editor, text, 0));
            }
            Sort => {
                if self.focus == Pane::List {
                    self.nav.view.sort()
                }
            }
            Menu => self.open_menu(),
            Help => self.layer = Some(Layer::Help(HelpState::default())),
            Theme => self.layer = Some(Layer::Themes(self.config.ui.theme as usize)),
            Reload => self.reload = true,
            Queue | Lyrics | Jump | Comments | Related => {
                let pane = match a {
                    Lyrics => Pane::Lyrics,
                    Comments => Pane::Comments,
                    Related => Pane::Related,
                    _ => Pane::Queue,
                };
                if self.focus == pane && a != Jump {
                    self.dismiss_context();
                    return;
                }
                // Tabs share one return point. Never stack one Info tab over another.
                if matches!(self.focus, Pane::List | Pane::Browse) {
                    self.owner = Some(self.focus);
                }
                let switching = self.context != pane;
                if switching {
                    self.conversation = Default::default();
                    self.side_cursor = 0;
                }
                self.context = pane;
                self.focus = pane;
                self.refresh_side();
                if pane == Pane::Queue && (switching || a == Jump) {
                    self.queue_cursor = self.player.current()
                }
            }
            Follow => self.lyric = None,
            Range | Append | PlayNext | AddToPlaylist | AddSelection if !self.allowed(a) => {
                self.notice = "Select tracks first".into()
            }
            LocalLyrics => self.open_lyric_file(),
            MarkScope if self.focus == Pane::List => {
                let outside = self.view().hidden();
                if self.view().can_switch_mark_scope(outside) {
                    self.nav.view.matching_only = !self.view().matching_only;
                }
            }
            MarkScope => {}
            Range => self.nav.view.range(),
            Append if self.focus == Pane::Related => self.enqueue_related(),
            PlayNext if self.focus == Pane::Queue => {
                let current = self.player.current();
                let at = self.queue_cursor;
                let dest = current + usize::from(at > current);
                self.queue_cursor = self.player.move_entry(at, dest as isize - at as isize);
                if self.queue_cursor != at {
                    self.queue_feedback(true, 1);
                } else {
                    self.notice = "Already next".into();
                }
            }
            Append | PlayNext => self.apply_tracks(None, a == PlayNext),
            AddToPlaylist | AddSelection => self.open_destinations(a),
            Share => {
                if let Some(id) = self.playlist_playing() {
                    self.music_request(music::MusicRequest::ShareLink(id));
                }
            }
            Undo => {
                self.notice = if self.player.undo() {
                    "Queue edit undone"
                } else {
                    "Nothing safe to undo for this entry"
                }
                .into();
                self.queue_cursor = self
                    .queue_cursor
                    .min(self.player.queue().len().saturating_sub(1));
            }
            MoveUp | MoveDown | Remove if !self.allowed(a) => {
                self.notice = "Select a queue entry first".into()
            }
            MoveUp | MoveDown => {
                self.queue_cursor = self
                    .player
                    .move_entry(self.queue_cursor, if a == MoveUp { -1 } else { 1 })
            }
            Remove => {
                self.player.remove(self.queue_cursor);
                self.queue_cursor = self
                    .queue_cursor
                    .min(self.player.queue().len().saturating_sub(1));
                self.lyric = None;
            }
            Meter | VibesMode => {
                let fx = &mut self.player.effects;
                if a == Meter {
                    self.notice = fx.meter.cycle().into();
                } else {
                    fx.mode = !fx.mode;
                }
                fx.clear_if_off();
            }
            Shuffle => {
                if let Err(message) = self.player.shuffle() {
                    self.notice = message.into();
                    return;
                }
                self.queue_cursor = self.player.current();
                self.notice = if self.player.shuffled() {
                    "Shuffle on"
                } else {
                    "Shuffle off"
                }
                .into();
            }
            Repeat => {
                self.player.cycle_repeat();
                self.notice = format!("Repeat {:?}", self.player.repeat);
            }
            Pause => self.player.toggle(),
            Next | Previous => {
                self.player.skip(if a == Next { 1 } else { -1 });
                self.lyric = None
            }
            Louder => self.player.adjust_volume(1),
            Quieter => self.player.adjust_volume(-1),
            Mute => self.player.muted = !self.player.muted,
            Seek | Rewind => {
                let delta = if a == Seek { 5 } else { -5 };
                let target = self.player.seconds.saturating_add_signed(delta);
                self.seek(target);
            }
            Up | Down | PageUp | PageDown | First | Last => self.move_cursor(a, 1),
        }
    }
}
