//! Local song IDs are stable offsets into the append-only file list.
use crate::{
    clean,
    navigation::LOCAL_START,
    playback::{MAX_QUEUE, Player, Status},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, PathBuf},
    time::SystemTime,
};

pub const LIKED: u16 = 500;
pub const FAVOURITES: u16 = 501;
pub const RATED: u16 = 502;
pub const RECENT: u16 = 503;
pub const TOP: u16 = 504;
pub const MAX_LISTS: u16 = 64;

#[derive(PartialEq, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Playlist {
    pub name: String,
    pub tracks: Vec<u16>,
}
#[derive(PartialEq, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    pub paths: Vec<PathBuf>,
    pub queue: Vec<u16>,
    pub current: usize,
    pub seconds: u32,
    pub lists: BTreeMap<u16, Playlist>,
    pub likes: BTreeSet<u16>,
    pub favourites: BTreeSet<u16>,
    pub ratings: BTreeMap<u16, u8>,
    pub record: bool,
    pub history: Vec<(u16, u64)>,
    #[serde(skip)]
    last_generation: Option<u64>,
}
impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Local library")
    }
}
impl Library {
    pub fn valid(&self) -> bool {
        let song = |id: &u16| (LOCAL_START..LOCAL_START + self.paths.len() as u16).contains(id);
        self.seconds <= i32::MAX as u32
            && self.paths.len() <= 400
            && self.paths.iter().all(|p| {
                p.is_absolute()
                    && p.as_os_str().len() <= 4096
                    && !p.components().any(|c| c == Component::ParentDir)
                    && p.to_str().is_some_and(|s| !s.contains('\0'))
            })
            && self.paths.iter().collect::<BTreeSet<_>>().len() == self.paths.len()
            && self.queue.len() <= MAX_QUEUE
            && self.current < self.queue.len().max(1)
            && self.queue.iter().all(song)
            && self
                .likes
                .iter()
                .chain(&self.favourites)
                .chain(self.ratings.keys())
                .all(song)
            && self.ratings.values().all(|v| (1..=5).contains(v))
            && self.history.len() <= 500
            && self.history.iter().all(|(id, _)| song(id))
            && self.lists.iter().all(|(&id, p)| {
                id < MAX_LISTS
                    && Self::valid_name(&p.name)
                    && p.tracks.iter().all(song)
                    && p.tracks.iter().collect::<BTreeSet<_>>().len() == p.tracks.len()
            })
    }
    pub fn valid_name(s: &str) -> bool {
        !s.is_empty() && s.trim() == s && s.chars().count() <= 60 && clean(s) == s
    }
    pub fn snapshot(&self, player: &Player) -> Self {
        let mut state = self.clone();
        state.queue = player.queue().iter().map(|e| e.track.get()).collect();
        state.current = player.current();
        state.seconds = if player.intent().stopped {
            0
        } else {
            player.seconds
        };
        state
    }
    pub fn restore(&self, silent: bool) -> Player {
        let mut player = Player::local(&self.queue, silent);
        player.play(self.current);
        player.paused = true;
        player.seconds = self.seconds;
        player
    }
    pub fn observe(&mut self, player: &Player) -> bool {
        let generation = player.intent().generation;
        if !self.record
            || player.status != Status::Playing
            || player.paused
            || self.last_generation == Some(generation)
        {
            return false;
        }
        self.last_generation = Some(generation);
        self.history.push((
            player.playing().track.get(),
            SystemTime::UNIX_EPOCH
                .elapsed()
                .unwrap_or_default()
                .as_secs(),
        ));
        if self.history.len() > 500 {
            self.history.remove(0);
        }
        true
    }
    pub fn titles(&self) -> BTreeMap<u16, String> {
        let mut titles: BTreeMap<_, _> = self
            .lists
            .iter()
            .map(|(&id, p)| (id, p.name.clone()))
            .collect();
        for (id, name) in [
            (LIKED, "Liked songs"),
            (FAVOURITES, "Favourites"),
            (RATED, "Rated"),
            (RECENT, "Recently played"),
            (TOP, "Most played"),
        ] {
            titles.insert(id, name.into());
        }
        titles
    }
    pub fn counts(&self) -> BTreeMap<u16, usize> {
        let mut counts = BTreeMap::new();
        for (id, _) in &self.history {
            *counts.entry(*id).or_default() += 1;
        }
        counts
    }
    pub fn songs(&self, id: u16) -> Vec<u16> {
        match id {
            LIKED => self.likes.iter().copied().collect(),
            FAVOURITES => self.favourites.iter().copied().collect(),
            RATED => {
                let mut songs: Vec<_> = self.ratings.keys().copied().collect();
                songs.sort_by_key(|s| std::cmp::Reverse(self.ratings[s]));
                songs
            }
            RECENT => {
                let mut seen = BTreeSet::new();
                self.history
                    .iter()
                    .rev()
                    .filter_map(|&(id, _)| seen.insert(id).then_some(id))
                    .collect()
            }
            TOP => {
                let counts = self.counts();
                let mut songs = self.songs(RECENT);
                songs.sort_by_key(|s| std::cmp::Reverse(counts[s]));
                songs
            }
            _ => self
                .lists
                .get(&id)
                .map(|p| p.tracks.clone())
                .unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_retains_only_the_latest_500_confirmed_starts() {
        let mut library = Library {
            record: true,
            paths: ["/a", "/b", "/c"].map(Into::into).to_vec(),
            queue: vec![LOCAL_START, LOCAL_START + 1, LOCAL_START + 2],
            ..Library::default()
        };
        let mut player = library.restore(true);
        assert!(!library.observe(&player));
        for n in 0..=500 {
            player.play(match n {
                0 => 0,
                500 => 2,
                _ => 1,
            });
            assert!(!library.observe(&player));
            player.status = Status::Playing;
            assert!(library.observe(&player));
            assert!(!library.observe(&player));
        }
        assert!(library.valid());
        assert_eq!(library.history.len(), 500);
        assert_eq!(library.songs(TOP), [LOCAL_START + 1, LOCAL_START + 2]);
        assert_eq!(library.songs(RECENT), [LOCAL_START + 2, LOCAL_START + 1]);
    }
}
