//! Finite mixes from the current session's catalog. Never query external services.
use crate::{
    navigation::LOCAL_START,
    provider::{Item, track},
};
use std::{collections::VecDeque, sync::Arc};

#[derive(Debug, Default)]
pub(crate) struct Mixes(VecDeque<(u16, bool, Arc<[Item]>)>);

impl Mixes {
    // The catalog is immutable for a given player. Parent views share the same rows.
    pub fn get(&mut self, seed: u16, station: bool, names: Option<&[String]>) -> Arc<[Item]> {
        if let Some(index) = self
            .0
            .iter()
            .position(|(id, s, _)| (*id, *s) == (seed, station))
        {
            let hit = self
                .0
                .remove(index)
                .expect("cache index just found in this deque");
            self.0.push_front(hit);
            return self.0[0].2.clone();
        }
        let mut candidates = if let Some(files) = names {
            let words = |s: &str| {
                s.rsplit_once('.')
                    .map_or(s, |v| v.0)
                    .split(|c: char| !c.is_alphabetic())
                    .filter(|s| s.chars().count() > 1)
                    .map(str::to_lowercase)
                    .collect::<Vec<_>>()
            };
            let source = words(&files[(seed - LOCAL_START) as usize]);
            let mut ids: Vec<_> = (LOCAL_START..LOCAL_START + files.len() as u16).collect();
            ids.sort_by_cached_key(|&id| {
                let shared = words(&files[(id - LOCAL_START) as usize])
                    .iter()
                    .filter(|w| source.contains(w))
                    .count();
                (std::cmp::Reverse(shared), id.abs_diff(seed), id)
            });
            ids
        } else {
            // The demo reuses titles on later albums. Keep each title only once.
            let mut ids: Vec<_> = (1..=24).chain(101..=104).chain(353..=376).collect();
            let artist = Item::Track(seed).artist();
            ids.sort_by_key(|&id| {
                (
                    Item::Track(id).artist() != artist,
                    track(id).1.abs_diff(track(seed).1),
                    id.abs_diff(seed),
                )
            });
            let mut titles = std::collections::BTreeSet::from([track(seed).0]);
            ids.retain(|&id| titles.insert(track(id).0));
            ids
        };
        candidates.retain(|&id| id != seed);
        if station {
            // Alternate close matches with deeper cuts, starting from the seed.
            let mut order = vec![seed];
            let mut pool = candidates.into_iter();
            while let Some(close) = pool.next() {
                order.push(close);
                if let Some(deep) = pool.next_back() {
                    order.push(deep)
                }
                if order.len() >= 12 {
                    break;
                }
            }
            candidates = order;
        }
        let rows: Arc<[Item]> = candidates
            .into_iter()
            .take(if station { 12 } else { 8 })
            .map(Item::Track)
            .collect();
        if self.0.len() == 8 {
            self.0.pop_back();
        }
        self.0.push_front((seed, station, rows.clone()));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_repeatable() {
        let mut cache = Mixes::default();
        for seed in 1..=24 {
            let first = cache.get(seed, false, None);
            assert!(!first.contains(&Item::Track(seed)));
            assert!(Arc::ptr_eq(&first, &cache.get(seed, false, None)));
            let radio = cache.get(seed, true, None);
            assert_eq!(radio[0], Item::Track(seed));
            assert_eq!(radio.len(), 12);
            assert_eq!(
                radio
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                12
            );
        }
        assert_eq!(cache.0.len(), 8);
    }
}
