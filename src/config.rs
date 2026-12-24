use crate::actions::{Keymap, Keys};
use ratatui::style::Color;
use serde::Deserialize;
use std::collections::BTreeMap;

pub mod files;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(try_from = "String")]
pub struct Accent(pub Color);
impl TryFrom<String> for Accent {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        use Color::*;
        Ok(Self(match value.as_str() {
            "cyan" => Cyan,
            "yellow" => Yellow,
            "magenta" => Magenta,
            "green" => Green,
            "red" => Red,
            "blue" => Blue,
            "white" => White,
            _ => return Err("Expected a visible terminal accent"),
        }))
    }
}

#[derive(Default, Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roles {
    pub focus: Option<Accent>,
    pub selection: Option<Accent>,
    pub playing: Option<Accent>,
    pub marked: Option<Accent>,
}

mod themes;
pub use themes::Theme;

#[derive(Debug, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    pub theme: Theme,
    // Older files could enable terminal colors independently of a named preset.
    #[serde(rename = "follow_terminal")]
    legacy_follow_terminal: bool,
    pub plain: bool,
    pub nerd_font: bool,
    pub mouse: bool,
    pub padding: bool,
    pub album_radio: bool,
    pub audio_cache: bool,
    pub keymap: Keymap,
}
impl Default for Ui {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            legacy_follow_terminal: false,
            plain: false,
            nerd_font: false,
            mouse: true,
            padding: true,
            album_radio: true,
            audio_cache: false,
            keymap: Keymap::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct InputOptions {
    pub keymap: Option<Keymap>,
    pub no_mouse: bool,
    pub plain: bool,
    pub theme: Option<Theme>,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    #[default]
    Warn,
    Timing,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Logging {
    pub enabled: bool,
    pub level: LogLevel,
}

impl Default for Logging {
    fn default() -> Self {
        Self {
            enabled: true,
            level: LogLevel::Warn,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Binding {
    One(String),
    Many(Vec<String>),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema_version: u8,
    #[serde(default)]
    logging: Logging,
    #[serde(default)]
    ui: Ui,
    #[serde(default)]
    roles: Roles,
    #[serde(default)]
    keys: BTreeMap<String, Binding>,
}
#[derive(Debug, Clone)]
pub struct Config {
    pub logging: Logging,
    pub ui: Ui,
    pub keys: Keys,
    pub roles: Roles,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            logging: Logging::default(),
            ui: Ui::default(),
            roles: Roles::default(),
            keys: Keys::new(Keymap::default(), BTreeMap::new()).expect("built-in key map"),
        }
    }
}
impl Config {
    pub fn format_key(&self, shortcut: &str) -> String {
        let uppercase_labels = self.ui.keymap != Keymap::Vim;
        let plain = self.ui.plain;
        let space = match (plain, self.ui.nerd_font) {
            (true, _) => "Space",
            (false, true) => "\u{f1050}",
            (false, false) => "␣",
        };
        let format_part = |key: &str| match key {
            "Enter" if !plain => "↵".into(),
            "Shift+Tab" if !plain => "⇧Tab".into(),
            "Space" => space.into(),
            "Alt+Right" if !plain => "Alt+→".into(),
            "Alt+Left" if !plain => "Alt+←".into(),
            "Alt+Up" if !plain => "Alt+↑".into(),
            "Alt+Down" if !plain => "Alt+↓".into(),
            "Right" if !plain => "→".into(),
            "Left" if !plain => "←".into(),
            "Up" if !plain => "↑".into(),
            "Down" if !plain => "↓".into(),
            _ if key.starts_with("Ctrl+") => {
                let name = if key == "Ctrl+Space" {
                    space
                } else {
                    &key[5..]
                };
                format!("{}{}", if plain { "^" } else { "⌃" }, name)
            }
            _ if key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase() => {
                format!("{}{key}", if plain { "S-" } else { "⇧" })
            }
            _ if uppercase_labels && key.len() == 1 => key.to_ascii_uppercase(),
            _ => key.to_owned(),
        };
        let mut parts = shortcut.split(' ');
        let mut display = format_part(parts.next().unwrap_or_default());
        for part in parts {
            display.push(' ');
            display.push_str(&format_part(part));
        }
        display
    }
    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_with(text, InputOptions::default())
    }
    fn parse_with(text: &str, options: InputOptions) -> Result<Self, String> {
        if text.len() > 16384 {
            return Err("Config exceeds 16 KiB".into());
        }
        let mut file: File = toml::from_str(text)
            .map_err(|_| "Invalid TOML, key or theme. See docs/configuration.md")?;
        if file.schema_version != 1 {
            return Err("Unsupported schema_version".into());
        }
        if let Some(map) = options.keymap {
            file.ui.keymap = map;
        }
        file.ui.mouse &= !options.no_mouse;
        file.ui.plain |= options.plain;
        if file.ui.legacy_follow_terminal {
            file.ui.theme = Theme::Terminal;
        }
        if let Some(theme) = options.theme {
            file.ui.theme = theme;
        }
        let bindings = file
            .keys
            .into_iter()
            .map(|(name, binding)| {
                let aliases = match binding {
                    Binding::One(key) => vec![key],
                    Binding::Many(keys) => keys,
                };
                (name, aliases)
            })
            .collect();
        Ok(Self {
            logging: file.logging,
            keys: Keys::new(file.ui.keymap, bindings)?,
            ui: file.ui,
            roles: file.roles,
        })
    }
}
