//! Spotify catalog reads for the signed-in player. Never follow provider-supplied URLs.
use super::*;
use serde_json::Value;

pub struct Catalog(pub(super) Session);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    Playlists,
    Search(String),
    Album(String),
    Artist(String),
    Playlist(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Track,
    Album,
    Artist,
    Playlist,
}

pub struct Record {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub artist: Option<String>,
    pub duration: Option<u32>,
    pub available: bool,
}

impl Query {
    fn path(&self, offset: usize) -> Result<String> {
        let path = match self {
            Self::Search(text) if !text.trim().is_empty() && text.len() <= 1024 => {
                let query = Serializer::new(String::new())
                    .append_pair("q", text)
                    .finish();
                return Ok(format!(
                    "search?{query}&type=track,album,artist,playlist&limit=10"
                ));
            }
            Self::Playlists => "me/playlists".into(),
            Self::Album(id) if valid_id(id) => format!("albums/{id}/tracks"),
            Self::Artist(id) if valid_id(id) => format!("artists/{id}/albums"),
            Self::Playlist(id) if valid_id(id) => format!("playlists/{id}/items"),
            _ => return Err(BAD),
        };
        Ok(format!("{path}?limit=20&offset={offset}"))
    }
    fn decode(&self, raw: &[u8], rows: &mut Vec<Record>) -> Result<usize> {
        let page: Value = parse(raw)?;
        if matches!(self, Self::Search(_)) {
            for (key, kind) in [
                ("tracks", Kind::Track),
                ("albums", Kind::Album),
                ("artists", Kind::Artist),
                ("playlists", Kind::Playlist),
            ] {
                if let Some(items) = page[key]["items"].as_array() {
                    rows.extend(items.iter().take(10).filter_map(|v| record(v, kind)));
                }
            }
            return Ok(0);
        }
        let items = page["items"]
            .as_array()
            .filter(|v| v.len() <= 20)
            .ok_or(BAD)?;
        rows.extend(items.iter().filter_map(|v| match self {
            Self::Playlists => record(v, Kind::Playlist),
            Self::Artist(_) => record(v, Kind::Album),
            Self::Playlist(_) => record(v.get("item").or_else(|| v.get("track"))?, Kind::Track),
            _ => record(v, Kind::Track),
        }));
        Ok(if page["next"].is_string() {
            items.len()
        } else {
            0
        })
    }
}

fn record(v: &Value, kind: Kind) -> Option<Record> {
    let id = v["id"].as_str()?;
    if !valid_id(id) || v["is_local"] == true || v["type"] == "episode" {
        return None;
    }
    let artist = v["artists"].as_array().map(|list| {
        list.iter()
            .take(8)
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(", ")
    });
    Some(Record {
        kind,
        id: id.into(),
        name: v["name"].as_str()?.into(),
        artist,
        duration: v["duration_ms"]
            .as_u64()
            .and_then(|ms| u32::try_from(ms / 1000).ok()),
        available: v["is_playable"] != false && v["restrictions"].is_null(),
    })
}

impl Catalog {
    pub async fn read(&self, query: Query) -> Result<Vec<Record>> {
        let mut rows = vec![];
        let mut cache = None;
        let mut offset = 0;
        for _ in 0..10 {
            if Instant::now() >= self.0.expires {
                return Err(EXPIRED);
            }
            let path = query.path(offset)?;
            let raw = match Request::Catalog(&path, &self.0.token)
                .send(&mut cache)
                .await?
            {
                Reply::Data(raw) => raw,
                Reply::Notice(message) => return Err(Error(message)),
            };
            let count = query.decode(&raw, &mut rows)?;
            if count == 0 {
                break;
            }
            offset += count;
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_queries_and_mixed_results() {
        assert_eq!(Query::Playlist("../me".into()).path(0), Err(BAD));
        assert!(
            Query::Search("a &b".into())
                .path(0)
                .unwrap()
                .starts_with("search?q=a+%26b&")
        );
        let mut rows = vec![];
        Query::Search("x".into()).decode(br#"{"tracks":{"items":[null,{"id":"1234567890123456789012","name":"ok","duration_ms":4567}]},"albums":{"items":[{"id":"1234567890123456789012","name":"x"}]},"artists":{"items":[null]},"playlists":{"items":[{"id":"bad","name":"x"}]}}"#,&mut rows).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].duration, Some(4));
        assert_eq!(rows[1].kind, Kind::Album);
        let count=Query::Playlist(String::new()).decode(br#"{"items":[{"item":null},{"track":{"id":"1234567890123456789012","name":"legacy"}},{"item":{"id":"1234567890123456789012","name":"new"}}],"next":"https://invalid"}"#,&mut rows).unwrap();
        assert_eq!((count, rows.len()), (3, 4));
    }
}
