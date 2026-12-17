//! One timeline, transport, current track, volume and hint row.
//! Space determines their placement. Browser playback delegates transport.
use super::*;

impl Screen<'_> {
    pub(super) fn playbar(&mut self) {
        let a = self.app;
        let expanded = a.expanded_playbar();
        let top = a.frame_bottom(self.area.height);
        let content = if expanded {
            self.player_surface(top + 2)
        } else if a.minimal() && self.area.height >= 16 {
            self.frame(0, top, self.area.width, 4);
            self.surfaces.player = self.surface(Rect::new(0, top, self.area.width, 4), true);
            Rect::new(2, top + 1, self.area.width - 4, 2)
        } else {
            self.put(0, top, 1, self.glyph("+", "├"), self.p.rule);
            self.put(
                self.area.width - 1,
                top,
                1,
                self.glyph("+", "┤"),
                self.p.rule,
            );
            Rect::new(1, top, self.area.width - 2, 2)
        };
        let y = content.bottom() - 1;
        if self.area.width < 40 {
            self.narrow_playbar(content);
            self.playbar_hints();
            return;
        }
        // Keep the seek span fixed as the remaining minutes count down.
        let inset = if expanded || a.minimal() {
            clock(a.player.duration().max(a.player.seconds)).len() as u16 + 2
        } else {
            0
        };
        let seconds = self.progress(
            content.left() + inset,
            content.top(),
            content.width - 2 * inset,
        );
        if a.external_music() {
            self.browser_action(y);
        } else {
            let start = self.transport(content.left().max(2), y);
            let end = self.volume(content.right(), y);
            let right = self.times(content, seconds, inset, end);
            let (start, right) = self.playback_modes(start, right, y);
            self.current_track(content, start, right);
        }
        self.playbar_hints();
    }

    fn narrow_playbar(&mut self, content: Rect) {
        let y = content.y;
        if self.app.external_music() {
            self.put(content.x, y, content.width, "External player", self.p.soft);
            if self.app.music_page().is_some_and(|page| page.songs()) {
                self.button(
                    content.x,
                    y + 1,
                    "Open in YouTube",
                    Pause,
                    self.p.playing.bold(),
                );
            }
            return;
        }
        let time_width =
            clock(self.app.player.duration().max(self.app.player.seconds)).len() as u16;
        let left = content.x + time_width + 1;
        let seconds = self.progress(left, y, content.right() - left);
        self.put(content.x, y, time_width, clock(seconds), self.p.text);
        let start = self.transport(content.x, y + 1);
        if self.app.titles_only() {
            let player = &self.app.player;
            let label = if player.muted {
                "Mute".into()
            } else {
                format!("{:>3}%", player.volume())
            };
            self.put(content.right() - 4, y + 1, 4, label, self.p.soft);
            self.hit(content.right() - 4, y + 1, 4, Target::Volume);
        } else {
            self.current_track(content, start, content.right());
        }
    }

    fn browser_action(&mut self, y: u16) {
        let a = self.app;
        let p = self.p;
        if a.music_page().is_some_and(|page| page.songs()) {
            self.button(2, y, "Open in YouTube Music", Pause, p.playing.bold());
            self.put(
                25,
                y,
                self.area.width.saturating_sub(26),
                format!("{}  External player", self.keycap(Pause)),
                p.soft,
            );
        } else {
            self.put(
                2,
                y,
                self.area.width - 4,
                "YouTube Music   /   External player",
                p.soft,
            );
        }
    }

    fn transport(&mut self, left: u16, y: u16) -> u16 {
        let p = self.p;
        let (previous, play, pause, next, gap) = if self.plain {
            (" < ", " > ", "II ", " > ", 1)
        } else if !self.app.config.ui.nerd_font {
            (" < ", " ▶ ", " ⏸ ", " > ", 1)
        } else if self.app.minimal() {
            ("  ", "  ", "  ", "  ", 1)
        } else if self.app.expanded_playbar() {
            // The Material glyphs fill more of a single Nerd Font Mono cell.
            (" 󰒮 ", "  󰐊  ", "  󰏤  ", " 󰒭 ", 3)
        } else {
            ("  ", "    ", "    ", "  ", 3)
        };
        let (toggle, ink) = if self.app.player.paused {
            (play, p.play)
        } else {
            (pause, p.pause)
        };
        let expanded = self.app.expanded_playbar();
        let skip = if expanded { p.soft } else { p.chrome };
        let accent = if expanded {
            ink.bold()
        } else {
            p.bar.patch(ink)
        };
        let mut x = left;
        let mut center = left;
        for (text, action, style) in [
            (previous, Previous, skip),
            (toggle, Pause, accent),
            (next, Next, skip),
        ] {
            if expanded {
                x = center - text.width() as u16 / 2;
                center += if self.area.width >= 100 { 7 } else { 6 };
            }
            self.button(x, y, text, action, style);
            x += text.width() as u16 + gap;
        }
        if expanded { x - gap } else { x }
    }

    // Reserve room for active labels so toggling never moves the song or [+].
    fn playback_modes(&mut self, start: u16, end: u16, y: u16) -> (u16, u16) {
        use crate::playback::Repeat as Mode;
        let space = end.saturating_sub(start);
        if space < 28 {
            return (start, end);
        }
        let shuffled = self.app.player.shuffled();
        let mode = self.app.player.repeat;
        let (shuffle, repeat, repeat_x, bounds) = if space >= 50 {
            let repeat = match mode {
                Mode::Off => "Repeat",
                Mode::All => "Repeat all",
                Mode::One => "Repeat one",
            };
            (
                if shuffled { "Shuffle*" } else { "Shuffle" },
                repeat,
                end - 12,
                (start + 10, end - 12),
            )
        } else {
            // Group both controls beside Next to keep the middle of an
            // 80-column player available for the full song and artist.
            let repeat = match mode {
                Mode::Off => "RP",
                Mode::All => "RA",
                Mode::One => "R1",
            };
            (
                if shuffled { "S*" } else { "SH" },
                repeat,
                start + 4,
                (start + 6, end),
            )
        };
        let active = self.p.playing.bold();
        self.button(
            start + 1,
            y,
            shuffle,
            Shuffle,
            if shuffled { active } else { self.p.soft },
        );
        self.button(
            repeat_x,
            y,
            repeat,
            Repeat,
            if mode == Mode::Off {
                self.p.soft
            } else {
                active
            },
        );
        bounds
    }

    fn progress(&mut self, x: u16, y: u16, width: u16) -> u32 {
        let a = self.app;
        let p = self.p;
        let (done, seconds) = a.playhead(width);
        let (line, played, rest, marker) = if a.expanded_playbar() {
            ("━", p.pause, p.chrome, p.text)
        } else {
            ("─", p.playing, p.rule, p.playing)
        };
        self.rule(x, y, width, self.glyph("-", "─"), rest);
        self.rule(x, y, done, self.glyph("=", line), played);
        let dot = if a.config.ui.nerd_font { "" } else { "•" };
        self.put(x + done, y, 1, self.glyph("|", dot), marker);
        if a.can_scrub() {
            self.hit(x, y, width, Target::Progress);
        }
        seconds
    }

    fn times(&mut self, content: Rect, seconds: u32, inset: u16, end: u16) -> u16 {
        let p = self.p;
        let duration = self.app.player.duration();
        if inset == 0 {
            let right = end - 17;
            self.put(
                right,
                content.bottom() - 1,
                13,
                format!("{} / {}", clock(seconds), clock(duration)),
                p.playing,
            );
            return right;
        }
        let y = content.top();
        let time_width = inset - 2;
        self.put(content.left(), y, time_width, clock(seconds), p.text);
        let remaining = if duration == 0 {
            "--:--".to_owned()
        } else {
            format!(
                "{}{}",
                self.glyph("-", "−"),
                clock(duration.saturating_sub(seconds))
            )
        };
        let len = remaining.width() as u16;
        self.put(content.right() - len, y, len, remaining, p.soft);

        end
    }

    fn volume(&mut self, end: u16, y: u16) -> u16 {
        if self.app.minimal() {
            let x = self.area.width - 11;
            let volume = self.app.player.volume();
            if self.app.player.muted {
                self.put(x + 4, y, 5, "MUTED", self.p.soft);
            } else {
                let ticks = (u16::from(volume) + 12) / 25;
                self.rule(x, y, ticks, self.glyph("#", "▮"), self.p.play);
                self.rule(x + ticks, y, 4 - ticks, self.glyph("-", "▯"), self.p.chrome);
                self.put(x + 5, y, 4, format!("{volume:>3}%"), self.p.soft);
            }
            self.hit(x, y, 9, Target::Volume);
            return x;
        }
        let a = self.app;
        let p = self.p;
        let volume = a.player.volume();
        let expanded = a.expanded_playbar();
        let width = if expanded { 15 } else { 10 };
        let x = end - width;
        self.hit(x, y, width, Target::Volume);
        if !expanded {
            let label = if a.player.muted { "MUTED" } else { "VOL" };
            self.put(x, y, width, format!("{label} {volume}%"), p.soft);
            return x;
        }
        if a.player.muted {
            self.put(x + 5, y, 5, "MUTED", p.soft);
        } else {
            // Each of the ten ticks spans three volume steps.
            let steps = u16::from(a.player.volume_step());
            let ticks = steps / 3;
            // The original meter dims unused blocks. Keep them distinct without color.
            let empty = if p.play.fg == p.chrome.fg {
                "▯"
            } else {
                "▮"
            };
            self.rule(x, y, ticks, self.glyph("#", "▮"), p.play);
            match steps % 3 {
                1 => self.put(x + ticks, y, 1, self.glyph(".", "·"), p.play),
                2 => self.put(x + ticks, y, 1, self.glyph("+", "▪"), p.play),
                _ => (),
            }
            let used = steps.div_ceil(3);
            self.rule(x + used, y, 10 - used, self.glyph("-", empty), p.chrome);
        }
        self.put(end - 4, y, 4, format!("{volume:>3}%"), p.text);
        x
    }

    fn current_track(&mut self, content: Rect, start: u16, end: u16) {
        let a = self.app;
        let player = &a.player;
        let id = player.playing().track.get();
        let item = Item::Track(id);
        let expanded = a.expanded_playbar();
        let (title, artist) = if player.queue().is_empty() {
            ("Queue empty".into(), "".into())
        } else {
            let title = a.title_of(item);
            let status: std::borrow::Cow<'_, str> = match player.status {
                Status::Loading if a.music_page().is_some() && player.paused => "Ready".into(),
                Status::Buffering(percent) => format!("Buffering {percent}%").into(),
                status => status.label().into(),
            };
            match player.status {
                Status::Demo => (title, item.subtitle()),
                Status::Playing | Status::Paused if a.width < 40 => (title, "".into()),
                _ if !expanded => (format!("{status:<7}  {title}").into(), "".into()),
                Status::Playing | Status::Paused => {
                    (title, a.track_channel(id).unwrap_or_default().into())
                }
                _ => (status, title),
            }
        };
        let add = a.playlist_playing().is_some() && end.saturating_sub(start) >= 18;
        if !expanded {
            let text = if a.width >= 80 && !artist.is_empty() {
                format!("{title}  /  {artist}").into()
            } else {
                title
            };
            let room = end - start - 2 - if add { 5 } else { 0 };
            let offset = if a.minimal() {
                room.saturating_sub(text.width() as u16) / 2
            } else {
                0
            };
            self.clipped(
                start + 1 + offset,
                content.bottom() - 1,
                room,
                &text,
                self.p.text.bold(),
            );
            if add {
                self.button(
                    start + 3 + offset + room.min(text.width() as u16),
                    content.bottom() - 1,
                    "[+]",
                    AddToPlaylist,
                    self.p.marked,
                );
            }
            return;
        }
        let y = content.bottom() - 1;
        let room = end - start - if add { 7 } else { 2 };
        let artist = if a.width < 80 { "" } else { &artist };
        let gap = if artist.is_empty() { 0 } else { 5 };
        // Share the line evenly, lending unused title space to the artist.
        let available = usize::from(room - gap);
        let title_len = title.width();
        let artist_w = artist
            .width()
            .min(available - title_len.min(available.div_ceil(2)));
        let title_w = title_len.min(available - artist_w) as u16;
        let artist_w = artist_w as u16;
        let used = title_w + gap + artist_w;
        let centered = content.left() + (content.width - used) / 2;
        let x = centered.clamp(start + 1, start + 1 + room - used);
        self.clipped(x, y, title_w, &title, self.p.text.bold());
        if gap != 0 {
            self.put(
                x + title_w + 2,
                y,
                1,
                self.glyph("/", "·"),
                self.p.pause.bold(),
            );
            self.clipped(x + title_w + gap, y, artist_w, artist, self.p.soft);
        }
        if add {
            self.button(
                x + title_w + gap + artist_w + 2,
                y,
                "[+]",
                AddToPlaylist,
                self.p.marked,
            );
        }
    }
}
