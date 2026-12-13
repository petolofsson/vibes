//! Speculate only on a settled selection. Never follow a continuation until
//! the user opens a playlist, and never assign track IDs to unopened rows.
use super::{super::library::Library, Account, Error, Page, Read, Source};
use futures_util::future::LocalBoxFuture;
use std::{collections::VecDeque, time::Duration};
use tokio::time::{Instant, sleep_until};
use vibes::app::App;

const DWELL: Duration = Duration::from_millis(450);
const MAX_READS: usize = 16;
const MAX_BATCHES: usize = 4;

pub(super) type Batch = LocalBoxFuture<'static, Result<Page, Error>>;

#[derive(Default)]
pub(super) struct Preload {
    selected: Option<(usize, u16)>,
    scheduled: Option<(Instant, Read<'static>)>,
    reading: Option<(Source, Batch)>,
    ready: VecDeque<Page>,
    reads: usize,
}

impl Preload {
    pub fn sync(&mut self, app: &App, library: &Library) {
        let target = app.highlighted_playlist();
        if self.selected == target {
            return;
        }
        self.selected = target;
        self.reading = None;
        self.scheduled = None;
        if self.reads < MAX_READS
            && let Some((collection, index)) = target
            && let Some(query) = library.entries(collection, index)
            && library.cached(&query.source).is_none()
            && library
                .cache
                .as_ref()
                .and_then(|c| c.get(&query.source))
                .is_none()
            && !self.ready.iter().any(|page| page.source == query.source)
        {
            self.scheduled = Some((Instant::now() + DWELL, query));
        }
    }

    // Both the deadline and the HTTP future survive unrelated UI events.
    // Changing the selected playlist or dropping this session cancels them.
    pub async fn advance(&mut self, account: &mut impl Account) -> Result<(), Error> {
        if let Some((deadline, _)) = &self.scheduled {
            sleep_until(*deadline).await;
            if let Some((_, query)) = self.scheduled.take() {
                self.reads += 1;
                let source = query.source.clone();
                self.reading = Some((source, Box::pin(account.preload(query))));
            }
        }
        let Some((_, read)) = &mut self.reading else {
            return std::future::pending().await;
        };
        let result = read.await;
        self.reading = None;
        match result {
            Ok(page) => {
                if self.ready.len() == MAX_BATCHES {
                    self.ready.pop_front();
                }
                self.ready.push_back(page);
            }
            Err(Error::Expired) => return Err(Error::Expired),
            // Stop speculative traffic after a failure. Explicit opens retain
            // the normal foreground error and retry handling.
            Err(_) => self.reads = MAX_READS,
        }
        Ok(())
    }

    pub fn invalidate(&mut self) {
        self.selected = None;
        self.reading = None;
        self.scheduled = None;
        self.ready.clear();
    }

    pub fn stop(&mut self) {
        self.invalidate();
        self.reads = MAX_READS;
    }

    pub fn take(&mut self, source: &Source) -> Option<Batch> {
        self.scheduled = None;
        if let Some((target, read)) = self.reading.take()
            && target == *source
        {
            return Some(read);
        }
        let at = self.ready.iter().position(|page| page.source == *source)?;
        let page = self.ready.remove(at)?;
        Some(Box::pin(std::future::ready(Ok(page))))
    }
}
