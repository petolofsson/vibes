use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keymap {
    #[default]
    #[serde(alias = "classic")]
    #[value(alias = "classic")]
    Left,
    Vim,
}

macro_rules! registry {
    ($($name:ident, $id:literal, $label:literal;)*) => {
        #[derive(Clone,Copy,Debug,Eq,PartialEq)]
        pub enum Action {$($name,)*}
        impl Action {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];
            pub fn id(self)->&'static str { match self {$(Self::$name=>$id,)*} }
            pub fn label(self)->&'static str { match self {$(Self::$name=>$label,)*} }
        }
    };
}

registry! {
    Queue,"queue","Focus Queue or return";
    Append,"append","Add to end of queue";
    PlayNext,"play_next","Play after current song";
    Focus,"focus","Move one pane right";
    PrevFocus,"prev_focus","Move one pane left";
    Artist,"artist","Open selected artist";
    Sort,"sort","Toggle title sort";
    Follow,"follow","Resume lyric tracking";
    Jump,"jump","Find song now playing";
    Browse,"browse","Focus Browse or return";
    Context,"context","Focus Info or return";
    Menu,"menu","Song menu and settings";
    Theme,"theme","Preview themes";
    Reload,"reload","Reload settings";
    Help,"help","Help";
    AddToPlaylist,"add_to_playlist","Add current to playlist";
    AddSelection,"add_selection","Add selected to playlist";
    Share,"share","Share playing song";
    Filter,"filter","Filter focused pane";
    Home,"home","Home";
    Library,"library","Library";
    Playlists,"playlists","Playlists";
    Lyrics,"lyrics","Lyrics";
    Range,"range","Start or end selection";
    Undo,"undo","Undo queue edit";
    Pause,"pause","Pause or resume";
    Next,"next","Skip to next song";
    Previous,"previous","Go to previous song";
    Louder,"louder","Volume up";
    Quieter,"quieter","Volume down";
    Mute,"mute","Mute or unmute";
    Meter,"meter","Cycle audio meter";
    VibesMode,"vibes_mode","Vibes Mode";
    Rewind,"rewind","Seek back 5 seconds";
    Seek,"seek","Seek forward 5 seconds";
    Up,"up","Move up";
    Down,"down","Move down";
    First,"first","First row";
    Last,"last","Last row";
    PageUp,"page_up","Page up";
    PageDown,"page_down","Page down";
    Open,"open","Select or confirm";
    Cancel,"cancel","Dismiss or go up a level";
    Erase,"erase","Delete last character";
    Quit,"quit","Ask to quit";
    MoveUp,"move_up","Move queue item up";
    MoveDown,"move_down","Move queue item down";
    Remove,"remove","Remove from queue";
    RevokeAccess,"revoke","Revoke Google access...";
    Repeat,"repeat","Change repeat mode";
    Shuffle,"shuffle","Toggle queue shuffle";
    MusicSearch,"music_search","Search";
    PreviousCategory,"previous_category","Previous search category";
    NextCategory,"next_category","Next search category";
    Recommendations,"recommendations","Top Picks";
    Radio,"radio","Radio";
    Discovery,"discovery","Discovery";
    Refresh,"refresh","Refresh current list";
    Comments,"comments","Comments";
    Related,"related","Related";
    WriteComment,"write_comment","Write a private note";
    MarkScope,"mark_scope","All marks or matches only";
    LocalLyrics,"local_lyrics","Import local lyrics";
    Transliteration,"transliteration","Switch lyric script";
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Shortcuts {
    keys: BTreeMap<String, Vec<String>>,
    vim: BTreeMap<String, Vec<String>>,
}

impl Keymap {
    pub(crate) fn bindings(self, action: Action) -> &'static [String] {
        static DEFAULTS: std::sync::LazyLock<Shortcuts> = std::sync::LazyLock::new(|| {
            toml::from_str(include_str!("shortcuts.toml")).expect("valid bundled shortcuts")
        });
        if self == Self::Vim
            && let Some(keys) = DEFAULTS.vim.get(action.id())
        {
            return keys;
        }
        &DEFAULTS.keys[action.id()]
    }
}

#[derive(Clone, Debug)]
pub struct Keys {
    bindings: Vec<(Action, Vec<String>)>,
    editor_bindings: Vec<(Action, String)>,
}

fn normalize(key: &str) -> Option<&str> {
    match key {
        "Ctrl+H" => Some("Backspace"),
        "Ctrl+I" => Some("Tab"),
        "Ctrl+M" => Some("Enter"),
        "Ctrl+[" => Some("Esc"),
        "Enter" | "Esc" | "Backspace" | "Tab" | "Shift+Tab" | "Up" | "Down" | "Home" | "End"
        | "PageUp" | "PageDown" | "Left" | "Right" | "Alt+Left" | "Alt+Right" | "Alt+Up"
        | "Alt+Down" | "Space" | "Ctrl+Space" => Some(key),
        _ if key.starts_with("Alt+")
            && key.len() == 5
            && key.as_bytes()[4].is_ascii_uppercase() =>
        {
            Some(key)
        }
        _ if key.starts_with("Shift+")
            && key.len() == 7
            && key.as_bytes()[6].is_ascii_uppercase() =>
        {
            Some(&key[6..])
        }
        _ if key.strip_prefix('F').is_some_and(|n| {
            !n.starts_with(['0', '+']) && matches!(n.parse::<u8>(), Ok(1..=12))
        }) =>
        {
            Some(key)
        }
        _ if key.starts_with("Ctrl+")
            && key.len() == 6
            && key.as_bytes()[5].is_ascii_uppercase()
            && !matches!(key, "Ctrl+S" | "Ctrl+J") =>
        {
            Some(key)
        }
        _ if key.chars().count() == 1
            && key.as_bytes()[0].is_ascii_graphic()
            && !key.as_bytes()[0].is_ascii_digit() =>
        {
            Some(key)
        }
        _ => None,
    }
}

impl Keys {
    pub fn new(map: Keymap, mut overrides: BTreeMap<String, Vec<String>>) -> Result<Self, String> {
        let mut bindings: Vec<(Action, Vec<String>)> = Vec::new();
        let mut editor_bindings: Vec<(Action, String)> = Vec::new();
        // Preserve existing explicit uses of new default shortcuts.
        let optional_defaults = [
            Action::PreviousCategory,
            Action::NextCategory,
            Action::Menu,
            Action::Meter,
            Action::Share,
            Action::MoveUp,
            Action::MoveDown,
        ];
        for action in optional_defaults {
            if !overrides.contains_key(action.id())
                && overrides.values().flatten().any(|key| {
                    key.split(' ').next().is_some_and(|first| {
                        map.bindings(action)
                            .iter()
                            .any(|k| normalize(k) == normalize(first))
                    })
                })
            {
                overrides.insert(action.id().into(), vec![]);
            }
        }
        for &a in Action::ALL {
            let raw = overrides
                .remove(a.id())
                .unwrap_or_else(|| map.bindings(a).to_vec());
            // Search remains optional for configs that explicitly disabled its shortcut.
            let optional = a == Action::MusicSearch
                || optional_defaults.contains(&a)
                || map.bindings(a).is_empty();
            if (raw.is_empty() && !optional) || raw.len() > 8 {
                return Err(format!("Invalid bindings for {}", a.id()));
            }
            let mut keys: Vec<String> = vec![];
            for key in raw {
                let parts: Vec<_> = key.split(' ').collect();
                if parts.len() > 2 || parts.iter().any(|k| normalize(k).is_none()) {
                    return Err(format!("Invalid shortcut for {}", a.id()));
                }
                keys.push(
                    parts
                        .into_iter()
                        .filter_map(normalize)
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
            for (index, key) in keys.iter().enumerate() {
                for (other, existing) in bindings
                    .iter()
                    .map(|(id, list)| (*id, list.as_slice()))
                    .chain(std::iter::once((a, &keys[..index])))
                {
                    if existing.iter().any(|k| {
                        k == key
                            || k.split_once(' ').is_some_and(|(first, _)| first == key)
                            || key.split_once(' ').is_some_and(|(first, _)| first == k)
                    }) {
                        return Err(format!("Key conflict: {} and {}", other.id(), a.id()));
                    }
                }
            }
            // Printable keys insert text. Keep essential commands usable inside
            // an editor even when the normal binding is a letter or sequence.
            use Action::*;
            if matches!(a, Open | Cancel | Erase | Up | Down | First | Last | Quit) {
                let mut editor = keys
                    .iter()
                    .map(String::as_str)
                    .filter(|key| Self::editor_key(key))
                    .peekable();
                let fallback =
                    if editor.peek().is_none() && matches!(a, Open | Cancel | Erase | Up | Down) {
                        map.bindings(a)
                            .iter()
                            .filter_map(|k| normalize(k))
                            .find(|key| Self::editor_key(key))
                    } else {
                        None
                    };
                for key in editor.chain(fallback) {
                    if let Some((other, _)) = editor_bindings.iter().find(|(_, k)| k == key) {
                        return Err(format!(
                            "Editor key conflict: {} and {}",
                            other.id(),
                            a.id()
                        ));
                    }
                    editor_bindings.push((a, key.to_owned()));
                }
            }
            bindings.push((a, keys));
        }
        if !overrides.is_empty() {
            return Err("Unknown action in keys".into());
        }
        let keys = Self {
            bindings,
            editor_bindings,
        };
        for (action, aliases) in &keys.bindings {
            for second in aliases
                .iter()
                .filter_map(|k| k.split_once(' ').map(|(_, k)| k))
            {
                if matches!(keys.find(second), Some(Action::Cancel | Action::Quit)) {
                    return Err(format!("Invalid shortcut for {}", action.id()));
                }
            }
        }
        Ok(keys)
    }
    pub(crate) fn editor_binding(&self, action: Action) -> &str {
        self.editor_bindings
            .iter()
            .find(|(a, _)| *a == action)
            .map_or("", |(_, k)| k)
    }
    pub(crate) fn find_editor(&self, key: &str) -> Option<Action> {
        self.editor_bindings
            .iter()
            .find(|(_, k)| k == key)
            .map(|(a, _)| *a)
    }
    pub(crate) fn editor_key(key: &str) -> bool {
        key.len() > 1 && !key.contains(' ') && key != "Space"
    }
    pub fn aliases(&self, a: Action) -> &[String] {
        &self.bindings[a as usize].1
    }
    pub fn key(&self, a: Action) -> &str {
        self.aliases(a).first().map_or("", String::as_str)
    }
    pub fn find(&self, key: &str) -> Option<Action> {
        self.bindings
            .iter()
            .find(|(_, keys)| keys.iter().any(|k| k == key))
            .map(|(a, _)| *a)
    }
    pub fn continuations(&self, key: &str) -> Vec<(&str, Action)> {
        let prefix = format!("{key} ");
        self.bindings
            .iter()
            .flat_map(|(a, keys)| {
                keys.iter()
                    .filter_map(|k| k.strip_prefix(&prefix).map(|s| (s, *a)))
            })
            .collect()
    }
}

pub fn chord(event: KeyEvent) -> Option<String> {
    use KeyCode::*;
    let mods = event.modifiers - KeyModifiers::SHIFT;
    if mods == KeyModifiers::CONTROL
        && let Char(c) = event.code
    {
        if c == ' ' {
            return Some("Ctrl+Space".into());
        }
        return normalize(&format!("Ctrl+{}", c.to_ascii_uppercase())).map(str::to_owned);
    }
    if mods == KeyModifiers::ALT {
        return match event.code {
            Left | Right | Up | Down => Some(format!("Alt+{:?}", event.code)),
            Char(c) if c.is_ascii_alphabetic() => Some(format!("Alt+{}", c.to_ascii_uppercase())),
            _ => None,
        };
    }
    if !mods.is_empty() {
        return None;
    }
    Some(
        match event.code {
            Char(' ') => "Space",
            Char(c) if event.modifiers.contains(KeyModifiers::SHIFT) => {
                return Some(c.to_ascii_uppercase().to_string());
            }
            Char(c) => return Some(c.to_string()),
            BackTab => "Shift+Tab",
            Tab => "Tab",
            Enter => "Enter",
            Esc => "Esc",
            Backspace => "Backspace",
            Left => "Left",
            Right => "Right",
            F(n @ 1..=12) => return Some(format!("F{n}")),
            Up => "Up",
            Down => "Down",
            Home => "Home",
            End => "End",
            PageUp => "PageUp",
            PageDown => "PageDown",
            _ => return None,
        }
        .into(),
    )
}
