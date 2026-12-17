//! Background reconciliation reads only the ordered playlist-item IDs before
//! asking for the snippets of new entries. Video IDs can repeat in a playlist.
use super::*;
use crate::youtube::library::{MAX_TEXT, text_bytes};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};
use vibes::playback::MAX_QUEUE;

#[derive(Clone, Copy)]
pub(super) enum Operation<'a> {
    Owner,
    Ids(&'a PlaylistId, Option<&'a str>),
    Added(&'a str),
}

impl Operation<'_> {
    pub(super) fn build(&self, client: &Client) -> RequestBuilder {
        let (resource, query) = match self {
            Self::Owner => (
                "channels",
                form(&[
                    ("part", "id"),
                    ("mine", "true"),
                    ("fields", "items(id),nextPageToken"),
                ]),
            ),
            Self::Ids(id, page) => {
                let mut params = vec![
                    ("part", "id"),
                    ("playlistId", id.0.as_str()),
                    ("maxResults", "50"),
                    ("fields", "nextPageToken,items(id)"),
                ];
                if let Some(page) = page {
                    params.push(("pageToken", page));
                }
                ("playlistItems", form(&params))
            }
            Self::Added(ids) => (
                "playlistItems",
                form(&[
                    ("part", "id,snippet"),
                    ("id", *ids),
                    (
                        "fields",
                        "items(id,snippet(playlistId,title,videoOwnerChannelTitle,description,resourceId(kind,videoId)))",
                    ),
                ]),
            ),
        };
        client.get(format!("https://{YOUTUBE}/youtube/v3/{resource}?{query}"))
    }

    pub(super) fn limit(&self) -> usize {
        match self {
            Self::Added(_) => 512 * 1024,
            _ => 32 * 1024,
        }
    }
}

#[derive(Deserialize)]
struct IdPage {
    items: Vec<Id>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}
#[derive(Deserialize)]
struct Id {
    id: String,
}

pub(super) fn owner(bytes: &[u8]) -> Result<String, Error> {
    let ids: IdPage = serde_json::from_slice(bytes).map_err(|_| Error::Response)?;
    let [id] = ids.items.as_slice() else {
        return Err(Error::Response);
    };
    if ids.next.is_some() || !valid_entry(&id.id) {
        return Err(Error::Response);
    }
    Ok(id.id.clone())
}

pub(in crate::youtube) enum Job {
    Collection,
    Songs(PlaylistId, Arc<Vec<Row>>),
}

// One shared session allowance. A complete replacement of a 10,000-entry
// playlist needs 200 ID pages and up to 200 batches of new snippets.
#[derive(Clone)]
pub(super) struct Budget(Rc<Cell<u16>>);

impl Budget {
    pub(super) fn new() -> Self {
        Self(Rc::new(Cell::new(420)))
    }

    // Preloads and a running ID scan may overlap a foreground read. Propagate
    // service backpressure before either can start another automatic request.
    pub(super) fn observe(&self, error: &Error) {
        if matches!(error, Error::Busy | Error::Forbidden) {
            self.0.set(0);
        }
    }

    pub(super) fn check(&self) -> Result<(), Error> {
        if self.0.get() == 0 {
            Err(Error::Busy)
        } else {
            Ok(())
        }
    }

    fn charge(&self) -> Result<(), Error> {
        self.0.set(self.0.get().checked_sub(1).ok_or(Error::Busy)?);
        Ok(())
    }
}

impl Job {
    pub(super) async fn run(
        self,
        access: SharedAccess,
        mut endpoint: Option<Endpoint>,
        budget: Budget,
    ) -> Result<Option<Page>, Error> {
        self.fetch(async |op: Batch<'_>| {
            sleep(Duration::from_millis(500)).await;
            budget.charge()?;
            // Large lists can span a token rotation. Snapshot each batch separately.
            let token = access.borrow().token.clone();
            op.request(&token)
                .send(&mut endpoint)
                .await
                .inspect_err(|error| budget.observe(error))
        })
        .await
    }

    async fn fetch(
        self,
        mut read: impl AsyncFnMut(Batch) -> Result<Zeroizing<Vec<u8>>, Error>,
    ) -> Result<Option<Page>, Error> {
        let mut next: Option<String> = None;
        let mut tokens = HashSet::new();
        let mut text = 0;
        let mut rows = vec![];
        let mut ids = Vec::new();
        let mut seen = HashSet::new();
        loop {
            next = match &self {
                Self::Collection => {
                    let bytes = read(Batch::List(Read {
                        source: Source::Playlists,
                        page: next.as_deref(),
                    }))
                    .await?;
                    let page = Read {
                        source: Source::Playlists,
                        page: next.as_deref(),
                    }
                    .parse(&bytes)?;
                    text += text_bytes(&page.rows);
                    if text > MAX_TEXT || rows.len() + page.rows.len() > MAX_QUEUE {
                        return Err(Error::Response);
                    }
                    rows.extend(page.rows);
                    page.next
                }
                Self::Songs(id, _) => {
                    let bytes = read(Batch::Sync(Operation::Ids(id, next.as_deref()))).await?;
                    let page: IdPage =
                        serde_json::from_slice(&bytes).map_err(|_| Error::Response)?;
                    if page.items.len() > PAGE_SIZE || ids.len() + page.items.len() > MAX_QUEUE {
                        return Err(Error::Response);
                    }
                    for item in page.items {
                        if !valid_entry(&item.id) || !seen.insert(item.id.clone()) {
                            return Err(Error::Response);
                        }
                        ids.push(item.id);
                    }
                    page.next
                }
            };
            let Some(t) = &next else { break };
            if !printable(t, 1024) || !tokens.insert(t.clone()) || tokens.len() > 256 {
                return Err(Error::Response);
            }
        }
        let Self::Songs(id, old) = self else {
            if rows
                .iter()
                .any(|r| !seen.insert(r.playlist.as_ref().map(|p| p.0.clone()).unwrap_or_default()))
            {
                return Err(Error::Response);
            }
            return Ok(Some(Page {
                source: Source::Playlists,
                rows,
                next: None,
            }));
        };
        if old.iter().filter_map(|r| r.entry.as_ref()).eq(&ids) {
            return Ok(None);
        }
        let source = Source::Entries(id);
        let mut known: HashMap<_, _> = old
            .iter()
            .filter_map(|r| Some((r.entry.as_deref()?, r)))
            .collect();
        let missing: Vec<_> = ids
            .iter()
            .map(String::as_str)
            .filter(|id| !known.contains_key(id))
            .collect();
        let mut added = HashMap::new();
        for group in missing.chunks(PAGE_SIZE) {
            let bytes = read(Batch::Sync(Operation::Added(&group.join(",")))).await?;
            let batch = Read {
                source: source.clone(),
                page: None,
            }
            .parse_response(&bytes, true)?;
            text += text_bytes(&batch.rows);
            if batch.next.is_some() || batch.rows.len() != group.len() || text > MAX_TEXT {
                return Err(Error::Response);
            }
            for row in batch.rows {
                let key = row.entry.as_ref().ok_or(Error::Response)?;
                if !group.contains(&key.as_str()) || added.insert(key.clone(), row).is_some() {
                    return Err(Error::Response);
                }
            }
        }
        for key in ids {
            let row = added
                .remove(&key)
                .or_else(|| known.remove(key.as_str()).cloned())
                .ok_or(Error::Response)?;
            rows.push(row);
        }
        if text_bytes(&rows) > MAX_TEXT {
            return Err(Error::Response);
        }
        Ok(Some(Page {
            source,
            rows,
            next: None,
        }))
    }
}

enum Batch<'a> {
    List(Read<'a>),
    Sync(Operation<'a>),
}

impl Batch<'_> {
    fn request<'a>(&'a self, token: &'a str) -> Request<'a> {
        match self {
            Self::List(read) => Request::Data(token, read),
            Self::Sync(op) => Request::Sync(token, *op),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_allowance_is_shared_and_never_wraps() {
        let budget = Budget::new();
        let other = budget.clone();
        for _ in 0..420 {
            budget.charge().unwrap();
        }
        assert!(matches!(other.charge(), Err(Error::Busy)));
        assert!(matches!(budget.charge(), Err(Error::Busy)));
    }

    #[test]
    fn quota_errors_stop_other_background_work_before_its_next_request() {
        for error in [Error::Busy, Error::Forbidden] {
            let budget = Budget::new();
            let pending = budget.clone();
            budget.observe(&Error::Response);
            pending.check().unwrap();
            budget.observe(&error);
            assert_eq!(pending.check(), Err(Error::Busy));
            assert_eq!(pending.charge(), Err(Error::Busy));
        }
    }

    fn songs() -> Job {
        let id = PlaylistId("PL1".into());
        let page=Read{source:Source::Entries(id.clone()),page:None}.parse(br#"{"items":[
            {"id":"A","snippet":{"title":"First","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}},
            {"id":"B","snippet":{"title":"Old"}},
            {"id":"C","snippet":{"title":"Last","resourceId":{"kind":"youtube#video","videoId":"aZ03x-_9876"}}}
        ]}"#).unwrap();
        Job::Songs(id, Arc::new(page.rows))
    }

    #[test]
    fn identity_must_be_unambiguous_and_ids_use_only_the_fixed_api() {
        assert_eq!(owner(br#"{"items":[{"id":"one"}]}"#).unwrap(), "one");
        assert!(owner(br#"{"items":[{"id":"one"},{"id":"two"}]}"#).is_err());
        assert!(owner(br#"{"items":[{"id":"one"}],"nextPageToken":"two"}"#).is_err());
        let client = https().unwrap().build().unwrap();
        let request = Request::Sync("TOKEN", Operation::Added("abc==,id&part=fake"))
            .build(&client)
            .build()
            .unwrap();
        let params: HashMap<_, _> = request.url().query_pairs().collect();
        assert_eq!(params["id"], "abc==,id&part=fake");
        assert_eq!(params["part"], "id,snippet");
        assert!(!params.contains_key("playlistId"));
        assert!(!request.url().as_str().contains("TOKEN"));
    }

    #[tokio::test]
    async fn only_new_snippets_are_fetched_and_reordered_by_occurrence() {
        let mut calls = 0;
        let result=songs().fetch(async |batch:Batch<'_>| {
            calls+=1;
            let response=match batch{
                Batch::Sync(Operation::Ids(_,None))=>r#"{"items":[{"id":"C"},{"id":"N"}],"nextPageToken":"p"}"#,
                Batch::Sync(Operation::Ids(_,Some("p")))=>r#"{"items":[{"id":"X"},{"id":"A"}]}"#,
                Batch::Sync(Operation::Added("N,X"))=>r#"{"items":[{"id":"X","snippet":{"playlistId":"PL1","title":"Two"}},{"id":"N","snippet":{"playlistId":"PL1","title":"One"}}]}"#,
                _=>panic!("unexpected request"),
            };
            Ok(Zeroizing::new(response.as_bytes().to_vec()))
        }).await.unwrap().unwrap();
        assert_eq!(calls, 3);
        assert_eq!(
            result
                .rows
                .iter()
                .map(|r| r.title.as_str())
                .collect::<Vec<_>>(),
            ["Last", "One", "Two", "First"]
        );
        assert!(result.rows[0].track.is_some() && result.rows[0].track == result.rows[3].track);
    }

    #[tokio::test]
    async fn unchanged_uses_one_id_read_and_invalid_changes_never_publish() {
        let result = songs()
            .fetch(async |batch: Batch<'_>| {
                assert!(matches!(batch, Batch::Sync(Operation::Ids(_, None))));
                Ok(Zeroizing::new(
                    br#"{"items":[{"id":"A"},{"id":"B"},{"id":"C"}]}"#.to_vec(),
                ))
            })
            .await
            .unwrap();
        assert!(result.is_none());
        for body in [
            r#"{"items":[{"id":"A"},{"id":"A"}]}"#,
            r#"{"items":[{"id":"injected,id"}]}"#,
            r#"{"items":[],"nextPageToken":"same"}"#,
            r#"{"items":[{"id":"N"}]}"#,
        ] {
            let result = songs()
                .fetch(async |batch: Batch<'_>| {
                    let response = if matches!(batch, Batch::Sync(Operation::Added(_))) {
                        r#"{"items":[{"id":"N","snippet":{"playlistId":"PL2","title":"Other"}}]}"#
                    } else {
                        body
                    };
                    Ok(Zeroizing::new(response.as_bytes().to_vec()))
                })
                .await;
            assert!(matches!(result, Err(Error::Response)));
        }
    }
}
