use super::*;

impl Screen<'_> {
    pub(super) fn keycap(&self, action: Action) -> String {
        // Editors reserve printable keys for text, even when they are navigation aliases.
        let key = match &self.app.layer {
            Some(Layer::Edit(..)) => self.app.config.keys.editor_binding(action),
            _ => self.app.config.keys.key(action),
        };
        self.app.config.format_key(key)
    }
    fn hints(&mut self, mut x: u16, y: u16, end: u16, actions: &[(Action, &str)]) -> u16 {
        for &(a, label) in actions {
            let key = self.keycap(a);
            if key.is_empty() {
                continue;
            }
            let width = (key.width() + label.width() + 1) as u16;
            if end.saturating_sub(x) < width {
                continue;
            }
            self.hint(x, y, &key, label);
            x += width + 3;
        }
        x
    }
    fn hint(&mut self, x: u16, y: u16, key: &str, label: &str) {
        let len = key.width() as u16;
        self.put(x, y, len, key, self.p.text.bold());
        self.put(x + len + 1, y, label.len() as u16, label, self.p.soft);
    }
    fn shortcuts(&mut self, y: u16) {
        let app = self.app;
        if let Some(layer) = &app.layer {
            if matches!(layer, Layer::Help(_)) {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[
                        (Cancel, "close"),
                        (Up, "up"),
                        (Down, "down"),
                        (Open, "close"),
                    ],
                );
                return;
            }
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
            if matches!(layer, Layer::Edit(Editor::MusicSearch(_), ..)) {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[(Cancel, "cancel"), (Open, "search")],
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
        if !app.external_music() {
            x = self.hints(x, y, end, &[(Pause, "play/pause")]);
        }
        if matches!(app.focus, Pane::Browse | Pane::List | Pane::Queue) {
            x = self.hints(x, y, end, &[(Open, "select")]);
        }
        let help = self.keycap(Help);
        let help_x = end.saturating_sub(help.width() as u16 + 6);
        let limit = if help_x >= x + 2 {
            self.hints(help_x, y, end, &[(Help, "help")]);
            help_x - 2
        } else {
            end
        };
        self.hints(x, y, limit, &pane_hints(app));
    }

    pub(super) fn playbar_hints(&mut self) {
        let a = self.app;
        let p = self.p;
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
                let choices = keys
                    .continuations(&a.prefix.first)
                    .into_iter()
                    .filter(|(_, action)| show_playbar_hint(a, *action))
                    .map(|(key, action)| {
                        format!("{} {}", a.config.format_key(key), a.label(action))
                    })
                    .collect::<Vec<_>>()
                    .join("   ");
                if choices.is_empty() {
                    String::new()
                } else {
                    format!("{}   {choices}", a.config.format_key(&a.prefix.first))
                }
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

// Signed-in Home and Library also open Playlists. Keep these bindings in
// Help, outside both the regular row and the delayed shortcut suggestions.
fn show_playbar_hint(app: &App, action: Action) -> bool {
    match action {
        Playlists => false,
        Home | Library if app.music_page().is_some() => false,
        _ => app.supported(action),
    }
}

// Only the available actions change with the focused content. The playbar
// handles binding labels, priority and fitting them into the terminal.
fn pane_hints(app: &App) -> Vec<(Action, &'static str)> {
    let mut actions = Vec::with_capacity(10);
    match app.focus {
        Pane::Browse => actions.extend([(Filter, "filter"), (Cancel, "back")]),
        Pane::Queue => actions.extend([
            (Filter, "filter"),
            (MoveUp, "up"),
            (MoveDown, "down"),
            (Remove, "remove"),
            (Undo, "undo"),
            (Shuffle, "shuffle"),
            (Repeat, "repeat"),
            (Jump, "current"),
            (Cancel, "back"),
        ]),
        Pane::Comments => {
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
            actions.extend([
                (WriteComment, "comment"),
                (Filter, "filter"),
                (Cancel, "back"),
            ]);
        }
        Pane::Related => {
            let label = if app.external_music() || app.related().is_empty() {
                "open"
            } else if app.queued_related().is_some() {
                "show in queue"
            } else {
                "queue"
            };
            actions.extend([(Open, label), (Filter, "filter"), (Cancel, "back")]);
        }
        Pane::Lyrics => {
            let timed = app.sheet().is_some_and(|s| s.timed());
            if app.music_page().is_some() {
                let label = if app.seek_lyric_selection() {
                    "seek"
                } else if app.offer_online_lyrics() {
                    "online lyrics"
                } else {
                    "load lyrics"
                };
                actions.push((Open, label));
            } else if timed || !app.is_local() {
                actions.push((Open, "seek"));
            }
            if app.is_local() || app.music_page().is_some() {
                actions.push((Filter, "filter"));
                if timed {
                    actions.push((Follow, "follow"));
                }
                actions.extend([(Transliteration, "alternate"), (Cancel, "back")]);
            } else {
                actions.extend([
                    (Cancel, "back"),
                    (Filter, "filter"),
                    (Queue, "queue"),
                    (Lyrics, "lyrics"),
                ]);
            }
        }
        Pane::List => {
            if let Some(page) = app.music_page() {
                if page.key.is_none() {
                    actions.push((MusicSearch, "search"));
                } else {
                    actions.extend([(Filter, "filter"), (Refresh, "refresh")]);
                    if page.songs() {
                        actions.push((AddToPlaylist, "add"));
                    }
                    if !page.songs() || app.external_music() {
                        actions.push((MusicSearch, "search"));
                    }
                }
            } else if app.is_local() {
                actions.extend([
                    (Queue, "queue"),
                    (Filter, "filter"),
                    (AddToPlaylist, "add"),
                    (Append, "append"),
                    (PlayNext, "play next"),
                    (Sort, "sort"),
                ]);
            } else {
                if !app.view().marks.is_empty() {
                    actions.push((Append, "append"));
                }
                actions.extend([
                    (Filter, "filter"),
                    (AddToPlaylist, "add"),
                    (Browse, "browse"),
                ]);
                if app.visible_context().is_none() {
                    actions.extend([(Lyrics, "lyrics"), (Queue, "queue")]);
                }
                actions.extend([(Sort, "sort"), (Theme, "theme"), (Reload, "reload")]);
            }
        }
    }
    actions.retain(|(action, _)| show_playbar_hint(app, *action));
    actions
}
