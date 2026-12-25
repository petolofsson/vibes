//! Queue order, user intent and confirmed playback. The demo alone advances on a timer.
mod effects;
use crate::provider::{WINDOW, track};
pub use effects::{Effects, Levels, MeterStyle};
use std::hash::{BuildHasher, RandomState};

pub const MAX_QUEUE: usize = 10_000;

/// A catalog track can occur many times in one queue. Zero represents no track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackId(u16);

impl TrackId {
    #[must_use]
    pub fn get(self) -> u16 {
        self.0
    }
}

/// Exact percentage. Keyboard and wheel positions are a subset of this range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume(u8);

impl Volume {
    pub const STEPS: u8 = 30;

    fn from_step(step: u8) -> Self {
        let steps = u16::from(Self::STEPS);
        Self(((u16::from(step) * 100 + steps / 2) / steps) as u8)
    }

    /// Nearest meter position. Reserve an empty meter for silence.
    #[must_use]
    pub fn step(self) -> u8 {
        let nearest = (u16::from(self.0) * u16::from(Self::STEPS) + 50) / 100;
        (nearest as u8).max(u8::from(self.0 != 0))
    }

    #[must_use]
    pub fn percent(self) -> u8 {
        self.0
    }

    // Interpolate between the displayed percentages of adjacent wheel stops.
    // Entering a stop's percentage must reproduce its original gain exactly.
    fn position(self) -> f64 {
        let step = self.step();
        let at = Self::from_step(step);
        if self == at {
            return f64::from(step);
        }
        let lower = if self.0 < at.0 { step - 1 } else { step };
        let lo = Self::from_step(lower).0;
        let hi = Self::from_step(lower + 1).0;
        f64::from(lower) + f64::from(self.0 - lo) / f64::from(hi - lo)
    }

    /// Linear amplitude. Wheel stops 1 through 30 span 29 equal dB intervals.
    #[must_use]
    pub fn gain(self) -> f64 {
        if self.0 == 0 {
            return 0.0;
        }
        let db = -60.0 * (f64::from(Self::STEPS) - self.position()) / f64::from(Self::STEPS - 1);
        10.0_f64.powf(db / 20.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub track: TrackId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Demo,
    Loading,
    Buffering(u8),
    Playing,
    Paused,
    Recovering,
    Failed(&'static str),
    Ended,
}

impl Status {
    #[must_use]
    pub fn failed(self) -> bool {
        matches!(self, Self::Failed(_))
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Demo => "Demo",
            Self::Playing => "Playing",
            Self::Loading => "Loading",
            Self::Buffering(_) => "Buffering",
            Self::Paused => "Paused",
            Self::Failed(_) => "Failed",
            Self::Recovering => "Recovering",
            Self::Ended => "Ended",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Intent {
    pub analyze: bool,
    pub entry: Entry,
    pub generation: u64,
    pub seek: u64,
    pub seconds: u32,
    pub paused: bool,
    pub volume: Volume,
    pub muted: bool,
    pub stopped: bool,
    pub speed: u16,
    pub normalize: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    pub levels: Option<Levels>,
    pub generation: u64,
    pub seek: u64,
    pub status: Status,
    pub seconds: u32,
    pub duration: u32,
}

/// Only an accepted natural end can advance the queue or start album radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateEffect {
    Ignored,
    Applied,
    Ended,
    RestartSeek,
}

#[derive(Debug)]
struct Undo {
    active: Vec<Entry>,
    original: Option<Vec<Entry>>,
    revision: u64,
}

#[derive(Debug)]
pub struct Player {
    pub effects: Effects,
    pub speed: u16,
    pub normalize: bool,
    queue: Vec<Entry>,
    current: usize,
    pub seconds: u32,
    pub paused: bool,
    volume: Volume,
    pub muted: bool,
    revision: u64,
    pub repeat: Repeat,
    pub status: Status,
    pub silent: bool,
    next: u64,
    original: Option<Vec<Entry>>,
    undo: Option<Undo>,
    generation: u64,
    seek: u64,
    duration: u32,
    stopped: bool,
}

impl Default for Player {
    fn default() -> Self {
        let mut p = Self::new(&[WINDOW, 12, 8], Status::Demo, false);
        p.seconds = 78;
        p
    }
}
impl Player {
    #[must_use]
    pub fn queue(&self) -> &[Entry] {
        &self.queue
    }
    #[must_use]
    pub fn current(&self) -> usize {
        self.current
    }
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.volume.percent()
    }
    #[must_use]
    pub fn volume_step(&self) -> u8 {
        self.volume.step()
    }
    pub fn set_volume(&mut self, percent: u8) {
        self.volume = Volume(percent.min(100));
    }
    pub fn set_volume_fraction(&mut self, fraction: f64) {
        self.set_volume((fraction.clamp(0.0, 1.0) * 100.0).round() as u8);
    }
    pub fn adjust_volume(&mut self, steps: i8) {
        let position = self.volume.position();
        let start = match steps {
            0 => return,
            1.. => position.floor(),
            _ => position.ceil(),
        };
        self.volume = Volume::from_step(
            (start as u8)
                .saturating_add_signed(steps)
                .min(Volume::STEPS),
        );
    }

    pub fn local(tracks: &[u16], silent: bool) -> Self {
        Self::new(tracks, Status::Loading, silent)
    }

    fn new(tracks: &[u16], status: Status, silent: bool) -> Self {
        let mut p = Self {
            effects: Effects::default(),
            queue: vec![],
            current: 0,
            seconds: 0,
            paused: false,
            speed: 100,
            normalize: false,
            volume: Volume::from_step(24), // Closest to the previous startup gain of 0.64³.
            muted: false,
            revision: 0,
            repeat: Repeat::Off,
            status,
            silent,
            next: 1,
            original: None,
            undo: None,
            generation: 0,
            seek: 0,
            duration: 0,
            stopped: false,
        };
        if p.append(tracks) {
            p.undo = None;
            p.play(0);
        } else {
            p.select(0, true);
            if !tracks.is_empty() {
                p.status = Status::Failed("Queue too large");
            }
        }
        p
    }

    #[must_use]
    pub fn playing(&self) -> Entry {
        self.queue.get(self.current).copied().unwrap_or(Entry {
            id: 0,
            track: TrackId(0),
        })
    }

    #[must_use]
    pub fn duration(&self) -> u32 {
        if self.status == Status::Demo && !self.queue.is_empty() {
            track(self.playing().track.get()).1
        } else {
            self.duration
        }
    }

    #[must_use]
    pub fn intent(&self) -> Intent {
        Intent {
            analyze: self.effects.enabled(),
            entry: self.playing(),
            generation: self.generation,
            seek: self.seek,
            seconds: self.seconds,
            paused: self.paused,
            volume: self.volume,
            muted: self.muted || self.volume() == 0,
            stopped: self.stopped,
            speed: self.speed,
            normalize: self.normalize,
        }
    }

    /// Consume sub-second samples without publishing a new transport state.
    pub fn apply_levels(&mut self, update: Update) -> bool {
        if update.levels.is_none()
            || self.status != Status::Playing
            || update.status != self.status
            || self.seconds != update.seconds
            || self.duration != update.duration
        {
            return false;
        }
        self.apply(update);
        true
    }

    pub fn apply(&mut self, update: Update) -> UpdateEffect {
        self.apply_update(update, true)
    }

    /// Apply a decoder update without advancing past the selected track.
    pub fn apply_single(&mut self, update: Update) {
        self.apply_update(update, false);
    }

    fn apply_update(&mut self, update: Update, advance: bool) -> UpdateEffect {
        if self.generation != update.generation || self.stopped || self.status.failed() {
            return UpdateEffect::Ignored;
        }
        if self.seek == update.seek {
            self.effects.observe(update.levels.filter(|_| {
                update.status == Status::Playing
                    && !self.paused
                    && !self.muted
                    && self.volume() != 0
            }));
            self.seconds = update.seconds;
            self.duration = update.duration;
        } else {
            match update.status {
                // Both decoders finish their current generation at EOF. Reopen
                // this occurrence at the desired time without consuming radio.
                Status::Ended => {
                    self.generation += 1;
                    self.status = if self.paused {
                        Status::Paused
                    } else {
                        Status::Loading
                    };
                    return UpdateEffect::RestartSeek;
                }
                // The worker has exited. Accept the failure but retain the
                // newer target and duration for an explicit retry.
                Status::Failed(_) => {}
                _ => return UpdateEffect::Ignored,
            }
        }
        self.status = update.status;
        match update.status {
            Status::Failed(_) => self.paused = true,
            Status::Ended if !advance => {
                self.stopped = true;
                self.paused = true;
            }
            Status::Ended => {
                let paused = self.paused;
                self.finished();
                self.paused |= paused;
                return UpdateEffect::Ended;
            }
            _ => {}
        }
        UpdateEffect::Applied
    }

    fn checkpoint(&mut self) {
        self.revision += 1;
        self.undo = Some(Undo {
            active: self.queue.clone(),
            original: self.original.clone(),
            revision: self.revision,
        });
    }
    #[must_use]
    pub fn append(&mut self, tracks: &[u16]) -> bool {
        self.insert(tracks, false)
    }
    /// Switch the source of an unedited queue, preserving volume, mute and
    /// generation counters. An old undo entry cannot cross this boundary.
    #[must_use]
    pub(crate) fn load_page(&mut self, tracks: &[u16]) -> bool {
        if tracks.is_empty() || tracks.len() > MAX_QUEUE {
            return false;
        }
        self.queue.clear();
        self.original = None;
        self.current = 0;
        let loaded = self.append(tracks);
        self.undo = None;
        loaded
    }
    #[must_use]
    pub fn insert(&mut self, tracks: &[u16], next: bool) -> bool {
        self.insert_tracks(tracks, next, true)
    }

    pub(crate) fn extend_page(&mut self, tracks: &[u16]) -> bool {
        self.insert_tracks(tracks, false, false)
    }

    fn insert_tracks(&mut self, tracks: &[u16], next: bool, edit: bool) -> bool {
        if tracks.is_empty() || self.queue.len() + tracks.len() > MAX_QUEUE {
            return false;
        }
        let current = self.playing();
        if edit {
            self.checkpoint();
        } else {
            self.revision += 1;
        }
        let added: Vec<_> = tracks
            .iter()
            .map(|&track| {
                let id = self.next;
                self.next += 1;
                Entry {
                    id,
                    track: TrackId(track),
                }
            })
            .collect();
        let insert = |order: &mut Vec<Entry>| {
            let at = if next {
                order
                    .iter()
                    .position(|e| *e == current)
                    .map_or(0, |i| i + 1)
            } else {
                order.len()
            };
            order.splice(at..at, added.iter().copied());
        };
        insert(&mut self.queue);
        if let Some(order) = &mut self.original {
            insert(order);
        }
        if current.id == 0 {
            self.select(0, true);
        }
        true
    }

    pub fn remove(&mut self, at: usize) {
        if at >= self.queue.len() {
            return;
        }
        self.checkpoint();
        let old = self.queue.remove(at);
        if let Some(order) = &mut self.original {
            order.retain(|e| *e != old);
        }
        if at == self.current {
            self.select(at.min(self.queue.len().saturating_sub(1)), true);
        } else if at < self.current {
            self.current -= 1;
        }
    }

    #[must_use]
    pub fn move_entry(&mut self, at: usize, by: isize) -> usize {
        let dest = at.saturating_add_signed(by);
        if at == dest || at >= self.queue.len() || dest >= self.queue.len() {
            return at;
        }
        self.checkpoint();
        let current = self.playing();
        let entry = self.queue.remove(at);
        self.queue.insert(dest, entry);
        self.current = self
            .queue
            .iter()
            .position(|e| *e == current)
            .expect("moving an entry preserves the playing occurrence");
        dest
    }

    #[must_use]
    pub fn shuffled(&self) -> bool {
        self.original.is_some()
    }

    pub fn shuffle(&mut self) -> Result<(), &'static str> {
        let mut restored = 0;
        if let Some(order) = &self.original
            && !(order.is_empty() && self.queue.is_empty())
        {
            let current = self.playing();
            let Some(index) = order.iter().position(|e| *e == current) else {
                return Err("Queue order inconsistent. Shuffle unchanged");
            };
            restored = index;
        }
        self.checkpoint();
        if let Some(order) = self.original.take() {
            self.current = restored;
            self.queue = order;
        } else {
            self.original = Some(self.queue.clone());
            let random = RandomState::new();
            if let Some(rest) = self.queue.get_mut(self.current + 1..) {
                rest.sort_by_cached_key(|e| random.hash_one(e.id));
            }
        }
        Ok(())
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    #[must_use]
    fn undo_position(&self) -> Option<usize> {
        let old = self.undo.as_ref()?;
        if self.revision != old.revision {
            return None;
        }
        let current = self.playing();
        if current.id == 0 {
            Some(0)
        } else {
            old.active.iter().position(|e| *e == current)
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        self.undo_position().is_some()
    }

    pub fn undo(&mut self) -> bool {
        let Some(at) = self.undo_position() else {
            return false;
        };
        let current = self.playing();
        let old = self.undo.take().expect("undo checkpoint validated above");
        self.queue = old.active;
        self.original = old.original;
        self.revision += 1;
        self.current = at;
        if current.id == 0 {
            self.select(0, true);
        }
        true
    }

    fn select(&mut self, at: usize, paused: bool) {
        self.effects.observe(None);
        self.generation += 1;
        self.current = at;
        self.seconds = 0;
        self.duration = 0;
        self.stopped = self.queue.is_empty();
        self.paused = paused || self.stopped;
        if self.status != Status::Demo {
            self.status = if self.stopped {
                Status::Ended
            } else {
                Status::Loading
            };
        }
    }
    pub fn play(&mut self, at: usize) {
        if at < self.queue.len() {
            self.select(at, false);
        }
    }

    /// Stop the decoder, retain the queue and invalidate late worker events.
    pub fn stop(&mut self) {
        self.effects.observe(None);
        self.generation += 1;
        self.paused = true;
        self.stopped = true;
        self.seconds = 0;
        if self.status != Status::Demo {
            self.status = Status::Ended;
        }
    }

    pub fn toggle(&mut self) {
        if self.status.failed() {
            let at = self.seconds;
            self.play(self.current);
            self.seconds = at;
        } else if self.stopped {
            self.play(self.current);
        } else {
            self.paused = !self.paused;
        }
    }

    /// A pipe can have cached audio before the duration is known.
    /// Keep relative seeks available while replacing a failed stream, too.
    pub fn seek_stream(&mut self, seconds: u32) {
        if self.duration() == 0
            && matches!(
                self.status,
                Status::Playing | Status::Paused | Status::Recovering
            )
            && !self.stopped
        {
            self.seconds = seconds;
            self.effects.observe(None);
            self.seek += 1;
        } else {
            self.seek_to(seconds);
        }
    }

    pub fn seek_to(&mut self, seconds: u32) {
        if self.duration() == 0 || self.status.failed() {
            return;
        }
        let target = seconds.min(self.duration().saturating_sub(1));
        if self.stopped {
            self.select(self.current, true);
        }
        self.seconds = target;
        self.effects.observe(None);
        self.seek += 1;
    }

    pub fn skip(&mut self, by: isize) {
        if self.queue.is_empty() {
            return;
        }
        let at = (self.current as isize).saturating_add(by);
        if self.repeat == Repeat::All {
            self.play(at.rem_euclid(self.queue.len() as isize) as usize);
        } else if at < self.queue.len() as isize {
            self.play(at.max(0) as usize)
        } else {
            self.generation += 1;
            self.seconds = self.duration();
            self.paused = true;
            self.stopped = true;
            if self.status != Status::Demo {
                self.status = Status::Ended;
            }
        }
    }

    fn finished(&mut self) {
        if self.repeat == Repeat::One {
            self.play(self.current)
        } else {
            self.skip(1)
        }
    }

    pub fn advance(&mut self, mut seconds: u32) {
        while self.status == Status::Demo && !self.paused && seconds > 0 {
            let duration = self.duration();
            if duration == 0 {
                // A repeat loop must always have a finite time budget to consume.
                self.paused = true;
                self.status = Status::Failed("Invalid track duration");
                return;
            }
            let remaining = duration.saturating_sub(self.seconds);
            if seconds < remaining {
                self.seconds += seconds;
                break;
            }
            seconds -= remaining;
            self.finished();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losing_the_current_occurrence_cannot_silently_select_a_duplicate() {
        let mut player = Player::local(&[1001, 1001, 1002], true);
        player.play(1);
        player.shuffle().unwrap();
        player.original.as_mut().unwrap().remove(1);
        let before = (player.intent(), player.revision(), player.queue().to_vec());
        assert!(player.shuffle().is_err());
        assert!(player.shuffled());
        assert_eq!(
            before,
            (player.intent(), player.revision(), player.queue().to_vec())
        );
    }
}
