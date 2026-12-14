use super::*;

impl Screen<'_> {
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
        let mut pane = None;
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
                header.push(format!(
                    "{} Quit     {} Keep listening",
                    self.keycap(Open),
                    self.keycap(Cancel)
                ));
                "QUIT VIBES?"
            }
            Layer::Edit(kind, text, n) => {
                let mut room = usize::from(self.area.width.min(64).saturating_sub(10));
                let mut start = text.len();
                for (offset, cluster) in text.grapheme_indices(true).rev() {
                    let Some(left) = room.checked_sub(cluster.width()) else {
                        break;
                    };
                    start = offset;
                    room = left;
                }
                let tail = &text[start..];
                header.push(format!("> {tail}_"));
                match kind {
                    Editor::PaneFilter => {
                        let matches = a.pane_matches(text);
                        let empty = matches.len() == 0;
                        pane = Some(matches);
                        if empty {
                            header.push("No matches".into());
                        }
                        selected = *n;
                        "FILTER   /   selected pane"
                    }
                    Editor::Filter if a.music_page().is_some_and(|p| p.mix.is_some()) => {
                        "FILTER   /   titles and artists"
                    }
                    Editor::Filter if a.music_page().is_some() => {
                        "FILTER   /   titles and channels"
                    }
                    Editor::Filter => "FILTER   /   loaded rows",
                    Editor::Destination => {
                        let ids = a.playlist_matches(text);
                        if ids.is_empty() {
                            header.push("No matching playlists".into());
                        }
                        if let Some(page) = a.destination_page() {
                            picker = Some((page, ids));
                        } else {
                            lines = ids
                                .into_iter()
                                .map(|id| PLAYLISTS[id as usize].into())
                                .collect();
                        }
                        selected = *n;
                        title = format!("ADD TO PLAYLIST   /   {}", a.destination_scope());
                        &title[..]
                    }
                    Editor::MusicSearch => "SEARCH   /   YouTube Music",
                    Editor::LyricFile(_) => "LYRICS   /   local .lrc or .txt path",
                    Editor::Comment(_) if a.public_comments() => {
                        title = format!("PUBLIC COMMENT   /   {} cancel", self.keycap(Cancel));
                        &title[..]
                    }
                    Editor::Comment(_) => "COMMENT   /   session only",
                }
            }
            Layer::Playlists(n) => {
                let count = a.view().marked_count();
                header.push(format!(
                    "{count} selected   /   {}   /   {} filter",
                    a.destination_scope(),
                    self.keycap(Filter)
                ));
                if let Some(page) = a.destination_page() {
                    picker = Some((page, a.playlist_matches("")));
                } else {
                    lines = PLAYLISTS.iter().map(|title| title.to_string()).collect();
                }
                selected = *n;
                "ADD TO PLAYLIST"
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
            Layer::Preview(pr) => {
                let count = pr.tracks.len();
                let unit = if count == 1 { "track" } else { "tracks" };
                header.push(format!("{count} {unit}   {} hidden", pr.hidden));
                for t in pr.tracks.iter().take(2) {
                    header.push(a.title_of(Item::Track(*t)).into_owned())
                }
                if count > 2 {
                    header.push(format!("and {} more", count - 2))
                }
                lines.push("Cancel".into());
                let verb = if pr.next {
                    "play next"
                } else if pr.playlist.is_some() {
                    "add"
                } else {
                    "append"
                };
                if count == 1 {
                    lines.push(format!("Confirm - {verb} track"));
                } else {
                    lines.push(format!("Confirm - {verb} all {count}"));
                }
                if pr.hidden > 0 && pr.hidden < count {
                    lines.push(format!("Visible only - {verb} {}", count - pr.hidden))
                }
                selected = pr.choice;
                if let Some(id) = pr.playlist {
                    title = format!(
                        "ADD TO {}   /   {}",
                        a.destination_name(id),
                        a.destination_scope()
                    );
                    &title[..]
                } else {
                    if pr.next {
                        "PLAY NEXT"
                    } else {
                        "APPEND TO QUEUE"
                    }
                }
            }
        };
        if a.destination_page().is_some()
            && (picker.is_some() || matches!(layer, Layer::Preview(pr) if pr.playlist.is_some()))
        {
            header.push("Clears on exit. No YouTube changes.".into());
        }
        let show_logo = matches!(layer, Layer::Help(_)) && !self.plain;
        let space = if a.expanded_playbar() {
            a.frame_bottom(self.area.height) + 2
        } else {
            self.area.height - 3
        };
        let margin = if show_logo && space >= 24 { 4 } else { 2 };
        let body = (space - margin).max(7);
        let count = pane.as_ref().map_or_else(
            || picker.as_ref().map_or(lines.len(), |(_, ids)| ids.len()),
            |m| m.len(),
        );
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
        let visible_header = header.len().min(h.saturating_sub(4) as usize);
        for (i, text) in header.iter().take(visible_header).enumerate() {
            self.put(x + 2, y + 2 + i as u16, w - 4, text, p.text);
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
            let label;
            let text = if let Some(m) = &pane {
                label = m.label(i);
                label.as_ref()
            } else if let Some((page, ids)) = &picker {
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
