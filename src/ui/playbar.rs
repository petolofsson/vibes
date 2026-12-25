//! One timeline, transport, current track, volume and hint row.
//! Space determines their placement. Browser playback delegates transport.
use super::*;

const INLINE_TIME_WIDTH: u16 = 17;
const MODE_WIDTH: u16 = 8; // Three cells after volume, two buttons and one spacer.
const SHARE_INLINE_WIDTH: u16 = 100;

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
            let retry_shown = self.narrow_playbar(content);
            self.playbar_hints(content, retry_shown);
            return;
        }
        self.meter_background(content);
        // Keep the seek span fixed as the remaining minutes count down.
        let inset = if expanded || a.minimal() {
            clock(a.player.duration().max(a.player.seconds)).len() as u16 + 2
        } else {
            0
        };
        // Keep the title, buffering status and playlist button readable
        // on narrow screens. The button must sit outside the seek target.
        let mut timeline = content;
        if a.width < SHARE_INLINE_WIDTH && a.allowed(Share) {
            timeline.width -= 7;
            self.button(
                content.right() - 5,
                content.top(),
                "Share",
                Share,
                self.p.marked,
            );
        }
        let seconds = self.progress(
            timeline.left() + inset,
            timeline.top(),
            timeline.width - 2 * inset,
        );
        let retry_shown = if a.external_music() {
            self.browser_action(y);
            false
        } else {
            let start = self.transport(content.left().max(2), y);
            let end = self.volume_and_modes(start, content.right(), y);
            let right = self.times(timeline, seconds, inset, end);
            self.current_track(content, start, right)
        };
        self.playbar_hints(content, retry_shown);
    }

    fn narrow_playbar(&mut self, content: Rect) -> bool {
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
            return false;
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
            false
        } else {
            self.current_track(content, start, content.right())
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

    fn playback_modes(&mut self, end: u16, y: u16) {
        use crate::playback::Repeat as Mode;
        let shuffled = self.app.player.shuffled();
        let mode = self.app.player.repeat;
        // Fixed two-cell targets keep both icons still as their state changes.
        let (off, all, one, shuffle) = if self.plain {
            ("RP", "RA", "R1", if shuffled { "S*" } else { "SH" })
        } else if self.app.config.ui.nerd_font {
            ("󰑖 ", "󰑖 ", "󰑘 ", "󰒝 ")
        } else {
            ("⇄ ", "⇄ ", "⇄1", "⤨ ")
        };
        let repeat = match mode {
            Mode::Off => off,
            Mode::All => all,
            Mode::One => one,
        };
        let active = self.p.playing.bold();
        self.button(
            end - 5,
            y,
            repeat,
            Repeat,
            if mode == Mode::Off {
                self.p.soft
            } else {
                active
            },
        );
        self.button(
            end - 2,
            y,
            shuffle,
            Shuffle,
            if shuffled { active } else { self.p.soft },
        );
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
            let right = end - INLINE_TIME_WIDTH;
            // Keep a gap before volume, even for recordings over 99 minutes.
            let elapsed = clock(seconds);
            let total = if duration == 0 {
                "--:--".into()
            } else {
                clock(duration)
            };
            let label = if elapsed.len() + total.len() + 3 <= 16 {
                format!("{elapsed} / {total}")
            } else if elapsed.len() + total.len() < 16 {
                format!("{elapsed}/{total}")
            } else {
                elapsed
            };
            self.put(right, content.bottom() - 1, 16, label, p.playing);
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

    fn volume_and_modes(&mut self, start: u16, mut end: u16, y: u16) -> u16 {
        if self.app.minimal() {
            let x = self.area.width - 11;
            let volume = self.app.player.volume();
            if self.app.player.muted {
                self.put(x + 4, y, 5, "MUTED", self.p.soft);
            } else {
                if !self.compact_meter(x, y) {
                    let ticks = (u16::from(volume) + 12) / 25;
                    self.rule(x, y, ticks, self.glyph("#", "▮"), self.p.play);
                    self.rule(x + ticks, y, 4 - ticks, self.glyph("-", "▯"), self.p.chrome);
                }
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
        // Short windows also put the clock on this row. Leave at least
        // twenty cells for the track and its playlist action.
        let clock_width = if expanded { 0 } else { INLINE_TIME_WIDTH };
        let show_modes = end.saturating_sub(start + width + clock_width) >= 20 + MODE_WIDTH;
        if show_modes {
            self.playback_modes(end, y);
            end -= MODE_WIDTH;
        }
        let x = end - width;
        self.hit(x, y, width, Target::Volume);
        if !expanded {
            if self.compact_meter(x, y) {
                self.put(x + 5, y, 4, format!("{volume:>3}%"), p.soft);
                return x;
            }
            let label = if a.player.muted { "MUTED" } else { "VOL" };
            let text = format!("{label} {volume}%");
            let left = if show_modes {
                end - text.len() as u16
            } else {
                x
            };
            self.put(left, y, width, text, p.soft);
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

    fn song_buttons(&mut self, mut x: u16, y: u16, add: bool, share: bool) {
        if add {
            self.button(x, y, "[+]", AddToPlaylist, self.p.marked);
            x += 5;
        }
        if share {
            self.button(x, y, "Share", Share, self.p.marked);
        }
    }

    // Return whether the retry binding fits here, leaving the footer for
    // the cause and the remaining actions on narrow screens.
    fn current_track(&mut self, content: Rect, start: u16, end: u16) -> bool {
        let a = self.app;
        let player = &a.player;
        let id = player.playing().track.get();
        let item = Item::Track(id);
        let expanded = a.expanded_playbar();
        let width = end - start;
        let add = a.playlist_playing().is_some() && width >= 18;
        let share = a.width >= SHARE_INLINE_WIDTH && a.allowed(Share);
        let room = width - 2 - if add { 5 } else { 0 } - if share { 7 } else { 0 };
        let retry = self
            .inline_retry(room)
            .filter(|_| !player.queue().is_empty());
        let retry_width = retry.as_deref().map_or(0, |key| key.width() as u16);
        let (title, artist) = if player.queue().is_empty() {
            ("Queue empty".into(), "".into())
        } else {
            let title = a.title_of(item);
            let status: std::borrow::Cow<'_, str> = match player.status {
                Status::Loading if a.music_page().is_some() && player.paused => "Ready".into(),
                Status::Buffering(percent) => format!("Buffering {percent}%").into(),
                status => retry.as_deref().unwrap_or(status.label()).into(),
            };
            match player.status {
                Status::Demo => (title, item.subtitle()),
                // The transport already indicates play/pause. Keep the title in
                // the same place across both states, even on a short screen.
                Status::Playing | Status::Paused => {
                    (title, a.track_channel(id).unwrap_or_default().into())
                }
                _ if retry_width != 0 && retry_width + 3 > room => (status, "".into()),
                _ if !expanded || a.width < 80 => (format!("{status}  {title}").into(), "".into()),
                _ => (status, title),
            }
        };
        if !expanded {
            let text = if a.width >= 80 && !artist.is_empty() {
                format!("{title}  /  {artist}").into()
            } else {
                title
            };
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
                self.p.playback_status(player.status),
            );
            if retry_width != 0 {
                self.hit(
                    start + 1 + offset,
                    content.bottom() - 1,
                    retry_width,
                    Target::Button(Pause),
                );
            }
            self.song_buttons(
                start + 3 + offset + room.min(text.width() as u16),
                content.bottom() - 1,
                add,
                share,
            );
            return retry_width != 0;
        }
        let y = content.bottom() - 1;
        let artist = if a.width < 80 { "" } else { &artist };
        let title_len = title.width();
        let artist_len = artist.width();
        let gap = if artist.is_empty() {
            0
        } else if title_len + artist_len + 5 > usize::from(room) {
            3
        } else {
            5
        };
        // Share the line evenly, lending unused title space to the artist.
        let available = usize::from(room - gap);
        let artist_w = artist_len.min(available - title_len.min(available.div_ceil(2)));
        let title_w = title_len.min(available - artist_w) as u16;
        let artist_w = artist_w as u16;
        let used = title_w + gap + artist_w;
        let centered = content.left() + (content.width - used) / 2;
        let x = centered.clamp(start + 1, start + 1 + room - used);
        self.clipped(x, y, title_w, &title, self.p.playback_status(player.status));
        if gap != 0 {
            self.put(
                x + title_w + gap / 2,
                y,
                1,
                self.glyph("/", "·"),
                self.p.pause.bold(),
            );
            self.clipped(x + title_w + gap, y, artist_w, artist, self.p.soft);
        }
        self.song_buttons(x + used + 2, y, add, share);
        false
    }
}
