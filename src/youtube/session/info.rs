//! Speculative reads follow playback, never the highlighted library row.
use super::TrackId;
use std::collections::VecDeque;
use vibes::playback::{Player, Repeat, Status};

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Info {
    pub lyrics: Option<u16>,
    pub keep_lyrics: Option<u16>,
    pub comments: Option<u16>,
    pub related: Option<u16>,
    pub next: Option<u16>,
}

impl Info {
    pub fn for_player(player: &Player, allowed: bool) -> Self {
        let intent = player.intent();
        if !allowed || intent.stopped || intent.paused {
            return Self::default();
        }
        let current = intent.entry.track.get();
        if player.status != Status::Playing || player.seconds == 0 {
            // A next-song read may already be in flight. Let it finish
            // through startup without scheduling any new requests.
            return Self {
                keep_lyrics: matches!(
                    player.status,
                    Status::Loading | Status::Buffering(_) | Status::Playing
                )
                .then_some(current),
                ..Self::default()
            };
        }
        // Give audio a head start. Stagger the reads on playback updates
        // without a separate timer or a task that could outlive sign-out.
        let queue = player.queue();
        let next = match player.repeat {
            Repeat::One => None,
            Repeat::All if player.current() + 1 == queue.len() => queue.first(),
            _ => queue.get(player.current() + 1),
        };
        Self {
            lyrics: Some(current),
            keep_lyrics: None,
            comments: (player.seconds >= 2).then_some(current),
            related: (player.seconds >= 3).then_some(current),
            next: next
                .map(|e| e.track.get())
                .filter(|&id| player.seconds >= 5 && id != current),
        }
    }
}

// One recording may appear under several playlist entry IDs.
pub(super) struct Recent<T>(VecDeque<(TrackId, T)>);

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}

impl<T> Recent<T> {
    pub fn get(&self, key: &TrackId) -> Option<&T> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn take(&mut self, key: &TrackId) -> Option<T> {
        let i = self.0.iter().position(|(k, _)| k == key)?;
        self.0.remove(i).map(|(_, v)| v)
    }

    pub fn insert(&mut self, key: TrackId, value: T) {
        self.take(&key);
        self.0.push_front((key, value));
        self.0.truncate(8);
    }
}
