//! Shared source for the player, Ghostty (including Rune) and Alacritty.
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write, sync::LazyLock};

#[derive(
    Debug, Default, Clone, Copy, Deserialize, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Terminal,
    #[serde(alias = "rosé")]
    #[value(alias = "rosé")]
    Rose,
    Absinthe,
    Azur,
    #[serde(alias = "doré")]
    #[value(alias = "doré")]
    Dore,
    Ambre,
    Cassis,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Colors {
    pub base: u32,
    pub panel: u32,
    pub border: u32,
    pub selection: u32,
    pub foreground: u32,
    pub subtext: u32,
    pub muted: u32,
    pub primary: u32,
    pub secondary: u32,
    pub tertiary: u32,
    pub ansi: [u32; 16],
}

impl Theme {
    /// Keep the picker in the same order as the CLI and enum discriminants.
    pub fn choices() -> &'static [Self] {
        <Self as clap::ValueEnum>::value_variants()
    }

    pub const PRESETS: [Self; 6] = [
        Self::Rose,
        Self::Absinthe,
        Self::Azur,
        Self::Dore,
        Self::Ambre,
        Self::Cassis,
    ];

    pub fn name(self, plain: bool) -> &'static str {
        match self {
            Self::Terminal => "Terminal theme",
            Self::Rose if plain => "Vibes Rose",
            Self::Rose => "Vibes Rosé",
            Self::Absinthe => "Vibes Absinthe",
            Self::Azur => "Vibes Azur",
            Self::Dore if plain => "Vibes Dore",
            Self::Dore => "Vibes Doré",
            Self::Ambre => "Vibes Ambre",
            Self::Cassis => "Vibes Cassis",
        }
    }

    pub(crate) fn colors(self) -> &'static Colors {
        static COLLECTION: LazyLock<BTreeMap<Theme, Colors>> = LazyLock::new(|| {
            toml::from_str(include_str!("../../assets/themes/collection.toml"))
                .expect("valid bundled theme collection")
        });
        &COLLECTION[&self]
    }

    pub(super) fn presets(self) -> [(String, String); 2] {
        let c = self.colors();
        let name = self.name(false);
        let slug = self.name(true).to_ascii_lowercase().replace(' ', "-");
        let mut ghostty = format!(
            "# {name}\nbackground = #{:06X}\nforeground = #{:06X}\n\
             cursor-color = #{:06X}\ncursor-text = #{:06X}\n\
             selection-background = #{:06X}\nselection-foreground = #{:06X}\n\n",
            c.base, c.foreground, c.primary, c.base, c.selection, c.ansi[15]
        );
        let mut alacritty = format!(
            "# {name}\n[colors.primary]\nbackground = \"#{:06X}\"\nforeground = \"#{:06X}\"\n\n\
             [colors.cursor]\ncursor = \"#{:06X}\"\ntext = \"#{:06X}\"\n\n\
             [colors.selection]\nbackground = \"#{:06X}\"\ntext = \"#{:06X}\"\n",
            c.base, c.foreground, c.primary, c.base, c.selection, c.ansi[15]
        );
        let slots = [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ];
        for (i, color) in c.ansi.iter().enumerate() {
            if i == 0 || i == 8 {
                let group = if i == 0 { "normal" } else { "bright" };
                writeln!(alacritty, "\n[colors.{group}]").expect("write to string");
            }
            writeln!(ghostty, "palette = {i}=#{color:06X}").expect("write to string");
            writeln!(alacritty, "{} = \"#{color:06X}\"", slots[i % 8]).expect("write to string");
        }
        [
            (format!("ghostty/themes/{name}"), ghostty),
            (format!("alacritty/themes/{slug}.toml"), alacritty),
        ]
    }
}
