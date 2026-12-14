use super::super::{api::Post, library::Library};
use super::*;
use futures_util::future::LocalBoxFuture;
use vibes::app::App;

type ReadResult = Result<Vec<Post>, Error>;

#[derive(Default)]
pub(super) struct Thread {
    track: Option<u16>,
    parents: Vec<(String, usize)>,
    opened: Option<usize>,
    read: Option<LocalBoxFuture<'static, ReadResult>>,
    draft: Option<(u16, Option<usize>, Option<String>)>,
}

impl Thread {
    pub fn sync(&mut self, app: &mut App, library: &Library, account: &impl Account) {
        let target = app.comments_target();
        if self.track == target {
            let opened = app.thread_target().map(|(_, i)| i);
            if opened == self.opened {
                return;
            }
            self.opened = opened;
            self.read = None;
            if let Some((parent, count)) = opened.and_then(|i| self.parents.get(i))
                && *count > 0
                && let Some(track) = target.and_then(|i| library.track(i)?.track.clone())
            {
                self.read = Some(Box::pin(account.comments(track, Some(parent.clone()))));
            }
            return;
        }
        // Help may temporarily cover the pane. Never apply an unfinished
        // response to a different song or to a newly opened conversation.
        if target.is_none()
            && self.read.is_none()
            && matches!(app.layer, Some(vibes::app::Layer::Help(_)))
        {
            return;
        }
        self.track = target;
        self.read = None;
        self.opened = None;
        self.parents.clear();
        app.display_comments(target, vec![], "Loading comments...");
        if let Some(track) = target.and_then(|id| library.track(id)?.track.clone()) {
            let read = account.comments(track, None);
            self.read = Some(Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                read.await
            }));
        }
    }

    pub async fn next(&mut self) -> ReadResult {
        match &mut self.read {
            Some(read) => read.await,
            None => std::future::pending().await,
        }
    }

    pub fn complete(&mut self, app: &mut App, result: ReadResult) -> Result<(), Error> {
        self.read = None;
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
            let (parents, messages) = posts
                .into_iter()
                .map(|p| ((p.id, p.message.replies), p.message))
                .unzip();
            self.parents = parents;
            app.display_comments(self.track, messages, status);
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

    pub fn invalidate(&mut self) {
        *self = Self::default();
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
