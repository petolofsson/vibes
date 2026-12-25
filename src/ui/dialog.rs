use super::*;
use crate::app::panel::{Choice, Setting};
use search::SearchField;

enum Header<'a> {
    Text(String),
    Search(SearchField, &'a str),
}

impl Screen<'_> {
    fn panel_row(&self, label: &str, choice: Choice) -> String {
        let Choice::Adjust(setting) = choice else {
            return label.into();
        };
        let value = self.app.setting_value(setting);
        let width = usize::from(self.area.width.min(64) - 5);
        // Keep labels stable as values change. The longest toggle row needs 34 cells.
        if width >= 34 && label.width() + 7 + value.width() <= width {
            return format!("{label}   /   {value}");
        }
        let short = match setting {
            Setting::Theme => "Theme",
            Setting::Timer => "Sleep",
            Setting::Speed => "Speed",
            Setting::Normalize => "Normalize",
            Setting::Quality => "Quality",
            Setting::Record | Setting::RecordHistory => "History",
            Setting::SaveQueue => "Save queue",
        };
        let value = match value.as_str() {
            "Data saver" if width < 20 => "Saver",
            "Unavailable" => "N/A",
            value => value.strip_prefix("Vibes ").unwrap_or(value),
        };
        if short.width() + 3 + value.width() <= width {
            format!("{short} / {value}")
        } else {
            format!("{short} {value}")
        }
    }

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
        let mut lines = vec![];
        let mut header = vec![];
        let mut selected = 0;
        let mut needs_choice = false;
        let mut picker = None;
        let mut source_switch = None;
        let title;
        let name = match layer {
            Layer::Help(state) => return self.help(state),
            Layer::ConfirmQuit(_) => {
                let (yes, no) = (self.keycap(Open), self.keycap(Cancel));
                header.push(Header::Text(if a.width < 40 {
                    format!("{yes} Yes  {no} No")
                } else {
                    format!("{yes} Quit     {no} Keep listening")
                }));
                if a.titles_only() {
                    "QUIT?"
                } else {
                    "QUIT VIBES?"
                }
            }
            Layer::Playlists(n) | Layer::Edit(Editor::Destination, _, n) => {
                needs_choice = a.needs_choice(layer);
                let (source, detail, switch) = self.playlist_source();
                header.extend([Header::Text(source), Header::Text(detail)]);
                source_switch = switch;
                let ids = if let Layer::Edit(_, text, _) = layer {
                    let ids = a.playlist_matches(text);
                    header.push(Header::Search(SearchField::Playlist(ids.len()), text));
                    ids
                } else {
                    a.playlist_matches("")
                };
                if ids.is_empty() {
                    header.push(Header::Text("No matching playlists".into()));
                }
                if let Some(page) = a.destination_page() {
                    picker = Some((page, ids));
                    if a.width >= 39 {
                        header.push(Header::Text(
                            if a.is_spotify() {
                                "Clears on exit. No Spotify changes."
                            } else {
                                "Confirm to save on YouTube."
                            }
                            .into(),
                        ));
                    }
                } else {
                    lines = ids
                        .into_iter()
                        .map(|id| {
                            a.library
                                .as_ref()
                                .and_then(|lib| lib.lists.get(&id))
                                .map_or_else(|| PLAYLISTS[id as usize].into(), |p| p.name.clone())
                        })
                        .collect();
                }
                selected = *n;
                let scope = a.destination_scope();
                title = if needs_choice {
                    match a.width {
                        39.. => "List changed. Choose again".into(),
                        23.. => "Choose again".into(),
                        _ => "Pick again".into(),
                    }
                } else if a.width >= 44 {
                    format!("ADD TO PLAYLIST   /   {scope}")
                } else if a.width >= 29 {
                    format!("ADD   /   {scope}")
                } else if a.library.is_some() {
                    "ADD / LOCAL".into()
                } else if a.music_page().is_some() && !a.is_spotify() {
                    "ADD / YTM".into()
                } else if a.music_page().is_some() || a.is_local() {
                    "ADD / COPY".into()
                } else {
                    "ADD / DEMO".into()
                };
                &title[..]
            }
            Layer::Edit(kind, text, _) => {
                header.push(match kind {
                    Editor::MusicSearch => Header::Search(SearchField::Catalog, text),
                    Editor::PaneFilter => Header::Search(SearchField::Filter(None), text),
                    _ => {
                        let tail = input_tail(text, self.area.width.min(64).saturating_sub(10));
                        Header::Text(format!("> {tail}_"))
                    }
                });
                match kind {
                    _ if a.pane_edit_suspended(layer) => {
                        header.push(Header::Text("Widen to 30 cols".into()));
                        "DRAFT"
                    }
                    Editor::PaneFilter | Editor::Filter => unreachable!("filters render inline"),
                    Editor::PlaylistName(Some(_)) => "RENAME PLAYLIST",
                    Editor::PlaylistName(None) => "NEW LOCAL PLAYLIST",
                    Editor::Destination => unreachable!("shared playlist picker"),
                    Editor::MusicSearch if a.is_spotify() => "SEARCH   /   Spotify",
                    Editor::MusicSearch => "SEARCH   /   YouTube Music",
                    Editor::LyricFile(_) => "LYRICS   /   local .lrc or .txt path",
                    Editor::Comment(_) if a.public_comments() => {
                        title = format!("PUBLIC COMMENT   /   {} cancel", self.keycap(Cancel));
                        &title[..]
                    }
                    Editor::Comment(_) => "COMMENT   /   session only",
                }
            }
            Layer::Panel(panel, n) => {
                lines = panel
                    .rows
                    .iter()
                    .map(|(text, choice)| self.panel_row(text, *choice))
                    .collect();
                selected = *n;
                &panel.title
            }
            Layer::Themes(n) => {
                lines = Theme::choices()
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
        let space = if a.expanded_playbar() {
            a.frame_bottom(self.area.height) + 2
        } else {
            self.area.height - 3
        };
        let body = (space - 2).max(7);
        let count = picker.as_ref().map_or(lines.len(), |(_, ids)| ids.len());
        // Keep at least one result below the field in short pickers.
        let framed = header
            .iter()
            .any(|entry| matches!(entry, Header::Search(..)))
            && body as usize >= header.len() + 6;
        let extra = 2 * u16::from(framed);
        let h = (count + header.len() + 4 + usize::from(extra)).min(body as usize) as u16;
        let w = self.area.width.min(64);
        let x = (self.area.width - w) / 2;
        // Keep short confirmations centered without covering the timeline.
        let y = ((self.area.height - 3 - h) / 2).min(space - h);
        let heading = format!(" {name} ");
        let title_width = 2 + heading.width().min(usize::from(w - 9)) as u16;
        let close = x + w - 6;
        let start = x + title_width;
        self.dialog_surface(Rect::new(x, y, w, h), self.rect(start, y, close - start, 1));
        if a.config.ui.mouse {
            self.hits.add(self.rect(x, y, w, h), Target::Scroll);
        }

        self.put(
            x + 2,
            y,
            w - 9,
            heading,
            if needs_choice { p.warning } else { p.label },
        );
        self.put(close, y, 5, self.glyph(" [x] ", " [×] "), p.soft);
        self.hit(close + 1, y, 3, Target::Close);
        // An empty destination list can give its first row to the no-match message.
        let reserved = if count == 0 { 3 } else { 4 };
        let visible_header = header.len().min(h.saturating_sub(reserved) as usize);
        let mut first = y + 2;
        for (i, entry) in header.iter().take(visible_header).enumerate() {
            let mut b = Rect::new(x + 2, first, w - 4, 1);
            first += 1;
            let text = match entry {
                Header::Search(kind, query) => {
                    b.height += extra;
                    first += extra;
                    self.search_field(b, *kind, query, false);
                    continue;
                }
                Header::Text(text) => text,
            };
            let style = match (layer, i) {
                (Layer::Playlists(_) | Layer::Edit(Editor::Destination, ..), 0) => p.marked,
                (Layer::Playlists(_) | Layer::Edit(Editor::Destination, ..), 1) => p.text.bold(),
                _ => p.text,
            };
            self.clipped(b.x, b.y, b.width, text, style);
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
            let style = if i == selected && !needs_choice {
                self.fill(x + 1, row, w - 2, 1, p.select);
                self.put(x + 1, row, 1, self.cursor(), p.select);
                p.select
            } else {
                p.text
            };
            let start = x + 3;
            let width = w - 5;
            self.hit(start, row, width, Target::Choice(i));
            self.put(start, row, width, text, style);
        }
        if picker.is_some() || matches!(layer, Layer::Panel(..)) {
            self.scrollbar(x + w - 2, first, rows, offset, count, None);
        }
    }
}
