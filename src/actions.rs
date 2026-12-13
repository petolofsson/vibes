use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keymap {
    #[default]
    Left,
    Vim,
    Classic,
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
    Append,"append","Append to queue";
    Forward,"forward","Forward";
    Back,"back","Back";
    Focus,"focus","Switch pane";
    PrevFocus,"prev_focus","Previous pane";
    Artist,"artist","Open artist";
    Sort,"sort","Sort by title / original";
    Follow,"follow","Follow lyrics";
    Jump,"jump","Show playing entry";
    Browse,"browse","Toggle navigation";
    Context,"context","Toggle Info";
    Theme,"theme","Preview theme";
    Reload,"reload","Reload config";
    Help,"help","Help";
    AddToPlaylist,"add_to_playlist","Add to playlist";
    Filter,"filter","Filter view";
    Home,"home","Home";
    Library,"library","Library";
    Playlists,"playlists","Playlists";
    Lyrics,"lyrics","Lyrics";
    Queue,"queue","Queue";
    Range,"range","Start / finish range";
    Undo,"undo","Undo queue edit";
    Pause,"pause","Pause / resume";
    Next,"next","Next track";
    Previous,"previous","Previous track";
    Louder,"louder","Volume up";
    Quieter,"quieter","Volume down";
    Mute,"mute","Mute";
    Rewind,"rewind","Back 5 seconds";
    Seek,"seek","Ahead 5 seconds";
    Up,"up","Move up";
    Down,"down","Move down";
    First,"first","First row";
    Last,"last","Last row";
    PageUp,"page_up","Page up";
    PageDown,"page_down","Page down";
    Open,"open","Select / play";
    Cancel,"cancel","Cancel";
    Quit,"quit","Quit";
    PlayNext,"play_next","Play next";
    MoveUp,"move_up","Move entry up";
    MoveDown,"move_down","Move entry down";
    Remove,"remove","Remove queue entry";
    RevokeAccess,"revoke","Revoke Google access...";
    Repeat,"repeat","Cycle repeat";
    Shuffle,"shuffle","Toggle shuffle";
    MusicSearch,"music_search","Search songs";
    Recommendations,"recommendations","Top Picks";
    Radio,"radio","Radio";
    Discovery,"discovery","Discovery";
    Refresh,"refresh","Refresh results";
    Comments,"comments","Comments";
    Related,"related","Related";
    WriteComment,"write_comment","Write session comment";
    Transliteration,"transliteration","Toggle transliteration";
}

#[derive(serde::Deserialize)]
struct Shortcuts {
    keys: BTreeMap<String, Vec<String>>,
    vim: BTreeMap<String, Vec<String>>,
    classic: BTreeMap<String, Vec<String>>,
}

impl Keymap {
    pub(crate) fn bindings(self, action: Action) -> &'static [String] {
        static DEFAULTS: std::sync::LazyLock<Shortcuts> = std::sync::LazyLock::new(|| {
            toml::from_str(include_str!("shortcuts.toml")).expect("valid bundled shortcuts")
        });
        let preset = match self {
            Self::Left => &DEFAULTS.keys,
            Self::Vim => &DEFAULTS.vim,
            Self::Classic => &DEFAULTS.classic,
        };
        if let Some(keys) = preset.get(action.id()) {
            return keys;
        }
        &DEFAULTS.keys[action.id()]
    }
}

#[derive(Clone, Debug)]
pub struct Keys(Vec<(Action, Vec<String>)>);

fn normalize(key: &str) -> Option<&str> {
    match key {
        "Ctrl+H" => Some("Backspace"),
        "Ctrl+I" => Some("Tab"),
        "Ctrl+M" => Some("Enter"),
        "Ctrl+[" => Some("Esc"),
        "Enter" | "Esc" | "Backspace" | "Tab" | "Shift+Tab" | "Up" | "Down" | "Home" | "End"
        | "PageUp" | "PageDown" | "Left" | "Right" | "Alt+Left" | "Alt+Right" | "Alt+Up"
        | "Alt+Down" | "Space" => Some(key),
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
        for &a in Action::ALL {
            let raw = overrides
                .remove(a.id())
                .unwrap_or_else(|| map.bindings(a).to_vec());
            // An empty preset keeps a menu action available without a shortcut.
            if (raw.is_empty() && !map.bindings(a).is_empty()) || raw.len() > 8 {
                return Err(format!("Invalid bindings for {}", a.id()));
            }
            let mut keys: Vec<String> = vec![];
            for key in raw {
                let parts: Vec<_> = key.split(' ').collect();
                if parts.len() > 2
                    || parts.iter().any(|k| normalize(k).is_none())
                    || parts.get(1).is_some_and(|k| normalize(k) == Some("Esc"))
                {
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
            // Preserve conventional keys for editors and recovery while allowing a
            // different primary key in the shortcut bar and in menus.
            if matches!(
                a,
                Action::Cancel | Action::Open | Action::Back | Action::Down | Action::Up
            ) {
                let fallback = map
                    .bindings(a)
                    .last()
                    .expect("recovery actions have default bindings");
                if !keys.iter().any(|key| key == fallback) {
                    keys.push(fallback.clone());
                }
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
            bindings.push((a, keys));
        }
        if !overrides.is_empty() {
            return Err("Unknown action in keys".into());
        }
        Ok(Self(bindings))
    }
    pub fn aliases(&self, a: Action) -> &[String] {
        &self.0[a as usize].1
    }
    pub fn key(&self, a: Action) -> &str {
        self.aliases(a).first().map_or("", String::as_str)
    }
    pub fn find(&self, key: &str) -> Option<Action> {
        self.0
            .iter()
            .find(|(_, keys)| keys.iter().any(|k| k == key))
            .map(|(a, _)| *a)
    }
    pub fn continuations(&self, key: &str) -> Vec<(&str, Action)> {
        let prefix = format!("{key} ");
        self.0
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
