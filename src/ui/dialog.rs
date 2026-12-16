use super::*;

impl Screen<'_> {
    fn playlist_source(&self) -> (String, String, Option<String>) {
        let a = self.app;
        let Some(picker) = a.playlist_picker() else {
            return ("Selection changed".into(), "Reopen the picker".into(), None);
        };
        let playing = picker.from_playback;
        let mut source = if playing {
            if a.playlist_playing().as_slice() == picker.tracks() {
                "Now playing"
            } else {
                "Was playing"
            }
        } else if a.focus != Pane::List {
            "Main list"
        } else {
            "Selected"
        }
        .to_owned();
        let detail = match picker.tracks() {
            &[id] => {
                if !playing && a.view().matching_only {
                    source = if a.width < 24 {
                        "1 matching".into()
                    } else {
                        self.selection_summary()
                    };
                }
                let title = a.title_of(Item::Track(id));
                let artist = a.artist_name(id);
                if artist.is_empty() {
                    title.into_owned()
                } else {
                    format!("{title} {} {artist}", self.glyph("-", "—"))
                }
            }
            _ => self.selection_summary(),
        };
        let mut switch = None;
        if picker.can_switch {
            let keys = &a.config.keys;
            let key = keys
                .aliases(Focus)
                .iter()
                .find(|key| {
                    crate::actions::Keys::editor_key(key) && keys.find_editor(key).is_none()
                })
                .map(|key| a.config.format_key(key))
                .unwrap_or_else(|| self.keycap(Focus));
            let other = if !playing {
                "Playing"
            } else if a.focus == Pane::List {
                "Selected"
            } else {
                "Main list"
            };
            let room = usize::from(a.width.min(64) - 4).saturating_sub(source.width() + 1);
            let label = format!("{key} {other}");
            switch = [label, key, other.to_owned()]
                .into_iter()
                .find(|s| !s.is_empty() && s.width() <= room);
        }
        (source, detail, switch)
    }

    pub(super) fn dialog(&mut self, layer: &Layer) {
        // Modal controls replace every hit target behind the dialog, including the divider.
        self.hits.clear();
        let a = self.app;
        let p = self.p;
        let keys = &a.config.keys;
        let mut lines = vec![];
        let mut bindings = vec![];
        let mut header = vec![];
        let mut selected = 0;
        let mut picker = None;
        let mut source_switch = None;
        let title;
        let name = match layer {
            Layer::Help(n) => {
                for group in a.help() {
                    let aliases = group
                        .iter()
                        .flat_map(|&action| keys.aliases(action))
                        .map(|k| a.config.format_key(k))
                        .collect::<Vec<_>>()
                        .join(", ");
                    bindings.push(aliases);
                    lines.push(a.help_label(group[0]).to_string());
                }
                selected = *n;
                let down = self.keycap(Down);
                title = if self.area.width < 52 {
                    format!("HELP   /   5{down} moves 5 rows")
                } else {
                    format!("HELP   /   In lists, 5{down} moves five rows")
                };
                &title[..]
            }
            Layer::ConfirmQuit(_) => {
                let (yes, no) = (self.keycap(Open), self.keycap(Cancel));
                header.push(if a.width < 40 {
                    format!("{yes} Yes  {no} No")
                } else {
                    format!("{yes} Quit     {no} Keep listening")
                });
                if a.titles_only() {
                    "QUIT?"
                } else {
                    "QUIT VIBES?"
                }
            }
            Layer::Playlists(n) | Layer::Edit(Editor::Destination, _, n) => {
                let query = if let Layer::Edit(_, text, _) = layer {
                    let tail = input_tail(text, a.width.min(64).saturating_sub(10));
                    header.push(format!("> {tail}_"));
                    text.as_str()
                } else {
                    ""
                };
                let (source, detail, switch) = self.playlist_source();
                header.insert(0, source);
                header.insert(1, detail);
                source_switch = switch;
                let ids = a.playlist_matches(query);
                if ids.is_empty() {
                    header.push("No matching playlists".into());
                }
                if let Some(page) = a.destination_page() {
                    picker = Some((page, ids));
                    if a.width >= 39 {
                        header.push(
                            if a.is_spotify() {
                                "Clears on exit. No Spotify changes."
                            } else {
                                "Clears on exit. No YouTube changes."
                            }
                            .into(),
                        );
                    }
                } else {
                    lines = ids
                        .into_iter()
                        .map(|id| PLAYLISTS[id as usize].into())
                        .collect();
                }
                selected = *n;
                let scope = a.destination_scope();
                title = if a.width >= 44 {
                    format!("ADD TO PLAYLIST   /   {scope}")
                } else if a.width >= 29 {
                    format!("ADD   /   {scope}")
                } else if a.music_page().is_some() || a.is_local() {
                    "ADD / COPY".into()
                } else {
                    "ADD / DEMO".into()
                };
                &title[..]
            }
            Layer::Edit(kind, text, _) => {
                let tail = input_tail(text, self.area.width.min(64).saturating_sub(10));
                header.push(format!("> {tail}_"));
                match kind {
                    _ if a.pane_edit_suspended(layer) => {
                        header.push("Widen to 30 cols".into());
                        "DRAFT"
                    }
                    Editor::PaneFilter | Editor::Filter => unreachable!("filters render inline"),
                    Editor::Destination => unreachable!("shared playlist picker"),
                    Editor::MusicSearch(_) if a.is_spotify() => "SEARCH   /   Spotify",
                    Editor::MusicSearch(_) => "SEARCH   /   YouTube Music",
                    Editor::LyricFile(_) => "LYRICS   /   local .lrc or .txt path",
                    Editor::Comment(_) if a.public_comments() => {
                        title = format!("PUBLIC COMMENT   /   {} cancel", self.keycap(Cancel));
                        &title[..]
                    }
                    Editor::Comment(_) => "COMMENT   /   session only",
                }
            }
            Layer::Themes(n) => {
                lines = Theme::ALL
                    .iter()
                    .map(|t| t.name(self.plain).to_owned())
                    .collect();
                selected = *n;
                title = format!(
                    "THEME   /   {} keep   {} revert",
                    self.keycap(Open),
                    self.keycap(Cancel)
                );
                &title[..]
            }
        };
        let show_logo = matches!(layer, Layer::Help(_)) && !self.plain;
        let space = if a.expanded_playbar() {
            a.frame_bottom(self.area.height) + 2
        } else {
            self.area.height - 3
        };
        let margin = if show_logo && space >= 24 { 4 } else { 2 };
        let body = (space - margin).max(7);
        let count = picker.as_ref().map_or(lines.len(), |(_, ids)| ids.len());
        let h = (count + header.len() + 4).min(body as usize) as u16;
        let logo = if show_logo {
            logo::Mark::fit(a.width, h, &bindings, &lines)
        } else {
            None
        };
        let controls = logo
            .as_ref()
            .map_or(self.area.width.min(64), |m| (a.width - 2 - m.width).min(64));
        let w = controls + logo.as_ref().map_or(0, |m| m.width);
        let x = (self.area.width - w) / 2;
        // Keep short confirmations centered without covering the timeline.
        let y = ((self.area.height - 3 - h) / 2).min(space - h);
        let heading = format!(" {name} ");
        let title_width = 2 + heading.width().min(usize::from(w - 9)) as u16;
        let close = x + w - 6;
        let start = x + title_width;
        self.dialog_surface(
            Rect::new(x, y, w, h),
            self.rect(start, y, close - start, 1),
            logo.as_ref().map(|_| controls - 1),
        );
        if a.config.ui.mouse {
            self.hits.add(self.rect(x, y, w, h), Target::Scroll);
        }

        self.put(x + 2, y, w - 9, heading, p.label);
        self.put(close, y, 5, self.glyph(" [x] ", " [×] "), p.soft);
        self.hit(close + 1, y, 3, Target::Close);
        if let Some(mark) = logo {
            self.help_logo(mark, x + controls - 1, y, h);
        }
        let w = controls;
        // An empty destination list can give its first row to the no-match message.
        let reserved = if count == 0 { 3 } else { 4 };
        let visible_header = header.len().min(h.saturating_sub(reserved) as usize);
        for (i, text) in header.iter().take(visible_header).enumerate() {
            let style = match (layer, i) {
                (Layer::Playlists(_) | Layer::Edit(Editor::Destination, ..), 0) => p.marked,
                (Layer::Playlists(_) | Layer::Edit(Editor::Destination, ..), 1) => p.text.bold(),
                _ => p.text,
            };
            self.clipped(x + 2, y + 2 + i as u16, w - 4, text, style);
        }
        if let Some(label) = source_switch {
            let at = x + w - 2 - label.width() as u16;
            self.put(at, y + 2, label.width() as u16, &label, p.focus);
            self.hit(at, y + 2, label.width() as u16, Target::SwitchSource);
        }
        if matches!(layer, Layer::ConfirmQuit(_)) {
            let yes = self.keycap(Open).width() as u16 + if a.width < 40 { 4 } else { 5 };
            let gap = if a.width < 40 { 2 } else { 5 };
            self.hit(x + 2, y + 2, yes.min(w - 4), Target::Choice(0));
            let no = (w - 4).saturating_sub(yes + gap);
            if no > 0 {
                let width = self.keycap(Cancel).width() as u16 + if a.width < 40 { 3 } else { 15 };
                self.hit(x + 2 + yes + gap, y + 2, no.min(width), Target::Close);
            }
        }
        let first = y + 2 + visible_header as u16;
        let rows = (y + h - first - 1) as usize;
        let offset = if picker.is_some() {
            selected
                .saturating_sub(rows / 2)
                .min(count.saturating_sub(rows))
        } else {
            (selected + 1).saturating_sub(rows)
        };
        for i in offset..(offset + rows).min(count) {
            let text = if let Some((page, ids)) = &picker {
                let Some(row) = page.row(Item::Playlist(ids[i])) else {
                    continue;
                };
                row.title.as_str()
            } else {
                lines[i].as_str()
            };
            let row = first + (i - offset) as u16;
            let style = if i == selected {
                self.fill(x + 1, row, w - 2, 1, p.select);
                self.put(x + 1, row, 1, self.cursor(), p.select);
                p.select
            } else {
                p.text
            };
            let mut start = x + 3;
            if let Some(keys) = bindings.get(i) {
                // Let long aliases use spare room while keeping the action legible.
                let available = (w as usize).saturating_sub(5 + text.width());
                let key_width = (w as usize / 3)
                    .min(21)
                    .max(keys.width() + 1)
                    .min(available.max(1)) as u16;
                self.put(
                    start,
                    row,
                    key_width - 1,
                    keys,
                    if i == selected { style } else { p.soft },
                );
                start += key_width;
            }
            let width = x + w - 2 - start;
            if !matches!(layer, Layer::Help(_)) {
                self.hit(start, row, width, Target::Choice(i));
            }
            self.put(start, row, width, text, style);
        }
        if picker.is_some() {
            self.scrollbar(x + w - 2, first, rows, offset, count, None);
        }
    }
}
