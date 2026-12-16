//! Public and session-only provider snapshots. Only titles and local indices reach the TUI.
use super::{FAILED, Row, Song, clean, fetch, json};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use vibes::{app::music::MusicPage, navigation::SearchTab};

pub const GROUPS: [&str; 3] = ["Home", "Explore", "Charts"];

#[derive(Clone)]
pub struct BrowseSession {
    pub file: std::path::PathBuf,
    pub channel: String,
}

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
    // This capability must never be selectable by data from disk or the network.
    #[serde(skip)]
    personal: bool,
}

impl Target {
    pub fn is_personal(&self) -> bool {
        self.personal
    }

    pub fn category(&self) -> Option<SearchTab> {
        match self.folder {
            Kind::Album => Some(SearchTab::Albums),
            Kind::Artist => Some(SearchTab::Artists),
            Kind::Playlist => Some(SearchTab::Playlists),
            Kind::Mood => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self.folder {
            Kind::Album => "Album",
            Kind::Artist => "Artist",
            Kind::Playlist => "Playlist",
            Kind::Mood => "Mood / genre",
        }
    }

    pub async fn fetch(&self, account: Option<&BrowseSession>) -> Result<Vec<Card>, &'static str> {
        let body = json!({"kind":"folder","folder":self.folder,"key":self.key});
        let session = if self.personal {
            Some(account.ok_or(FAILED)?)
        } else {
            None
        };
        let data = fetch(&body, session).await?;
        cards(
            serde_json::from_slice(&data).map_err(|_| FAILED)?,
            self.personal,
        )
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCard {
    Song(Song),
    Folder {
        title: String,
        detail: Option<String>,
        #[serde(flatten)]
        target: Target,
    },
}

#[derive(Clone)]
pub enum Card {
    Song(Row),
    Folder(String, Target, Option<String>),
}

pub struct Shelf {
    pub title: String,
    pub cards: Vec<Card>,
    pub page: Option<Arc<MusicPage>>,
}

pub(in crate::youtube) fn search(data: &[u8], personal: bool) -> Result<Vec<Card>, &'static str> {
    let results = cards(serde_json::from_slice(data).map_err(|_| FAILED)?, personal)?;
    if results
        .iter()
        .any(|card| matches!(card, Card::Folder(_, t, _) if t.category().is_none()))
    {
        return Err(FAILED);
    }
    Ok(results)
}

fn cards(raw: Vec<RawCard>, personal: bool) -> Result<Vec<Card>, &'static str> {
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
            RawCard::Folder {
                title,
                mut target,
                detail,
            } => {
                target.personal = personal;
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
                    let detail = detail.map(|s| clean(s.trim())).filter(|s| !s.is_empty());
                    result.push(Card::Folder(title, target, detail));
                }
            }
        }
    }
    Ok(result)
}

pub(in crate::youtube) fn parse(data: &[u8]) -> Result<Vec<Shelf>, &'static str> {
    shelves(data, false)
}

fn shelves(data: &[u8], personal: bool) -> Result<Vec<Shelf>, &'static str> {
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
        let cards = cards(section.cards, personal)?;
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
    pub public_body: Option<Arc<str>>,
}

impl Feed {
    pub fn from_response(body: Vec<u8>, personal: bool) -> Result<Self, &'static str> {
        let shelves = shelves(&body, personal)?;
        let public_body = if personal {
            None
        } else {
            Some(String::from_utf8(body).map_err(|_| FAILED)?.into())
        };
        Ok(Self {
            shelves,
            public_body,
        })
    }
}

pub async fn sections(group: usize, account: Option<&BrowseSession>) -> Result<Feed, &'static str> {
    let name = GROUPS.get(group).ok_or(FAILED)?.to_ascii_lowercase();
    let body = fetch(&json!({"kind":"sections","group":name}), account).await?;
    Feed::from_response(body, account.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_access_is_inherited_from_the_request_only() {
        let data = br#"[{"title":"Listen again","cards":[
            {"title":"Mix","key":"RD0123456789","folder":"playlist","personal":true},
            {"title":"Album","key":"MPRE01234567","folder":"album","personal":true}
        ]}]"#;
        let public = Feed::from_response(data.to_vec(), false).unwrap();
        let personal = Feed::from_response(data.to_vec(), true).unwrap();
        assert!(public.public_body.is_some() && personal.public_body.is_none());
        let [Card::Folder(_, first, _), Card::Folder(_, second, _)] =
            public.shelves[0].cards.as_slice()
        else {
            panic!("expected two public folders");
        };
        let [Card::Folder(_, mix, _), Card::Folder(_, album, _)] =
            personal.shelves[0].cards.as_slice()
        else {
            panic!("expected two personal folders");
        };
        assert!(!first.personal && !second.personal);
        assert!(mix.personal && mix != first);
        assert!(album.personal && album != second);
        let nested = br#"[{"title":"Artist","key":"UC0123456789012345678901","folder":"artist","personal":false}]"#;
        for parent in [album, second] {
            let child = cards(serde_json::from_slice(nested).unwrap(), parent.personal).unwrap();
            let Card::Folder(_, target, _) = &child[0] else {
                panic!("expected artist")
            };
            assert_eq!(target.personal, parent.personal);
        }
    }
}
