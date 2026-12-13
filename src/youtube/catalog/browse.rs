//! Anonymous provider snapshots. Only titles and local indices reach the TUI.
use super::{FAILED, Row, Song, clean, json, request};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use vibes::app::music::MusicPage;

pub const GROUPS: [&str; 3] = ["Home", "Explore", "Charts"];

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Album,
    Artist,
    Playlist,
    Mood,
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
pub struct Target {
    folder: Kind,
    pub key: String,
}

impl Target {
    pub fn label(&self) -> &'static str {
        match self.folder {
            Kind::Album => "Album",
            Kind::Artist => "Artist",
            Kind::Playlist => "Playlist",
            Kind::Mood => "Mood / genre",
        }
    }

    pub async fn fetch(&self) -> Result<Vec<Card>, &'static str> {
        let data = request(&json!({"kind":"folder","folder":self.folder,"key":self.key})).await?;
        cards(serde_json::from_slice(&data).map_err(|_| FAILED)?)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCard {
    Song(Song),
    Folder {
        title: String,
        #[serde(flatten)]
        target: Target,
    },
}

#[derive(Clone)]
pub enum Card {
    Song(Row),
    Folder(String, Target),
}

pub struct Shelf {
    pub title: String,
    pub cards: Vec<Card>,
    pub page: Option<Arc<MusicPage>>,
}

fn cards(raw: Vec<RawCard>) -> Result<Vec<Card>, &'static str> {
    if raw.len() > 100 {
        return Err(FAILED);
    }
    let mut result = Vec::new();
    for item in raw {
        match item {
            RawCard::Song(song) => {
                let row = song.into_row()?;
                if !row.title.trim().is_empty() {
                    result.push(Card::Song(row));
                }
            }
            RawCard::Folder { title, target } => {
                if !(1..=256).contains(&target.key.len())
                    || !target
                        .key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_=%".contains(&b))
                {
                    return Err(FAILED);
                }
                let title = clean(title.trim());
                if !title.trim().is_empty() {
                    result.push(Card::Folder(title, target));
                }
            }
        }
    }
    Ok(result)
}

pub(in crate::youtube) fn parse(data: &[u8]) -> Result<Vec<Shelf>, &'static str> {
    #[derive(Deserialize)]
    struct Section {
        title: String,
        cards: Vec<RawCard>,
    }
    let raw: Vec<Section> = serde_json::from_slice(data).map_err(|_| FAILED)?;
    if raw.len() > 32 {
        return Err(FAILED);
    }
    let mut shelves = Vec::new();
    for section in raw {
        let title = clean(section.title.trim());
        let cards = cards(section.cards)?;
        if !title.trim().is_empty() && !cards.is_empty() {
            shelves.push(Shelf {
                title,
                cards,
                page: None,
            });
        }
    }
    Ok(shelves)
}

pub struct Feed {
    pub shelves: Vec<Shelf>,
    pub body: Arc<str>,
}

pub async fn sections(group: usize) -> Result<Feed, &'static str> {
    let name = GROUPS.get(group).ok_or(FAILED)?.to_ascii_lowercase();
    let body = request(&json!({"kind":"sections","group":name})).await?;
    Ok(Feed {
        shelves: parse(&body)?,
        body: String::from_utf8(body).map_err(|_| FAILED)?.into(),
    })
}
