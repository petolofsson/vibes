//! Original, finite fixtures. All routes refer to the same immutable catalog.
use crate::clean;
use std::borrow::Cow;

pub const NIGHT: u16 = 36;
pub const WINDOW: u16 = 4;
pub const PAGE: usize = 50;
pub const PLAYLISTS: [&str; 3] = ["Bus rides", "After dark", "Rainy days"];
pub const LYRICS: &[(u32, &str)] = &[
    (0, "Glass catches the sky"),
    (32, "A town slips by"),
    (64, "Green lights on the river"),
    (71, "Hands on the rail"),
    (77, "Count every window"),
    (83, "Watch the light turn pale"),
    (98, "Wheels on the wire"),
    (125, "A bell in the rain"),
    (158, "Hold the door open"),
    (182, "Till we meet again"),
    (205, "Glass catches the sky"),
    (231, "A town slips by"),
];
const TRACKS: [(&str, u32); 24] = [
    ("Sleepers", 137),
    ("East Platform", 201),
    ("South of Dawn", 303),
    ("Window Seat", 258),
    ("Railway Glass", 148),
    ("Signal Lights", 226),
    ("Twin Rivers", 241),
    ("Semaphore", 198),
    ("The Last Bridge", 322),
    ("Green Lamp", 156),
    ("Westbound", 75),
    ("Snow in May", 158),
    ("Lost Minutes", 193),
    ("Overpass", 176),
    ("Near Home", 217),
    ("First Birds", 232),
    ("Half Past Blue", 270),
    ("Footpath", 186),
    ("Red Letters", 154),
    ("Old Harbour", 116),
    ("Beyond the Mill", 205),
    ("Morning Shift", 177),
    ("End of the Line", 245),
    ("A Quiet Return", 213),
];
const EXTRAS: [(&str, &str); 7] = [
    ("海辺の駅 🚉", "灯台"),
    ("Café sur la mer", "Éloïse"),
    ("موج البحر", "سلمى"),
    ("Signals 👩‍🚀", "Luna"),
    (
        "We took the last train across the coast and followed the river all the way home",
        "",
    ),
    (
        "\x1b]52;c;blocked\x07\x1b[2J\u{202e}Field recording",
        "Test signal",
    ),
    ("", "North Ferry"),
];
const ARTISTS: [&str; 5] = [
    "North Ferry",
    "Juniper",
    "Evening Maps",
    "The Current",
    "Southbank",
];
const PLACES: [&str; 8] = [
    "Gardens", "Crossing", "Harbour", "Tides", "Train", "Roads", "Letters", "Skies",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum Item {
    Album(u16),
    Track(u16),
    Artist(u16),
    Playlist(u16),
    Folder(u16),
    More,
}

impl Item {
    pub fn title(self) -> Cow<'static, str> {
        match self {
            Self::Album(NIGHT) => "Night Lines".into(),
            Self::Album(i) => format!(
                "Night {} / {:02}",
                PLACES[(i as usize + 17) % 8],
                i.div_ceil(8)
            )
            .into(),
            Self::Track(i) => {
                let t = track(i).0;
                if t.is_empty() {
                    "Untitled".into()
                } else if (101..=107).contains(&i) {
                    // The extra fixtures exercise untrusted terminal control strings.
                    clean(t).into()
                } else {
                    t.into()
                }
            }
            Self::Artist(i) => ARTISTS
                .get(i as usize)
                .copied()
                .unwrap_or("Unknown artist")
                .into(),
            Self::Playlist(i) => PLAYLISTS
                .get(i as usize)
                .copied()
                .unwrap_or("Untitled")
                .into(),
            Self::Folder(_) => "Collection".into(),
            Self::More => "Load more results".into(),
        }
    }

    pub fn artist(self) -> Option<u16> {
        match self {
            Self::Album(1..=42) | Self::Track(1..=24) => Some(0),
            Self::Album(i) => Some(1 + i % 4),
            Self::Track(0 | 25..=106) => None,
            Self::Track(i) => Self::Album(1 + (i - 101) / 6).artist(),
            _ => None,
        }
    }

    pub fn subtitle(self) -> Cow<'static, str> {
        match self {
            Self::Track(i @ 101..=107) => {
                let name = EXTRAS[(i - 101) as usize].1;
                if name.is_empty() {
                    "Unknown artist".into()
                } else {
                    clean(name).into()
                }
            }
            Self::Artist(_) => "Artist".into(),
            Self::Playlist(_) => "Playlist".into(),
            Self::More => "".into(),
            _ => self
                .artist()
                .map_or_else(|| "".into(), |id| Self::Artist(id).title()),
        }
    }

    pub fn matches(self, query: &str) -> bool {
        query.is_empty()
            || self.title().to_lowercase().contains(query)
            || self.subtitle().to_lowercase().contains(query)
    }
}

pub fn track(id: u16) -> (&'static str, u32) {
    match id {
        1..=24 => TRACKS[(id - 1) as usize],
        101..=107 => (EXTRAS[(id - 101) as usize].0, 170 + u32::from(id % 60)),
        108.. => TRACKS[((id - 101) % 24) as usize],
        _ => ("", 0),
    }
}

pub fn albums() -> impl Iterator<Item = Item> {
    // Interleave artists. The first 100 contain all 42 North Ferry albums.
    (1u16..=120).map(|p| {
        Item::Album(match p {
            1..=84 if p % 2 == 1 => p.div_ceil(2),
            1..=84 => 42 + p / 2,
            _ => p,
        })
    })
}

pub fn album_tracks(id: u16) -> Vec<Item> {
    if id == NIGHT {
        return (1..=24).map(Item::Track).collect();
    }
    if !(1..=120).contains(&id) {
        return Vec::new();
    }
    let start = 101 + (id - 1) * 6;
    (start..start + 6).map(Item::Track).collect()
}

pub fn search(query: &str) -> Vec<Item> {
    let q = query.trim().to_lowercase();
    albums()
        .chain((0..5).map(Item::Artist))
        .chain((0..3).map(Item::Playlist))
        .chain((1..=24).chain(101..=107).map(Item::Track))
        .filter(|i| i.matches(&q))
        .collect()
}

pub fn playlist(id: u16) -> Vec<Item> {
    (1..=24).filter(|n| n % 3 == id).map(Item::Track).collect()
}
