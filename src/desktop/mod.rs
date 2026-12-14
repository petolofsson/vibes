//! Optional control of a single local queue. No catalog, credentials or URLs.
#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
mod linux;
use crossterm::event::MediaKeyCode;
#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
pub(crate) use linux::local_bus;
use vibes::playback::{Player, Repeat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(all(target_os = "linux", feature = "linux-dbus")),
    allow(dead_code)
)]
pub enum Event {
    Handled,
    Quit,
    Disconnected,
}

pub fn can_skip(p: &Player, by: isize) -> bool {
    !p.queue().is_empty()
        && (p.repeat == Repeat::All
            || p.current()
                .checked_add_signed(by)
                .is_some_and(|i| i < p.queue().len()))
}

// Desktop navigation preserves pause. Never let a manual action start album radio.
pub fn media(p: &mut Player, key: MediaKeyCode) {
    use MediaKeyCode::*;
    if p.queue().is_empty() {
        return;
    }
    match key {
        Play if p.paused => p.toggle(),
        Pause if !p.paused => p.toggle(),
        PlayPause => p.toggle(),
        Stop => p.stop(),
        TrackNext | TrackPrevious => {
            let by = if key == TrackNext { 1 } else { -1 };
            if can_skip(p, by) {
                let intent = p.intent();
                p.skip(by);
                p.paused = intent.paused;
                if intent.stopped {
                    p.stop();
                }
            }
        }
        FastForward => p.seek_to(p.seconds.saturating_add(10)),
        Rewind => p.seek_to(p.seconds.saturating_sub(10)),
        LowerVolume => p.adjust_volume(-1),
        RaiseVolume => p.adjust_volume(1),
        MuteVolume => p.muted = !p.muted,
        _ => (),
    }
}

#[derive(Default)]
pub struct Desktop {
    #[cfg(all(target_os = "linux", feature = "linux-dbus"))]
    bus: Option<linux::Bus>,
}

#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
impl Desktop {
    pub async fn open(enabled: bool) -> Self {
        let bus = if enabled {
            linux::Bus::open().await
        } else {
            None
        };
        Self { bus }
    }

    pub fn connected(&self) -> bool {
        self.bus.is_some()
    }

    pub fn publish(&mut self, player: &Player) {
        if let Some(bus) = &mut self.bus {
            bus.publish(player);
        }
    }

    pub async fn dispatch(&mut self, player: &mut Player) -> Event {
        if let Some(bus) = &mut self.bus {
            let result = bus.dispatch(player).await;
            if result == Event::Disconnected {
                self.bus = None;
            }
            return result;
        }
        std::future::pending().await
    }
}

#[cfg(not(all(target_os = "linux", feature = "linux-dbus")))]
impl Desktop {
    pub async fn open(_enabled: bool) -> Self {
        Self::default()
    }

    pub fn connected(&self) -> bool {
        false
    }

    pub fn publish(&mut self, _player: &Player) {}

    pub async fn dispatch(&mut self, _player: &mut Player) -> Event {
        std::future::pending().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::MediaKeyCode::*;
    #[test]
    fn transport_retains_pause_and_stop_without_replacing_the_queue() {
        let mut p = Player::local(&[1, 2], true);
        let generation = p.intent().generation;
        media(&mut p, Pause);
        media(&mut p, Pause);
        media(&mut p, TrackNext);
        assert!(p.paused);
        assert_eq!(p.current(), 1);
        assert!(!can_skip(&p, 1));
        media(&mut p, Stop);
        media(&mut p, TrackPrevious);
        assert!(p.intent().stopped);
        assert_eq!(p.current(), 0);
        media(&mut p, Play);
        assert!(!p.paused);
        assert!(p.intent().generation > generation);
        assert_eq!(p.queue().len(), 2);
    }
}
