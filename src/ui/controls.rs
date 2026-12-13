use super::*;

impl Screen<'_> {
    pub(super) fn keycap(&self, action: Action) -> String {
        // Editors reserve printable keys for text, even when they are navigation aliases.
        let key = match (&self.app.layer, action) {
            (Some(Layer::Edit(..)), Cancel | Open | Up | Down) => self.app.editor_binding(action),
            _ => self.app.config.keys.key(action),
        };
        self.app.config.format_key(key)
    }
    pub(super) fn hints(&mut self, mut x: u16, y: u16, end: u16, actions: &[(Action, &str)]) {
        for &(a, label) in actions {
            let key = self.keycap(a);
            if key.is_empty() {
                continue;
            }
            let label_width = if a == Pause && label == "pause" {
                label.width().max(6)
            } else {
                label.width()
            };
            let width = (key.width() + label_width + 1) as u16;
            if end.saturating_sub(x) < width {
                continue;
            }
            self.hint(x, y, &key, label);
            x += width + 3;
        }
    }
    pub(super) fn hint(&mut self, x: u16, y: u16, key: &str, label: &str) {
        let len = key.width() as u16;
        self.put(x, y, len, key, self.p.text.bold());
        self.put(x + len + 1, y, label.len() as u16, label, self.p.soft);
    }
    pub(super) fn shortcuts(&mut self, y: u16) {
        let app = self.app;
        if let Some(layer) = &app.layer {
            if let Layer::Edit(Editor::Comment(_), _, n) = layer
                && app.public_comments()
            {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[
                        (Cancel, "cancel"),
                        if *n == 0 {
                            (Down, "select Submit")
                        } else {
                            (Open, "submit")
                        },
                        (Up, "edit"),
                    ],
                );
                return;
            }
            let actions = [
                (Cancel, "cancel"),
                (Open, "select"),
                (Up, "up"),
                (Down, "down"),
            ];
            let visible = if matches!(
                layer,
                Layer::Edit(Editor::Filter, ..) | Layer::ConfirmQuit(_)
            ) {
                2
            } else {
                actions.len()
            };
            self.hints(1, y, self.area.width, &actions[..visible]);
            return;
        }
        let quit = self.keycap(Quit);
        let right = self.area.width.saturating_sub(quit.width() as u16 + 6);
        self.hints(right, y, self.area.width, &[(Quit, "quit")]);
        let end = right.saturating_sub(2);
        let up = self.keycap(Up);
        let down = self.keycap(Down);
        let left = self.keycap(PrevFocus);
        let right = self.keycap(Focus);
        let navigation = if [&up, &left, &down, &right]
            .iter()
            .all(|key| key.width() == 1)
        {
            format!("{up}{left}{down}{right}")
        } else if up.width() == 1 && down.width() == 1 {
            format!("{up}{down}")
        } else {
            format!("{up}/{down}")
        };
        let mut x = 1;
        if navigation.width() + 8 < end as usize {
            self.hint(x, y, &navigation, "nav");
            x += navigation.width() as u16 + 7;
        }
        let mut actions = Vec::with_capacity(11);
        if app.focus == Pane::Queue {
            actions.extend([
                (Open, "play"),
                (MoveUp, "up"),
                (MoveDown, "down"),
                (Remove, "remove"),
                (Undo, "undo"),
                (Shuffle, "shuffle"),
                (Repeat, "repeat"),
                (Jump, "current"),
                (Cancel, "back"),
            ]);
        } else if app.focus == Pane::Comments {
            if app.public_comments() {
                actions.push((
                    Open,
                    if app.conversation.open {
                        "reply"
                    } else {
                        "thread"
                    },
                ));
            }
            actions.extend([(WriteComment, "comment"), (Cancel, "back")]);
        } else if app.focus == Pane::Related {
            actions.extend([
                (
                    Open,
                    if app.external_music() || app.related().is_empty() {
                        "open"
                    } else if app.queued_related().is_some() {
                        "show in queue"
                    } else {
                        "queue"
                    },
                ),
                (Cancel, "back"),
            ]);
        } else if app.focus == Pane::Lyrics && (app.is_local() || app.music_page().is_some()) {
            if app.music_page().is_some() {
                actions.push((
                    Open,
                    if app.seek_lyric_selection() {
                        "seek"
                    } else if app.offer_online_lyrics() {
                        "online lyrics"
                    } else {
                        "load lyrics"
                    },
                ));
                if app.sheet().is_some_and(|s| s.timed()) {
                    actions.push((Follow, "follow"));
                }
            } else if app.is_local() && app.sheet().is_some_and(|s| s.timed()) {
                actions.extend([(Open, "seek"), (Follow, "follow")]);
            }
            if app.supported(Transliteration) {
                actions.push((Transliteration, "alternate"));
            }
            actions.push((Cancel, "back"));
        } else if let Some(page) = app.music_page() {
            if app.focus == Pane::Browse {
                actions.extend([(Open, "open"), (Cancel, "back")]);
            } else if page.key.is_none() {
                actions.extend([
                    (Open, "playlists"),
                    (MusicSearch, "search songs"),
                    (RevokeAccess, "account"),
                ]);
            } else {
                actions.push((
                    Open,
                    if matches!(app.view().selected(), Some(Item::Track(_)))
                        && !app.external_music()
                    {
                        "play"
                    } else {
                        "open"
                    },
                ));
                if page.songs() && app.expanded_playbar() {
                    if !app.player.queue().is_empty() {
                        actions.push((Pause, if app.player.paused { "resume" } else { "pause" }));
                    }
                    actions.extend([
                        (Filter, "filter"),
                        (Refresh, "refresh"),
                        (AddToPlaylist, "add"),
                        (Playlists, "playlists"),
                    ]);
                } else {
                    actions.push((Back, "back"));
                    actions.push((Refresh, "refresh"));
                    actions.extend([(Filter, "filter"), (MusicSearch, "search")]);
                    if page.songs() {
                        actions.push((Playlists, "playlists"));
                        actions.push((AddToPlaylist, "add"));
                    }
                }
            }
        } else if app.is_local() {
            actions.extend([
                (Open, "play"),
                (Queue, "queue"),
                (Filter, "filter"),
                (AddToPlaylist, "add"),
                (Append, "append"),
                (PlayNext, "next"),
                (Sort, "sort"),
            ]);
        } else if app.focus == Pane::List {
            actions.push((Open, "open"));
            if !app.wide() && !app.view().marks.is_empty() {
                actions.push((Append, "append"));
            }
            actions.extend([(Filter, "filter"), (AddToPlaylist, "add")]);
            if !app.wide() {
                actions.extend([(Browse, "browse"), (Lyrics, "lyrics"), (Queue, "queue")]);
            } else {
                actions.push((Browse, "browse"));
                if app.context == Pane::List {
                    actions.extend([(Lyrics, "lyrics"), (Queue, "queue")]);
                }
            }
            actions.extend([(Sort, "sort"), (Theme, "theme"), (Reload, "reload")]);
        } else {
            let label = match app.focus {
                Pane::Lyrics => "seek",
                Pane::Queue => "play",
                _ => "open",
            };
            actions.extend([
                (Open, label),
                (Cancel, "back"),
                (Filter, "filter"),
                (Queue, "queue"),
                (Lyrics, "lyrics"),
            ]);
        }
        if app.focus != Pane::List && !actions.iter().any(|(a, _)| *a == Filter) {
            actions.insert(1, (Filter, "filter"));
        }
        let help = self.keycap(Help);
        let help_x = end.saturating_sub(help.width() as u16 + 6);
        let limit = if help_x >= x + 10 {
            self.hints(help_x, y, end, &[(Help, "help")]);
            help_x - 2
        } else {
            end
        };
        if app.music_page().is_some() {
            actions.retain(|(action, _)| app.supported(*action));
        }
        self.hints(x, y, limit, &actions);
    }
    fn transport(&mut self, left: u16, y: u16, compact: bool) -> u16 {
        let p = self.p;
        let (previous, play, pause, next, gap) = if self.plain {
            (" < ", " > ", "II ", " > ", 1)
        } else if !self.app.config.ui.nerd_font {
            (" < ", " ▶ ", " ⏸ ", " > ", 1)
        } else if compact {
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
        x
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

    fn playbar(&mut self) {
        let a = self.app;
        let p = self.p;
        let top = a.frame_bottom(self.area.height) + 2;
        let content = self.player_surface(top);

        let duration = a.player.duration();
        // Keep the seek span fixed as the remaining minutes count down.
        let time_width = clock(duration.max(a.player.seconds)).len() as u16;
        let inset = time_width + 2;
        let y = content.top();
        let seconds = self.progress(content.left() + inset, y, content.width - 2 * inset);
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

        let y = content.bottom() - 1;
        self.transport(content.left(), y, false);
        self.playbar_song(content);
        let x = content.right() - 15;
        self.hit(x, y, 15, Target::Volume);
        let volume = a.player.volume();
        if a.player.muted {
            self.put(x + 5, y, 5, "MUTED", p.soft);
        } else {
            // Each notch is half of one of the ten ticks.
            let steps = u16::from(volume) / 5;
            let ticks = steps / 2;
            let empty = if p.play.fg == p.chrome.fg {
                "▯"
            } else {
                "▮"
            };
            self.rule(x, y, ticks, self.glyph("#", "▮"), p.play);
            if steps % 2 == 1 {
                self.put(x + ticks, y, 1, self.glyph("+", "▪"), p.play);
            }
            let used = steps.div_ceil(2);
            self.rule(x + used, y, 10 - used, self.glyph("-", empty), p.chrome);
        }
        self.put(content.right() - 4, y, 4, format!("{volume:>3}%"), p.text);
    }

    fn playbar_song(&mut self, content: Rect) {
        let a = self.app;
        let player = &a.player;
        let id = player.playing().track.get();
        let item = Item::Track(id);
        let (title, artist) = if player.queue().is_empty() {
            ("Queue empty".into(), "".into())
        } else if matches!(
            player.status,
            Status::Playing | Status::Paused | Status::Demo
        ) {
            let artist = if player.status == Status::Demo {
                item.subtitle()
            } else {
                a.track_channel(id).unwrap_or_default().into()
            };
            (a.title_of(item), artist)
        } else {
            let label = match player.status {
                Status::Loading if a.music_page().is_some() && player.paused => "Ready",
                status => status.label(),
            };
            (label.into(), a.title_of(item))
        };
        // Reserve equal space at both ends, even for three-digit volume.
        let y = content.bottom() - 1;
        let room = content.width - 2 * 18;
        let gap = if artist.is_empty() { 0 } else { 5 };
        let artist_w = artist.width().min(usize::from((room - gap) / 2)) as u16;
        let title_w = title.width().min(usize::from(room - gap - artist_w)) as u16;
        let x = content.left() + (content.width - title_w - gap - artist_w) / 2;
        self.clipped(x, y, title_w, &title, self.p.text.bold());
        if gap != 0 {
            self.put(
                x + title_w + 2,
                y,
                1,
                self.glyph("/", "·"),
                self.p.pause.bold(),
            );
            self.clipped(x + title_w + gap, y, artist_w, &artist, self.p.soft);
        }
    }

    fn compact_footer(&mut self) {
        let a = self.app;
        let p = self.p;
        let player = &a.player;
        let y = self.area.height - 3;
        let width = self.area.width - 2;
        self.put(0, y - 1, 1, self.glyph("+", "├"), p.rule);
        self.put(self.area.width - 1, y - 1, 1, self.glyph("+", "┤"), p.rule);
        let seconds = self.progress(1, y - 1, width);
        if a.external_music() {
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
            return;
        }
        let compact = self.area.width < 60;
        let x = self.transport(2, y, compact);
        let now = Item::Track(player.playing().track.get());
        let right = self.area.width - if compact { 15 } else { 28 };
        let song = if player.queue().is_empty() {
            "Queue empty".into()
        } else if player.status != Status::Demo {
            let label = match player.status {
                Status::Loading if a.music_page().is_some() && player.paused => "Ready",
                status => status.label(),
            };
            // Reserve the width of "Playing" so pausing keeps the same title and truncation.
            format!("{label:<7}  {}", a.title_of(now))
        } else if a.width >= 80 {
            format!("{}  /  {}", now.title(), now.subtitle())
        } else {
            now.title().into_owned()
        };
        self.put(x + 1, y, right - x - 2, song, p.text.bold());
        self.put(
            right,
            y,
            13,
            format!("{} / {}", clock(seconds), clock(player.duration())),
            p.playing,
        );
        if !compact {
            let label = if player.muted { "MUTED" } else { "VOL" };
            let volume = format!("{label} {}%", player.volume());
            let x = self.area.width - 11;
            self.hit(x, y, 10, Target::Volume);
            self.put(x, y, 10, volume, p.soft);
        }
    }

    pub(super) fn footer(&mut self) {
        let a = self.app;
        let p = self.p;
        if a.expanded_playbar() {
            self.playbar();
        } else {
            self.compact_footer();
        }
        if let Status::Failed(reason) = a.player.status
            && a.layer.is_none()
            && !a.prefix.active()
        {
            let y = self.area.height - 1;
            let prefix = if self.area.width >= 90 {
                "Playback failed   "
            } else {
                ""
            };
            let message = format!("{prefix}{reason}");
            let x = 1 + message.width() as u16 + 3;
            self.put(1, y, self.area.width - 2, message, p.focus);
            let end = self.area.width - 1;
            let quit = end.saturating_sub(self.keycap(Quit).width() as u16 + 5);
            let limit = if quit >= x {
                self.hints(quit, y, end, &[(Quit, "quit")]);
                quit - 3
            } else {
                end
            };
            self.hints(x, y, limit, &[(Pause, "retry"), (Next, "skip")]);
            return;
        }
        self.footer_hints();
    }
    fn footer_hints(&mut self) {
        let a = self.app;
        let p = self.p;
        let status = if let Some(label) = a.music_loading() {
            format!("Loading {label}   {} Cancel", self.keycap(Cancel))
        } else if a.pending.is_some() {
            format!("Loading results   {} Cancel", self.keycap(Cancel))
        } else if a.retry.is_some() && !a.prefix.active() {
            format!(
                "Could not load. {} to retry, {} to dismiss",
                self.keycap(Open),
                self.keycap(Cancel)
            )
        } else if a.prefix.hinted {
            let keys = &a.config.keys;
            if a.prefix.first.is_empty() {
                format!(
                    "{} {}  {} Down  {} Up",
                    a.prefix.count,
                    self.glyph("x", "×"),
                    self.keycap(Down),
                    self.keycap(Up)
                )
            } else {
                format!(
                    "{}   {}",
                    a.config.format_key(&a.prefix.first),
                    keys.continuations(&a.prefix.first)
                        .iter()
                        .filter(|(_, action)| a.supported(*action))
                        .map(|(key, action)| format!(
                            "{} {}",
                            a.config.format_key(key),
                            a.label(*action)
                        ))
                        .collect::<Vec<_>>()
                        .join("   ")
                )
            }
        } else {
            a.notice.clone()
        };
        if status.is_empty() {
            self.shortcuts(self.area.height - 1);
        } else {
            self.put(
                1,
                self.area.height - 1,
                self.area.width - 2,
                status,
                p.focus,
            );
        }
    }
}
