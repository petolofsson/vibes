//! Review each playlist edit in the signed-in terminal before writing.
use super::*;
use crate::youtube::library::{Library, display_title};
use std::collections::HashSet;
use vibes::app::{App, music::MusicRequest};

const TITLE: &str = "Save to YouTube Music?";

impl<B: Backend, E: Stream<Item = io::Result<Event>> + Unpin> Prompt<'_, B, E> {
    pub(super) async fn add_to_playlist(
        &mut self,
        request: MusicRequest,
        app: &mut App,
        library: &mut Library,
        loading: &loading::Loading,
        session: &mut impl Account,
    ) -> Result<Option<Exit>, Error> {
        let MusicRequest::Add {
            collection,
            index,
            tracks,
            from_playback,
        } = request
        else {
            unreachable!()
        };
        if !self.comments || !app.public_comments() {
            app.notice = "Read-only session. Nothing saved".into();
            return Ok(None);
        }
        let query = library.entries(collection, index).ok_or(Error::Response)?;
        let Source::Entries(list) = query.source.clone() else {
            return Err(Error::Response);
        };
        if library
            .cached(&query.source)
            .and_then(|v| v.key)
            .is_some_and(|k| loading.pending(k))
        {
            app.notice = "Finish loading the destination playlist before adding".into();
            return Ok(None);
        }
        let old = library.display(collection).ok_or(Error::Response)?;
        let title = &old.rows[usize::from(index)].title;

        let mut page = match self
            .owned_playlist(session, app, library, query, title)
            .await?
        {
            Load::Page(page) => page,
            Load::Close => return Ok(Some(Exit::Close)),
            Load::Dismissed => return Ok(None),
        };
        let present: HashSet<_> = page.rows.iter().filter_map(|r| r.track.as_ref()).collect();
        let mut seen = HashSet::new();
        let mut songs = Vec::new();
        for &id in &tracks {
            let Some(song) = library.track(id).and_then(|r| r.track.as_ref()) else {
                app.notice = "Song unavailable. Nothing saved".into();
                return Ok(None);
            };
            if seen.insert(song) {
                songs.push((id, song));
            }
        }
        if songs.is_empty() {
            return Ok(None);
        }
        let duplicates = songs.iter().filter(|(_, s)| present.contains(*s)).count();
        let all_present = duplicates == songs.len();
        let (action, label, detail) = if all_present {
            (
                AddToPlaylist,
                "Add again",
                "Already in playlist. Add again?".into(),
            )
        } else {
            songs.retain(|(_, s)| !present.contains(s));
            (
                Open,
                "Save",
                if duplicates > 0 {
                    format!("Skipping {duplicates} already present.")
                } else {
                    "Saves to your YouTube playlist.".into()
                },
            )
        };
        if page.rows.len() + songs.len() > vibes::playback::MAX_QUEUE {
            app.notice = "Playlist would exceed the size limit. Nothing saved".into();
            return Ok(None);
        }
        let summary = if let [(id, _)] = songs.as_slice() {
            format!(
                "Song       {}",
                clipped(&library.track(*id).ok_or(Error::Response)?.title, 54)
            )
        } else {
            format!("Songs      {}", songs.len())
        };
        let choice = self
            .review_playlist(
                session,
                app,
                TITLE,
                &[
                    &format!("Playlist   {}", clipped(title, 54)),
                    &summary,
                    &detail,
                ],
                (action, label),
            )
            .await?;
        if choice != action {
            return Ok((choice == Quit).then_some(Exit::Close));
        }

        // Each entry is a separate write. Never replay a request with an unknown outcome.
        let total = songs.len();
        let mut saved = Vec::new();
        let mut failure = None;
        for (id, song) in songs {
            let progress = format!(
                "Saving song {} of {total} to YouTube Music...",
                saved.len() + 1
            );
            let lines = [
                progress.as_str(),
                "If interrupted, check YouTube before retrying.",
            ];
            let result = tokio::select! {
                biased;
                result = session.insert(&list,song) => result,
                action = self.choose("YouTube Music", &lines, &[(Cancel,"Stop"),QUIT]) => {
                    if action? == Quit {return Ok(Some(Exit::Close));}
                    // The provider may already have processed this entry.
                    Err(Error::Interrupted)
                }
            };
            match result {
                Ok(row) => {
                    page.rows.push(row);
                    saved.push(id);
                }
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        let count = saved.len();
        let updated = if library.cached(&page.source).is_some() {
            library.reconcile(app, page).is_some()
        } else {
            library.store(page, Some(collection)).is_some()
        };
        app.playlist_saved(&saved, from_playback);
        app.notice = match failure {
            Some(Error::Expired) => return Err(Error::Expired),
            Some(Error::Forbidden) => {
                format!("Saved {count} of {total}. YouTube denied the next song")
            }
            Some(_) => format!("{count} of {total} confirmed. Check YouTube before retrying"),
            None if !updated => format!("Saved {count} on YouTube. Refresh the playlist"),
            None => format!("Saved {count} to {} on YouTube", clipped(title, 36)),
        };
        Ok(None)
    }

    async fn owned_playlist(
        &mut self,
        session: &mut impl Account,
        app: &mut App,
        library: &mut Library,
        query: Read<'_>,
        title: &str,
    ) -> Result<Load, Error> {
        let Source::Entries(list) = &query.source else {
            return Err(Error::Response);
        };
        // A restored collection can be stale. Never trust a cached ID alone.
        let owned = match self.load(session, Read::default(), None).await? {
            Load::Page(page) => page,
            Load::Close => return Ok(Load::Close),
            Load::Dismissed => return Ok(Load::Dismissed),
        };
        if !owned
            .rows
            .iter()
            .any(|r| r.playlist.as_ref() == Some(list) && display_title(&r.title) == title)
        {
            library.reconcile(app, owned);
            app.notice = "Playlist changed. Open it again".into();
            return Ok(Load::Dismissed);
        }
        self.load(session, query, None).await
    }

    async fn review_playlist(
        &mut self,
        session: &mut impl Account,
        app: &mut App,
        heading: &str,
        lines: &[&str],
        action: (Action, &str),
    ) -> Result<Action, Error> {
        let channel = tokio::select! {
            biased;
            result = session.channel() => match result {
                Ok(name) => name,
                Err(Error::Expired) => return Err(Error::Expired),
                Err(_) => {
                    app.notice = "Cannot verify your channel. No changes made".into();
                    return Ok(Cancel);
                }
            },
            result = self.choose(heading, &["Checking channel..."], &[(Cancel,"Cancel")]) => {
                return result;
            }
        };
        let name = format!("Channel    {}", clipped(&channel, 54));
        let mut summary = vec![name.as_str()];
        summary.extend_from_slice(lines);
        self.confirm_playlist(heading, &summary, action).await
    }

    pub(super) async fn remove_from_playlist(
        &mut self,
        request: MusicRequest,
        app: &mut App,
        library: &mut Library,
        loading: &loading::Loading,
        session: &mut impl Account,
    ) -> Result<Option<Exit>, Error> {
        use vibes::{navigation::Pane, provider::Item};
        let MusicRequest::RemoveEntry { page: key, track } = request else {
            unreachable!()
        };
        if !self.comments || !app.public_comments() {
            app.notice = "Read-only session. Nothing removed".into();
            return Ok(None);
        }
        if loading.pending(key) {
            app.notice = "Finish loading the playlist before removing".into();
            return Ok(None);
        }
        let item = Item::Track(track);
        let Some((source @ Source::Entries(_), display)) =
            library.source(key).cloned().zip(library.display(key))
        else {
            app.notice = "Open a playlist you own to remove songs".into();
            return Ok(None);
        };
        if app.focus != Pane::List
            || app.view().selected() != Some(item)
            || display.row(item).is_none()
            || !app
                .music_page()
                .is_some_and(|p| p.key == Some(key) && p.collection.is_some() && p.mix.is_none())
        {
            app.notice = "Selection changed. Reopen menu".into();
            return Ok(None);
        };
        let original = library.track(track).ok_or(Error::Response)?;
        let Some(entry) = original.entry.clone() else {
            app.notice = "Missing playlist entry. Refresh and try again".into();
            return Ok(None);
        };
        let song = original.track.clone();
        let query = Read { source, page: None };
        let mut page = match self
            .owned_playlist(session, app, library, query, &display.title)
            .await?
        {
            Load::Page(page) => page,
            Load::Close => return Ok(Some(Exit::Close)),
            Load::Dismissed => return Ok(None),
        };
        // A video can occur more than once. Only the original occurrence is eligible.
        let mut matches = page
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.entry.as_ref() == Some(&entry));
        let Some((index, row)) = matches
            .next()
            .filter(|(_, r)| r.track == song && matches.next().is_none())
        else {
            library.reconcile(app, page);
            app.notice = "Playlist changed. Nothing removed".into();
            return Ok(None);
        };
        let choice = self
            .review_playlist(
                session,
                app,
                "Remove from YouTube Music playlist?",
                &[
                    &format!("Playlist   {}", clipped(&display.title, 54)),
                    &format!("Song       {}", clipped(&row.title, 54)),
                    &format!(
                        "Entry      {} of {}. Queue unchanged.",
                        index + 1,
                        page.rows.len()
                    ),
                ],
                (Remove, "Remove"),
            )
            .await?;
        if choice != Remove {
            return Ok((choice == Quit).then_some(Exit::Close));
        }
        let result = tokio::select! {
            biased;
            result=session.delete_entry(&entry)=>result,
            action=self.choose("YouTube Music",&["Removing one playlist entry...", "If interrupted, check YouTube before retrying."],&[(Cancel,"Stop"),QUIT])=>{
                if action? == Quit {return Ok(Some(Exit::Close));}
                Err(Error::Interrupted)
            }
        };
        app.notice = match result {
            Ok(()) => {
                page.rows.remove(index);
                if library.reconcile(app, page).is_some() {
                    format!("Removed from {} on YouTube", clipped(&display.title, 36))
                } else {
                    "Removed on YouTube. Refresh the playlist".into()
                }
            }
            Err(Error::Expired) => return Err(Error::Expired),
            Err(Error::Forbidden) => {
                "YouTube denied removal or entry is gone. Refresh the playlist".into()
            }
            Err(_) => "Removal unconfirmed. Check YouTube before retrying".into(),
        };
        Ok(None)
    }
}
