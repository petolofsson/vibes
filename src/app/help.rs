use super::*;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Default)]
pub struct HelpState {
    pub(crate) offset: usize,
    pub(crate) query: Option<String>,
}

impl App {
    fn help_label(&self, action: Action) -> &'static str {
        match action {
            Home if self.is_local() => "Show local files",
            Home => "Go to Home",
            Library => "Open Library",
            Playlists => "Open Playlists",
            Lyrics => "Focus Lyrics or return",
            Related => "Focus Related or return",
            Comments => "Focus Comments or return",
            Recommendations => "Open Top Picks",
            Radio => "Open Radio",
            Discovery => "Open Discovery",
            Help => "Show or hide Help",
            Open => "Play, open or confirm",
            MusicSearch if self.is_spotify() => "Search Spotify",
            MusicSearch => "Search YouTube Music",
            PreviousCategory if self.focus == self.context => "Previous Info tab",
            NextCategory if self.focus == self.context => "Next Info tab",
            Jump => "Find playing song in queue",
            Range => "Start or finish range",
            Follow => "Follow timed lyrics",
            Transliteration => "Toggle transliteration",
            Refresh => "Refresh open list or mix",
            AddToPlaylist if self.playlist_playing().is_some() => "Add playing song to playlist",
            AddToPlaylist | AddSelection => "Add selection to playlist",
            Pause
                if self.music.is_some()
                    && !self.external_music()
                    && self.player.queue().is_empty() =>
            {
                "Play selected song"
            }
            PlayNext if self.focus == Pane::Queue => "Move to play next",
            PlayNext => "Play next in queue",
            Append if self.focus == Pane::Related && self.queued_related().is_some() => {
                "Find song in queue"
            }
            _ => self.label(action),
        }
    }

    // Several commands can lead to the same destination in the current mode.
    fn help_actions(&self, action: &'static Action) -> Option<&'static [Action]> {
        if !self.supported(*action) {
            return None;
        }
        match *action {
            Home | Library if self.music.is_some() => None,
            Erase if self.config.keys.aliases(Erase) == ["Backspace"] => None,
            PageUp if self.config.keys.aliases(PageUp) == ["PageUp"] => None,
            PageDown if self.config.keys.aliases(PageDown) == ["PageDown"] => None,
            Playlists if self.music.is_some() => {
                let actions = &[Playlists, Library, Home][..];
                actions
                    .iter()
                    .any(|a| !self.config.keys.aliases(*a).is_empty())
                    .then_some(actions)
            }
            Browse | Context | Home | Library | AddSelection | RevokeAccess | LocalLyrics
            | MarkScope | Playlists | Refresh | Reload | Menu | Theme | Transliteration
            | Related | Follow | Lyrics | Artist | Range | Meter | VibesMode | Share
                if self.config.keys.aliases(*action).is_empty() =>
            {
                None
            }
            AddToPlaylist if self.playlist_playing().is_none() => {
                Some(&[AddToPlaylist, AddSelection][..])
            }
            AddSelection if self.playlist_playing().is_none() => None,
            _ => Some(std::slice::from_ref(action)),
        }
    }
}

struct Group {
    title: &'static str,
    panes: &'static [Pane],
    actions: &'static [Action],
}

const GROUPS: &[Group] = &[
    Group {
        title: "Queue",
        panes: &[Pane::Queue],
        actions: &[
            Queue, PlayNext, Append, Jump, MoveUp, MoveDown, Remove, Undo, Shuffle, Repeat,
        ],
    },
    Group {
        title: "Playback",
        panes: &[],
        actions: &[
            Pause, Previous, Next, Rewind, Seek, Quieter, Louder, Mute, Meter, VibesMode,
        ],
    },
    Group {
        title: "Navigation",
        panes: &[],
        actions: &[
            Up, Down, First, Last, PageUp, PageDown, PrevFocus, Focus, Browse, Context, Open,
            Cancel,
        ],
    },
    Group {
        title: "Search & browse",
        panes: &[Pane::Browse],
        actions: &[
            MusicSearch,
            Filter,
            PreviousCategory,
            NextCategory,
            Home,
            Library,
            Playlists,
            Refresh,
            Recommendations,
            Radio,
            Discovery,
        ],
    },
    Group {
        title: "Tracks & playlists",
        panes: &[Pane::List],
        actions: &[
            AddToPlaylist,
            AddSelection,
            Share,
            Range,
            MarkScope,
            Artist,
            Sort,
        ],
    },
    Group {
        title: "Lyrics & info",
        panes: &[Pane::Lyrics, Pane::Related, Pane::Comments],
        actions: &[
            Lyrics,
            Follow,
            Transliteration,
            LocalLyrics,
            Related,
            Comments,
            WriteComment,
        ],
    },
    Group {
        title: "Application",
        panes: &[],
        actions: &[Help, Menu, Theme, Reload, Erase, RevokeAccess, Quit],
    },
];

pub(crate) enum HelpLine {
    Heading(&'static str, bool),
    Binding(&'static str, String),
    Blank,
}

pub(crate) struct HelpLayout {
    pub columns: Vec<Vec<HelpLine>>,
    pub width: u16,
    pub height: u16,
    pub column_width: u16,
    pub count: usize,
    pub rows: usize,
}

impl HelpLayout {
    pub fn search_height(&self) -> u16 {
        if self.height >= 12 { 3 } else { 1 }
    }

    pub fn visible(&self) -> usize {
        usize::from(self.height.saturating_sub(2 + self.search_height()))
    }

    pub fn max_offset(&self) -> usize {
        self.rows.saturating_sub(self.visible())
    }
}

fn key_matches(raw: &str, display: &str, term: &str) -> bool {
    let mut name = String::new();
    for part in raw.split(' ') {
        if !name.is_empty() {
            name.push(' ');
        }
        if part.len() == 1 && part.as_bytes()[0].is_ascii_uppercase() {
            name.push_str("shift+");
        }
        name.push_str(part);
    }
    name.make_ascii_lowercase();
    let display = display.to_lowercase();
    if term.chars().count() == 1 {
        return name.split(['+', ' ']).any(|part| part == term) || name == term || display == term;
    }
    name.contains(term)
        || display.contains(term)
        || name.replace('+', " ") == term
        || name.replace(' ', " then ") == term
}

// Keep each sequence together unless it is wider than the whole terminal column.
fn binding(lines: &mut Vec<HelpLine>, mut label: &'static str, aliases: Vec<String>, width: u16) {
    let room = usize::from(width);
    if label.width() > room {
        let mut parts = info::wrap(label, width);
        label = parts.pop().unwrap_or_default();
        lines.extend(
            parts
                .into_iter()
                .map(|line| HelpLine::Binding(line, String::new())),
        );
    }
    let mut keys = String::new();
    for alias in aliases {
        if !keys.is_empty() && keys.width() + 2 + alias.width() > room {
            lines.push(HelpLine::Binding(label, keys));
            keys = String::new();
            label = "";
        }
        if alias.width() > room {
            if !label.is_empty() {
                lines.push(HelpLine::Binding(label, String::new()));
                label = "";
            }
            lines.extend(
                info::wrap(&alias, width)
                    .into_iter()
                    .map(|part| HelpLine::Binding("", part.to_owned())),
            );
            continue;
        }
        if !keys.is_empty() {
            keys.push_str(", ");
        }
        keys.push_str(&alias);
        if !label.is_empty() && label.width() + 2 + keys.width() > room {
            lines.push(HelpLine::Binding(label, String::new()));
            label = "";
        }
    }
    if !keys.is_empty() {
        lines.push(HelpLine::Binding(label, keys));
    }
}

impl App {
    fn help_aliases(
        &self,
        actions: &[Action],
        group: &str,
        label: &str,
        term: &str,
    ) -> Option<Vec<String>> {
        // A single letter looks up a key, not every description containing that letter.
        let mut matched = term.is_empty()
            || term.chars().nth(1).is_some()
                && (group.to_lowercase().contains(term)
                    || label.to_lowercase().contains(term)
                    || actions
                        .iter()
                        .any(|a| a.id().contains(term) || a.label().to_lowercase().contains(term)));
        let mut aliases = Vec::new();
        for key in actions.iter().flat_map(|&a| self.config.keys.aliases(a)) {
            let display = self.config.format_key(key);
            matched = matched || key_matches(key, &display, term);
            aliases.push(display);
        }
        if aliases.is_empty() {
            matched |= term == "unbound";
            aliases.push("Unbound".into());
        }
        matched.then_some(aliases)
    }

    pub(crate) fn help_layout(&self, state: &HelpState) -> HelpLayout {
        let pad = self.padding();
        let width = self.width.saturating_sub(2 * pad.horizontal);
        let height = self.height.saturating_sub(2 * pad.vertical);
        // The expanded player starts two rows below the main frame.
        let height = self.frame_bottom(height) + 2 * u16::from(self.expanded_playbar());
        // Keep task groups together at every width, including while filtering.
        let stacks: &[&[Group]] = match width {
            112.. => &[&GROUPS[..2], &GROUPS[2..4], &GROUPS[4..]],
            74.. => &[&GROUPS[..3], &GROUPS[3..]],
            _ => &[GROUPS],
        };
        let n = stacks.len() as u16;
        let column_width = width.saturating_sub(5 + 3 * (n - 1)) / n;
        let term = state.query.as_deref().unwrap_or("").trim().to_lowercase();
        let mut count = 0;
        let mut columns = Vec::new();
        for stack in stacks {
            let mut lines = Vec::new();
            for group in *stack {
                let mut first = true;
                for actions in group.actions.iter().filter_map(|a| self.help_actions(a)) {
                    let label = self.help_label(actions[0]);
                    let Some(aliases) = self.help_aliases(actions, group.title, label, &term)
                    else {
                        continue;
                    };
                    if first {
                        if !lines.is_empty() {
                            lines.push(HelpLine::Blank);
                        }
                        lines.push(HelpLine::Heading(
                            group.title,
                            group.panes.contains(&self.focus),
                        ));
                        first = false;
                    }
                    binding(&mut lines, label, aliases, column_width);
                    count += 1;
                }
            }
            if !lines.is_empty() {
                columns.push(lines);
            }
        }
        let rows = columns.iter().map(Vec::len).max().unwrap_or_default();
        HelpLayout {
            columns,
            column_width,
            width,
            height,
            count,
            rows,
        }
    }
}

#[test]
fn help_groups_list_every_action_once() {
    for action in Action::ALL {
        assert_eq!(
            GROUPS
                .iter()
                .flat_map(|g| g.actions)
                .filter(|a| *a == action)
                .count(),
            1,
            "{action:?}"
        );
    }
}

#[test]
fn hidden_effect_appears_only_while_bound_to_an_internal_player() {
    let mut app = App::music(Config::default(), true);
    assert!(app.help_actions(&VibesMode).is_none());
    app.reconfigure(Config::parse("schema_version=1\n[keys]\nvibes_mode='F9'"));
    assert_eq!(app.help_actions(&VibesMode), Some([VibesMode].as_slice()));
    assert!(
        App::music(app.config, false)
            .help_actions(&VibesMode)
            .is_none()
    );
}
