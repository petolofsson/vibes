//! Hidden results stay outside the session library until the pane opens.
use super::info::Recent;
use crate::youtube::{
    api::Row,
    catalog,
    external::TrackId,
    library::{Library, MAX_LISTS},
};
use futures_util::future::LocalBoxFuture;
use std::{collections::HashMap, sync::Arc, time::Duration};
use vibes::app::{
    App,
    music::{CatalogQuery, MusicPage},
};
use vibes::provider::Item;

type ResultRows = Result<Vec<Row>, &'static str>;

#[derive(Default)]
pub(super) struct Related {
    target: Option<u16>,
    visible: bool,
    pending: Recent<Vec<Row>>,
    read: Option<LocalBoxFuture<'static, ResultRows>>,
    cache: HashMap<TrackId, Arc<MusicPage>>,
}

impl Related {
    pub fn sync(
        &mut self,
        app: &mut App,
        library: &mut Library,
        permitted: bool,
        preload: Option<u16>,
    ) {
        let pane = app.related_target();
        let visible = pane.is_some();
        let target = pane.or(preload).filter(|_| permitted);
        if self.target == target && self.visible == visible {
            return;
        }
        let recording = |id| library.recording(id);
        let key = target.and_then(recording);
        let reuse = self.read.is_some() && key.is_some() && self.target.and_then(recording) == key;
        self.visible = visible;
        self.target = target;
        if !reuse {
            self.read = None;
        }
        let (Some(id), Some(key)) = (target, key) else {
            return;
        };
        if let Some(page) = self.cache.get(key) {
            if visible {
                Self::show(app, library, id, page);
            }
            return;
        }
        if self.cache.len() >= MAX_LISTS {
            if visible {
                app.display_related(id, None, "Related session limit reached");
            }
            return;
        }
        if visible {
            if let Some(rows) = self.pending.take(key) {
                self.complete(app, library, Ok(rows));
                return;
            }
            app.display_related(id, None, "Loading recommendations...");
        } else if self.pending.get(key).is_some() {
            return;
        }
        if reuse {
            return;
        }
        let Some(query) = catalog::Query::new(&CatalogQuery::Picks(Some(id)), library) else {
            return;
        };
        let account = library.browse_session.clone();
        self.read = Some(Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            query.fetch(account.as_ref()).await
        }));
    }

    // A playlist and a catalog result can refer to the same recording with
    // different session IDs. Prefer the first queued occurrence at display
    // time, keeping the cached catalog page independent of queue edits.
    fn show(app: &mut App, library: &Library, id: u16, page: &Arc<MusicPage>) {
        let mut queued = HashMap::new();
        for entry in app.player.queue() {
            let at = entry.track.get();
            if let Some(key) = library.recording(at) {
                queued.entry(key).or_insert(at);
            }
        }
        let mut view = page.clone();
        for (index, row) in page.rows.iter().enumerate() {
            if let Item::Track(at) = row.item
                && let Some(key) = library.recording(at)
                && let Some(&known) = queued.get(key)
                && known != at
            {
                Arc::make_mut(&mut view).rows[index].item = Item::Track(known);
            }
        }
        if !Arc::ptr_eq(&view, page) {
            let view = Arc::make_mut(&mut view);
            view.positions = view
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| (row.item, i))
                .collect();
        }
        app.display_related(id, Some(&view), "No related tracks");
    }

    pub fn retry(&mut self) {
        if self.read.is_none() {
            self.target = None;
        }
    }

    pub async fn next(&mut self) -> ResultRows {
        match &mut self.read {
            Some(read) => read.await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, library: &mut Library, result: ResultRows) {
        self.read = None;
        let Some(id) = self.target else {
            return;
        };
        let Some(seed) = library.recording(id).cloned() else {
            return;
        };
        if !self.visible {
            if let Ok(rows) = result {
                self.pending.insert(seed, rows);
            }
            return;
        }
        if app.related_target() != Some(id) {
            return;
        }
        match result
            .inspect_err(|_| crate::diagnostics::log::warn("related", "lookup_failed"))
            .and_then(|mut rows| {
                rows.retain(|r| r.track.is_some() && r.track.as_ref() != Some(&seed));
                if rows.is_empty() {
                    return Err("No related tracks. Retry");
                }
                library.radio(rows).ok_or("Session library full")
            }) {
            Ok(page) => {
                Self::show(app, library, id, &page);
                self.cache.insert(seed, page);
            }
            Err(status) => app.display_related(id, None, status),
        }
    }
}

#[cfg(test)]
#[tokio::test]
async fn pending_recommendations_follow_only_the_same_recording() {
    use futures_util::FutureExt;
    let mut library = Library::default();
    let row = Row {
        title: "Same title".into(),
        track: TrackId::parse("aZ03x-_9876".into()),
        ..Row::default()
    };
    let other = Row {
        track: TrackId::parse("bZ03x-_9876".into()),
        ..row.clone()
    };
    library.radio(vec![row.clone(), row, other]).unwrap();
    for (id, reuse) in [(2, true), (3, false)] {
        let mut app = App::music(Default::default(), true);
        let mut related = Related {
            target: Some(1),
            read: Some(Box::pin(async { Ok(vec![]) })),
            ..Related::default()
        };
        related.sync(&mut app, &mut library, true, Some(id));
        assert_eq!(related.next().now_or_never().is_some(), reuse);
    }
}
