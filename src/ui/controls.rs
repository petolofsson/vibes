use super::*;

impl Screen<'_> {
    pub(super) fn keycap(&self, action: Action) -> String {
        // Editors reserve printable keys for text, even when they are navigation aliases.
        let key = if self.app.editing() {
            self.app.config.keys.editor_binding(action)
        } else {
            self.app.config.keys.key(action)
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
    fn mode_hint(&self) -> Option<String> {
        use crate::playback::Repeat as Mode;
        let action = self.app.hovered_button(self.hits)?;
        let label = match action {
            Repeat => match self.app.player.repeat {
                Mode::Off => "Repeat off",
                Mode::All => "Repeat all",
                Mode::One => "Repeat one",
            },
            Shuffle if self.app.player.shuffled() => "Shuffle on",
            Shuffle => "Shuffle off",
            _ => return None,
        };
        let key = self.keycap(action);
        Some(if key.is_empty() {
            label.into()
        } else {
            format!("{label}  {key}")
        })
    }

    fn shortcuts(&mut self, y: u16, mode_hint: Option<&str>) {
        let app = self.app;
        if let Some(layer) = &app.layer {
            if app.pane_edit_suspended(layer) {
                self.hints(1, y, self.area.width, &[(Cancel, "cancel")]);
                return;
            }
            if matches!(layer, Layer::Help(_)) {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[
                        if app.editing() {
                            (Cancel, "clear")
                        } else {
                            (Cancel, "close")
                        },
                        if app.editing() {
                            (Erase, "erase")
                        } else {
                            (Filter, "find")
                        },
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
                        if *n == 0 {
                            (Down, "select Submit")
                        } else {
                            (Open, "submit")
                        },
                        (Cancel, "cancel"),
                        (Up, "edit"),
                    ],
                );
                return;
            }
            if matches!(layer, Layer::Edit(Editor::MusicSearch, ..)) {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[(Open, "search"), (Cancel, "cancel")],
                );
                return;
            }
            if app.needs_choice(layer) {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[(Down, "choose"), (Cancel, "cancel"), (Up, "choose")],
                );
                return;
            }
            if matches!(layer, Layer::Playlists(_)) {
                self.hints(
                    1,
                    y,
                    self.area.width,
                    &[
                        (Open, "add"),
                        (Cancel, "cancel"),
                        (Filter, "filter"),
                        (Up, "up"),
                        (Down, "down"),
                    ],
                );
                return;
            }
            let actions = [
                (
                    Open,
                    match layer {
                        Layer::Edit(Editor::Filter, ..) => "apply",
                        Layer::Edit(Editor::Comment(_) | Editor::PlaylistName(_), ..) => "save",
                        Layer::ConfirmQuit(_) => "quit",
                        Layer::Edit(Editor::Destination, ..) => "add",
                        _ => "select",
                    },
                ),
                (Cancel, "cancel"),
                (Up, "up"),
                (Down, "down"),
            ];
            let visible = if matches!(layer, Layer::ConfirmQuit(_)) {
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
        let mut end = right.saturating_sub(2);
        if let Some(hint) = mode_hint {
            let x = end.saturating_sub(hint.width() as u16);
            self.put(x, y, end - x, hint, self.p.text.bold());
            end = x.saturating_sub(2);
        }
        if app.titles_only() {
            self.hints(1, y, end, &[(Open, "select"), (Help, "help")]);
            return;
        }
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

    pub(super) fn selection_summary(&self) -> String {
        let v = self.app.list_view();
        let count = v.marked_count();
        let outside = self.hidden_marks;
        if outside == 0 {
            format!("{count} selected")
        } else if v.matching_only {
            format!("{} matching only", count - outside)
        } else if self.area.width < 40 {
            format!("All {count} / {outside} out")
        } else {
            format!("All {count} marked / {outside} outside filter")
        }
    }

    fn failure_reason(&self) -> Option<&'static str> {
        match self.app.player.status {
            Status::Failed(reason) if self.app.layer.is_none() && !self.app.prefix.active() => {
                Some(reason)
            }
            _ => None,
        }
    }

    // Move retry beside the transport when the footer cannot show both
    // retry and quit alongside the full reason.
    pub(super) fn inline_retry(&self, room: u16) -> Option<String> {
        let reason = self.failure_reason()?;
        if !self.app.minimal() {
            return None;
        }
        let key = self.keycap(Pause);
        let width = key.width() + " retry".width();
        let quit = self.keycap(Quit);
        let footer = reason.width()
            + width
            + 5
            + if quit.is_empty() {
                0
            } else {
                3 + quit.width() + " quit".width()
            };
        (!key.is_empty() && width <= usize::from(room) && footer > usize::from(self.area.width))
            .then(|| format!("{key} retry"))
    }

    fn playback_failure(&mut self, reason: &str, retry_shown: bool) {
        let y = self.area.height - 1;
        let end = self.area.width - 1;
        let hint = |action, label: &'static str| {
            let key = self.keycap(action);
            let width = (key.width() + 1 + label.width()) as u16;
            (!key.is_empty() && width < end).then_some((action, key, label, width))
        };
        let retry = if retry_shown {
            None
        } else {
            hint(Pause, "retry")
        };
        let actions = [retry, hint(Quit, "quit"), hint(Next, "skip")];
        let mut hints = actions.into_iter().flatten().peekable();
        let first = hints.peek().map_or(0, |hint| hint.3);
        let room = end - 1 - first;
        let gap = if room >= 9 { 3 } else { 1 };
        let available = room.saturating_sub(gap);
        let prefix = "Playback failed   ";
        let mut x = 1;
        if self.area.width >= 90 && prefix.width() + reason.width() <= usize::from(available) {
            self.put(x, y, prefix.len() as u16, prefix, self.p.error);
            x += prefix.len() as u16;
        }
        let message = if reason.width() > usize::from(available) && available < 12 {
            "Failed"
        } else {
            reason
        };
        let width = available.min(message.width() as u16);
        self.clipped(x, y, width, message, self.p.error);
        x += width + gap;
        let mut limit = end;
        for (action, key, label, width) in hints {
            if limit.saturating_sub(x) < width {
                continue;
            }
            // Keep Quit on the right, with Skip in the remaining gap.
            let left = if action == Quit {
                limit = (end - width).saturating_sub(3);
                end - width
            } else {
                let left = x;
                x += width + 3;
                left
            };
            self.hint(left, y, &key, label);
            self.hit(left, y, width, Target::Button(action));
        }
    }

    pub(super) fn playbar_hints(&mut self, content: Rect, retry_shown: bool) {
        let a = self.app;
        let p = self.p;
        let mut hint = if a.layer.is_none() {
            self.mode_hint()
        } else {
            None
        };
        if a.expanded_playbar()
            && let Some(label) = hint.take()
        {
            // The blank row between the timeline and controls keeps the
            // tooltip close to its button without covering the song or time.
            let right = content.right();
            let x = right.saturating_sub(label.width() as u16);
            let y = content.bottom() - 2;
            self.put(x, y, right - x, label, p.text.bold());
        }
        if let Some(error) = &a.playlist_error {
            self.clipped(
                1,
                self.area.height - 1,
                self.area.width - 2,
                &error.message,
                p.error,
            );
            return;
        }
        if let Some(reason) = self.failure_reason() {
            self.playback_failure(reason, retry_shown);
            return;
        }
        let mut ink = p.focus;
        let status = if let Some(label) = a.music_loading() {
            ink = p.info;
            format!("Loading {label}   {} Cancel", self.keycap(Cancel))
        } else if a.pending.is_some() {
            ink = p.info;
            format!("Loading results   {} Cancel", self.keycap(Cancel))
        } else if a.retry.is_some() && !a.prefix.active() {
            ink = p.error;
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
        } else if a.layer.is_none()
            && a.notice.is_empty()
            && let Some(edit) = a.queue_notice
            && edit.revision == a.player.revision()
        {
            ink = p.success;
            let key = self.keycap(Undo);
            let result = match (edit.next, self.area.width < 32) {
                (true, true) => format!("Next {}", edit.count),
                (true, false) => format!("Play next: {}", edit.count),
                (false, true) => format!("Added {}", edit.count),
                (false, false) => format!("Added {} to queue", edit.count),
            };
            let undo = format!("{key} Undo");
            let x = self.area.width.saturating_sub(1 + undo.width() as u16);
            if a.player.can_undo() && !key.is_empty() && x > 2 {
                let y = self.area.height - 1;
                self.clipped(1, y, x - 2, &result, ink);
                self.button(x, y, &undo, Undo, p.text);
                return;
            }
            result
        } else if a.layer.is_none()
            && a.focus == Pane::List
            && a.notice.is_empty()
            && self.hidden_marks > 0
        {
            let v = a.view();
            let summary = self.selection_summary();
            let key = self.keycap(MarkScope);
            if v.can_switch_mark_scope(self.hidden_marks) {
                let action = if v.matching_only {
                    "all marked"
                } else {
                    "matching only"
                };
                let mut label = if key.is_empty() {
                    format!("[{action}]")
                } else {
                    format!("{key} {action}")
                };
                if label.width() + summary.width() + 4 > self.area.width as usize {
                    label = if !key.is_empty() {
                        key
                    } else if v.matching_only {
                        "[all]".into()
                    } else {
                        "[matches]".into()
                    };
                }
                let x = self.area.width.saturating_sub(1 + label.width() as u16);
                if x > 2 {
                    let y = self.area.height - 1;
                    self.clipped(1, y, x - 2, &summary, p.marked);
                    self.button(x, y, &label, MarkScope, p.text);
                    return;
                }
            }
            summary
        } else {
            a.notice.clone()
        };
        if status.is_empty() {
            self.shortcuts(self.area.height - 1, hint.as_deref());
        } else {
            if let Some(label) = hint
                && status.width() + label.width() + 5 <= usize::from(self.area.width)
            {
                let width = label.width() as u16;
                let x = self.area.width - 1 - width;
                self.put(x, self.area.height - 1, width, label, p.text.bold());
            }
            self.put(1, self.area.height - 1, self.area.width - 2, status, ink);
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
            if app.external_music() || app.related().is_empty() {
                actions.push((Open, "open"));
            } else {
                let label = if app.queued_related().is_some() {
                    "show in queue"
                } else {
                    "queue"
                };
                actions.extend([(Open, "play"), (Append, label)]);
            }
            actions.extend([(Filter, "filter"), (Cancel, "back")]);
        }
        Pane::Lyrics => {
            let timed = app.sheet().is_some_and(|s| s.timed());
            if app.music_page().is_some() {
                if app.seek_lyric_selection() {
                    actions.push((Open, "seek"));
                } else if app.offer_online_lyrics() {
                    actions.push((Open, "online lyrics"));
                }
                actions.push((LocalLyrics, "load lyrics"));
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
    if app.focus == Pane::List && app.allowed(AddSelection) && app.playlist_playing().is_some() {
        let selected = (AddSelection, "add selected");
        if !app.view().marks.is_empty() && !app.config.keys.aliases(AddSelection).is_empty() {
            actions.insert(0, selected);
        } else {
            actions.push(selected);
        }
    }
    actions.retain(|(action, _)| show_playbar_hint(app, *action));
    actions
}
