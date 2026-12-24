use super::super::{api::Post, library::Library};
use super::*;
use futures_util::future::LocalBoxFuture;
use vibes::app::App;

const FRESH: Duration = Duration::from_secs(300);

struct Page {
    fetched: Instant,
    posts: Vec<Post>,
    status: &'static str,
}

type ReadResult = Result<Vec<Post>, Error>;

#[derive(Default)]
pub(super) struct Thread {
    track: Option<u16>,
    pending: Option<TrackId>,
    cache: info::Recent<Page>,
    retry_after: Option<Instant>,
    parents: Vec<(String, usize)>,
    opened: Option<usize>,
    read: Option<LocalBoxFuture<'static, ReadResult>>,
    draft: Option<(u16, Option<usize>, Option<String>)>,
}

impl Thread {
    pub fn sync(
        &mut self,
        app: &mut App,
        library: &Library,
        account: &impl Account,
        preload: Option<u16>,
    ) {
        let target = app.comments_target();
        // Keep the displayed ordering and parent IDs stable while reading
        // a thread or composing. Recheck freshness on the next visit.
        if self.track == target && target.is_some() {
            let opened = app.thread_target().map(|(_, i)| i);
            if opened == self.opened {
                return;
            }
            self.opened = opened;
            self.pending = None;
            self.read = None;
            if let Some((parent, count)) = opened.and_then(|i| self.parents.get(i))
                && *count > 0
                && let Some(track) = target.and_then(|i| library.track(i)?.track.clone())
            {
                self.read = Some(Box::pin(account.comments(track, Some(parent.clone()))));
            }
            return;
        }
        if target.is_none()
            && self.track.is_some()
            && self.read.is_none()
            && matches!(app.layer, Some(vibes::app::Layer::Help(_)))
        {
            return;
        }
        self.track = target;
        self.opened = None;
        self.parents.clear();
        let hidden = preload.filter(|_| {
            app.public_comments() && self.retry_after.is_none_or(|t| Instant::now() >= t)
        });
        let key = target
            .or(hidden)
            .and_then(|id| library.track(id)?.track.as_ref());
        if self.pending.as_ref() != key || key.is_none() {
            self.read = None;
            self.pending = None;
        }
        let Some(key) = key else { return };
        if let Some(page) = self.cache.get(key).filter(|p| p.fetched.elapsed() < FRESH) {
            if target.is_some() {
                self.display(app, page.posts.clone(), page.status);
            }
            return;
        }
        if target.is_some() {
            app.display_comments(target, vec![], "Loading comments...");
        }
        if self.read.is_none() {
            self.pending = Some(key.clone());
            let read = account.comments(key.clone(), None);
            self.read = Some(Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                read.await
            }));
        }
    }

    fn display(&mut self, app: &mut App, posts: Vec<Post>, status: &'static str) {
        let (parents, messages) = posts
            .into_iter()
            .map(|p| ((p.id, p.message.replies), p.message))
            .unzip();
        self.parents = parents;
        app.display_comments(self.track, messages, status);
    }

    pub async fn next(&mut self) -> ReadResult {
        match &mut self.read {
            Some(read) => read.await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, result: ReadResult) -> Result<(), Error> {
        self.read = None;
        let cacheable = matches!(result, Ok(_) | Err(Error::CommentsDisabled));
        let (posts, status) = match result.inspect_err(Error::warn) {
            Ok(messages) if messages.is_empty() => (
                vec![],
                if self.opened.is_some() {
                    "No visible replies"
                } else {
                    "No public comments yet"
                },
            ),
            Ok(messages) => (messages, ""),
            Err(Error::Expired) => return Err(Error::Expired),
            Err(Error::CommentsDisabled) => (vec![], "Comments disabled"),
            Err(Error::Forbidden) => (vec![], "Check access or quota"),
            Err(Error::Busy) => (vec![], "Rate limited. Try later"),
            Err(_) => (vec![], "Reopen to retry"),
        };
        if let (Some(track), Some(parent)) = (self.track, self.opened) {
            let status = if posts.len() == 250 {
                "Showing first 250 replies"
            } else {
                status
            };
            app.display_replies(
                (track, parent),
                posts.into_iter().map(|p| p.message).collect(),
                status,
            );
        } else {
            if self.track.is_some() {
                self.display(app, posts.clone(), status);
            }
            if let Some(key) = self.pending.take() {
                if cacheable {
                    self.cache.insert(
                        key,
                        Page {
                            fetched: Instant::now(),
                            posts,
                            status,
                        },
                    );
                    self.retry_after = None;
                } else {
                    // A quota or network failure must not trigger a retry on each frame or skip.
                    self.retry_after = Some(Instant::now() + FRESH);
                }
            }
        }
        Ok(())
    }

    pub fn prepare(&mut self, app: &mut App, track: u16, parent: Option<usize>, channel: String) {
        self.draft = None;
        if app.comments_target() != Some(track) || self.track != Some(track) {
            return;
        }
        let id = match parent {
            Some(i) => {
                let Some((id, _)) = self.parents.get(i) else {
                    return;
                };
                Some(id.clone())
            }
            None => None,
        };
        self.draft = Some((track, parent, id));
        app.start_public_draft(track, parent, channel);
    }

    pub fn take_destination(
        &mut self,
        app: &App,
        track: u16,
        parent: Option<usize>,
    ) -> Option<Option<String>> {
        let (song, row, id) = self.draft.take()?;
        (song == track
            && app.comments_target() == Some(track)
            && parent == row
            && row.is_none_or(|i| self.parents.get(i).map(|p| &p.0) == id.as_ref()))
        .then_some(id)
    }

    pub fn invalidate(&mut self, song: &TrackId) {
        self.cache.take(song);
        self.track = None;
        self.opened = None;
        self.pending = None;
        self.read = None;
        self.parents.clear();
    }
}

impl<B: Backend, E: Stream<Item = io::Result<Event>> + Unpin> Prompt<'_, B, E> {
    pub(super) async fn submit(
        &mut self,
        app: &mut App,
        session: &mut impl Account,
        track: &TrackId,
        parent: Option<&str>,
        text: &str,
    ) -> Result<Option<Exit>, Error> {
        if !self.comments || !app.public_comments() {
            return Err(Error::Scope);
        }
        let result = self
            .wait(
                "vibes   /   YouTube",
                &["Posting once. If interrupted, check YouTube before retrying."],
                async { Ok(session.post(track, parent, text).await) },
            )
            .await?;
        app.notice = match result.map(|reply| reply.inspect_err(Error::warn)) {
            None => return Ok(Some(Exit::Close)),
            Some(Ok(())) if parent.is_some() => "Reply submitted to YouTube",
            Some(Ok(())) => "Comment submitted to YouTube",
            Some(Err(Error::Expired)) => return Err(Error::Expired),
            Some(Err(Error::Forbidden)) => "Post denied. Check comments, channel or quota",
            Some(Err(_)) => "Post unconfirmed. Check YouTube before retrying",
        }
        .into();
        Ok(None)
    }
}
