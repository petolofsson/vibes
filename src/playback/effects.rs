//! Small envelopes advanced only by a new sample at the playhead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    pub millis: u32,
    /// Bass, midrange and treble on a logarithmic 0..100 scale.
    pub bands: [u8; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeterStyle {
    #[default]
    Off,
    Spectrum,
    Echo,
    Tide,
}

impl MeterStyle {
    pub(crate) fn cycle(&mut self) -> &'static str {
        *self = match *self {
            Self::Off => Self::Spectrum,
            Self::Spectrum => Self::Echo,
            Self::Echo => Self::Tide,
            Self::Tide => Self::Off,
        };
        match self {
            Self::Off => "Audio meter off",
            Self::Spectrum => "Meter 1 / Spectrum",
            Self::Echo => "Meter 2 / Echo",
            Self::Tide => "Meter 3 / Tide",
        }
    }
}

#[derive(Default, Debug)]
pub struct Effects {
    pub meter: MeterStyle,
    pub mode: bool,
    last: Option<Levels>,
    pub(crate) bars: [u8; 3],
    /// Newest sample on the right. Switching styles keeps the last few seconds.
    pub(crate) history: [[u8; 3]; 32],
    pub(crate) phase: f32,
    pub(crate) dance: Dance,
}

#[derive(Default, Debug)]
pub(crate) struct Dance {
    fade: u32,
    pub tick: u32,
    pub beat: u32,
    pub pulse: u32,
    pub theme: u32,
    last_hit: Option<u32>,
    theme_age: u32,
    flux: u32,
}

impl Dance {
    const FADE_MS: u32 = 1600;
    pub const PULSE_MS: u32 = 400;

    fn advance(&mut self, now: Levels, previous: Option<Levels>, entering: bool, audible: bool) {
        // Use playhead time, so redraws and duplicate samples cannot drive motion.
        let dt = previous.map_or(100, |p| now.millis.saturating_sub(p.millis).min(250));
        if !entering {
            self.fade = self.fade.saturating_sub(dt);
        } else if audible {
            self.fade = (self.fade + dt).min(Self::FADE_MS);
        }
        if !audible || self.fade == 0 {
            self.pulse = 0;
            return;
        }

        // Emphasize bass attacks and snare transients. Require a rise above
        // recent fluctuations, and count a multi-frame attack only once.
        let prev = previous.map_or([0; 3], |p| p.bands);
        let rise = |i: usize| u32::from(now.bands[i].saturating_sub(prev[i]));
        let attack = 3 * rise(0) + 2 * rise(1) + rise(2);
        let hit = attack >= 22 + self.flux
            && self
                .last_hit
                .is_none_or(|t| now.millis.saturating_sub(t) >= 240);
        self.flux = (7 * self.flux + attack.min(100)) / 8;
        if hit {
            self.last_hit = Some(now.millis);
            self.beat = self.beat.wrapping_add(1);
            self.pulse = Self::PULSE_MS;
        } else {
            self.pulse = self.pulse.saturating_sub(dt);
        }
        self.tick = self.tick.wrapping_add(1 + self.pulse / 100);
        // Avoid a palette cut in the middle of a fade.
        if !entering || self.fade < Self::FADE_MS {
            return;
        }
        self.theme_age += dt;
        // Hold the palette for four hits. Keep cycling on sustained music.
        if (hit && self.beat.is_multiple_of(4))
            || (self.theme_age >= 1400
                && self
                    .last_hit
                    .is_none_or(|t| now.millis.saturating_sub(t) >= 1300))
        {
            self.theme = self.theme.wrapping_add(1);
            self.theme_age = 0;
        }
    }

    pub fn wave(&self, reach: u32) -> u32 {
        (Self::PULSE_MS - self.pulse) * reach / Self::PULSE_MS
    }

    pub fn includes(&self, seed: u32) -> bool {
        seed % Self::FADE_MS < self.fade
    }

    pub fn strength(&self) -> u16 {
        ((self.fade * 8 + Self::FADE_MS / 2) / Self::FADE_MS) as u16
    }
}

impl Effects {
    pub(crate) fn enabled(&self) -> bool {
        self.meter != MeterStyle::Off || self.dancing()
    }

    pub fn dancing(&self) -> bool {
        self.mode || self.dance.fade != 0
    }

    pub(crate) fn disable_mode(&mut self) {
        self.mode = false;
        self.dance = Dance::default();
    }

    pub(crate) fn clear_if_off(&mut self) {
        if !self.enabled() {
            self.observe(None);
        } else if self.meter == MeterStyle::Off {
            self.history.fill([0; 3]);
            self.phase = 0.0;
        }
    }

    pub(crate) fn active(&self) -> bool {
        self.last.is_some()
    }

    pub(super) fn observe(&mut self, value: Option<Levels>) {
        let Some(levels) = value.filter(|_| self.enabled()) else {
            *self = Self {
                meter: self.meter,
                mode: self.mode,
                ..Self::default()
            };
            return;
        };
        if self.last == Some(levels) {
            return;
        }
        let previous = self.last.replace(levels);
        for (bar, sample) in self.bars.iter_mut().zip(levels.bands) {
            *bar = sample.max(bar.saturating_sub(18));
        }
        let [low, middle, high_bar] = self.bars;
        let peak = low.max(middle).max(high_bar);
        if self.meter != MeterStyle::Off {
            self.history.rotate_left(1);
            self.history[self.history.len() - 1] = levels.bands;
            self.phase = (self.phase + f32::from(peak) * 0.002) % std::f32::consts::TAU;
        }
        if self.dancing() {
            self.dance.advance(levels, previous, self.mode, peak > 8);
            if !self.dancing() {
                self.disable_mode();
                self.clear_if_off();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attacks_accelerate_the_reels_once_then_release_with_the_song() {
        let mut fx = Effects {
            mode: true,
            ..Default::default()
        };
        let frame = |millis, bass| {
            Some(Levels {
                millis,
                bands: [bass, 45, 28],
            })
        };
        for i in 0..10 {
            fx.observe(frame(100 * i, 45));
        }
        let steady = fx.dance.tick;
        assert_eq!(fx.dance.pulse, 0);
        fx.observe(frame(1000, 80));
        assert!(fx.dance.tick > steady + 1);
        assert_eq!(fx.dance.beat, 2);
        fx.observe(frame(1000, 80));
        assert_eq!(fx.dance.pulse, 400);
        fx.observe(frame(1100, 99));
        assert_eq!(fx.dance.beat, 2);
        assert_eq!(fx.dance.pulse, 300);
        fx.observe(frame(1300, 45));
        fx.observe(frame(1400, 45));
        assert_eq!(fx.dance.pulse, 0);
        fx.observe(frame(1500, 80));
        fx.observe(frame(1700, 45));
        fx.observe(frame(1900, 45));
        assert_eq!(fx.dance.theme, 0);
        fx.observe(frame(2000, 80));
        assert_eq!(fx.dance.theme, 1);
        fx.observe(None);
        assert_eq!(fx.dance.fade, 0);
        assert_eq!(fx.dance.pulse, 0);
    }
}
