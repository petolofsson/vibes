use super::*;

impl Screen<'_> {
    fn heading(&mut self, x: u16, label: &str) {
        let focused = self.app.focus == Pane::List;
        let text = if focused {
            format!(" {} {label} ", self.cursor())
        } else {
            format!(" {label} ")
        };
        self.put(
            x,
            self.app.frame_top(),
            14,
            text,
            if focused {
                self.p.label
            } else {
                self.p.soft.bold()
            },
        );
    }

    pub(super) fn main_view(&mut self, x: u16, w: u16) {
        let a = self.app;
        let v = a.view();
        let p = self.p;
        let top = a.frame_top() + 1;
        let row = a.list_row();
        let pad = if self.area.width >= 75 { 2 } else { 1 };
        let left = x + pad;
        let end = x + w - pad;
        let folders = a
            .music_page()
            .is_some_and(|page| page.mix == Some(Browse) && !page.positions.is_empty());
        let title = match &v.route {
            Route::Music(_) if folders => "BROWSE",
            Route::Collection(Item::Album(_) | Item::Playlist(_)) => "TRACKS",
            Route::Collection(_) => "ALBUMS",
            Route::Search(_) => "RESULTS",
            Route::Library => "LIBRARY",
            Route::Home => "HOME",
            Route::Music(page) if page.songs() => "TRACKS",
            Route::Music(_) | Route::Playlists => "PLAYLISTS",
            Route::Local(_) => "LOCAL FILES",
            Route::Shelf(_, _) => "PLAYLISTS",
            Route::Mix {
                station, discovery, ..
            } => {
                if *station {
                    "RADIO"
                } else if *discovery {
                    "DISCOVERY"
                } else {
                    "TOP PICKS"
                }
            }
        };
        self.heading(left - 1, title);
        let music = a.music_page();
        let playlists = music.is_some_and(|page| !page.songs());
        if music.is_some_and(|page| page.key.is_none()) {
            self.put(
                left,
                top,
                end - left,
                if a.public_comments() {
                    "Signed in   /   Public comments"
                } else {
                    "Signed in   /   Read-only access"
                },
                p.soft,
            );
            self.line(left, row, end - left);
            self.hit(left, row + 1, end - left, Target::Row(Pane::List, 0));
            let selected = a.focus == Pane::List;
            if selected {
                self.fill(left, row + 1, end - left, 1, p.bar);
                self.row_cursor(left, row + 1);
            }
            self.put(
                left + 3,
                row + 1,
                (end - left).saturating_sub(3),
                format!("Load playlists   {}", self.keycap(Open)),
                if selected { p.select } else { p.text },
            );
            if self.area.height >= 15 {
                let key = self.keycap(MusicSearch);
                let search = MusicSearch.label();
                let label = if key.is_empty() {
                    search.to_owned()
                } else {
                    format!("{key} {search}")
                };
                self.put(left, row + 2, end - left, &label, p.focus);
                self.hit(
                    left,
                    row + 2,
                    (label.width() as u16).min(end - left),
                    Target::Button(MusicSearch),
                );
                self.put(
                    left,
                    row + 3,
                    end - left,
                    "Your YouTube Music library may differ.",
                    p.soft,
                );
                self.put(
                    left,
                    row + 4,
                    end - left,
                    format!("{} Close session   Browse / Account", self.keycap(Quit)),
                    p.soft,
                );
            }
            return;
        }
        let count = v.rows.len() - usize::from(v.rows.last() == Some(&Item::More));
        let position = (v.cursor + 1).min(count);
        self.put(
            left + title.len() as u16 + 4,
            a.frame_top(),
            15,
            format!(" {position:02} / {count:02} "),
            p.soft,
        );
        let status = if v.range.is_some() {
            "Range".into()
        } else if !v.marks.is_empty() {
            let hidden = v.hidden();
            if hidden > 0 {
                format!("{} marked  {} hidden", v.marks.len(), hidden)
            } else {
                format!("{} {} marked", self.glyph("x", "×"), v.marks.len())
            }
        } else if let Some(status) = a.music_tail() {
            status.into()
        } else if v.sorted {
            "Title A-Z".into()
        } else {
            String::new()
        };
        if !status.is_empty() {
            let sw = status.width() as u16 + 2;
            let sx = end.saturating_sub(sw).max(left + 24);
            self.put(
                sx,
                a.frame_top(),
                end.saturating_sub(sx),
                format!(" {status} "),
                p.marked,
            );
        }
        let subtitle = match &v.route {
            Route::Collection(item @ Item::Album(_)) => format!(
                "{}  /  {}  /  {} tracks",
                item.title(),
                item.subtitle(),
                v.total
            ),
            Route::Search(q) => format!("/{q}   {} of {} loaded", v.loaded, v.total),
            Route::Local(_) => format!(
                "{} audio files   /   {} play next",
                v.total,
                self.keycap(PlayNext)
            ),
            Route::Mix { seed, station, .. } => {
                let name = v.title_of(Item::Track(*seed));
                if *station {
                    format!("{} queue mix  /  {name}", self.keycap(PlayNext))
                } else {
                    format!("{}  /  {name}", v.route.title())
                }
            }
            Route::Home => "Featured albums, artists and playlists".into(),
            Route::Library => "Saved music and artists".into(),
            _ => v.route.title(),
        };
        let line = if v.filter.is_empty() {
            subtitle
        } else {
            format!("{} {}   |   {subtitle}", self.keycap(Filter), v.filter)
        };
        let mut limit = end;
        if a.supported(Refresh) {
            let refresh = self.glyph("[Refresh]", " ↻ ");
            limit -= refresh.width() as u16;
            self.button(limit, top, refresh, Refresh, p.focus);
            limit -= 1;
        }
        let add = if music.is_some() {
            "[+ Playlist copy]"
        } else {
            "[+ Playlist]"
        };
        if a.allowed(AddToPlaylist) && limit.saturating_sub(left) > add.len() as u16 {
            limit -= add.len() as u16;
            self.button(
                limit,
                top,
                add,
                AddToPlaylist,
                if p.select.bg.is_some() {
                    p.marked
                } else {
                    p.focus
                },
            );
            limit -= 1;
        }
        self.clipped(
            left,
            top,
            limit - left,
            &line,
            if music.is_some() {
                p.text.bold()
            } else {
                p.soft
            },
        );
        if self.area.height >= 20 {
            self.line(left, top + 1, end - left);
        }
        let narrow = playlists || a.is_local() || w < 53 || self.area.height < 20;
        let artist = x + (u32::from(w) * 55 / 100) as u16;
        // Keep a cell of space between the last timestamp and the scrollbar.
        let time = end - 5 - u16::from(music.is_some() && w >= 53);
        let digits = if count >= 10_000 {
            5
        } else if count >= 1000 {
            4
        } else {
            3
        };
        let title_x = left + 4 + digits;
        let title_w = if narrow {
            time - title_x - 1
        } else {
            artist - title_x - 1
        };
        if a.wide() {
            self.put(left + 1 + digits, row - 1, 1, "#", p.soft.bold());
            self.put(title_x, row - 1, title_w, "TITLE", p.soft.bold());
            if !narrow {
                self.put(
                    artist,
                    row - 1,
                    12,
                    if folders {
                        "TYPE"
                    } else if music.is_some_and(|p| p.mix.is_none()) {
                        "CHANNEL"
                    } else {
                        "ARTIST"
                    },
                    p.soft.bold(),
                );
            }
            if music.is_none() || (!playlists && a.player.duration() > 0) {
                self.put(time, row - 1, 5, " TIME", p.soft.bold());
            }
        }
        if v.rows.is_empty() {
            self.put(
                left,
                row,
                end - left,
                if music.is_some() && v.filter.is_empty() {
                    if playlists {
                        "No owned playlists".into()
                    } else {
                        "No entries in this playlist".into()
                    }
                } else {
                    format!("No matches. {} Edit filter", self.keycap(Filter))
                },
                p.soft,
            );
        }
        for (i, &item) in v.rows.iter().enumerate().skip(v.top).take(a.page()) {
            let y = row + (i - v.top) as u16;
            let start = if music.is_some() { x } else { left + 2 };
            self.hit(start, y, end - start, Target::Row(Pane::List, i));
            let selected = i == v.cursor && a.focus == Pane::List;
            let playing =
                !a.player.queue().is_empty() && item == Item::Track(a.player.playing().track.get());
            let entry = music.and_then(|page| page.row(item));
            let unavailable = entry.is_some_and(|r| !r.available);
            let marked = matches!(item,Item::Track(t) if v.marks.contains(&t));
            let (primary, secondary) = if selected {
                self.fill(left - 1, y, end - left + 1, 1, p.bar);
                self.row_cursor(left - 1, y);
                (
                    p.select,
                    if p.select.bg.is_some() {
                        p.text
                    } else {
                        p.select
                    },
                )
            } else if playing {
                (p.play.bold(), p.soft)
            } else {
                (p.text, p.soft)
            };
            if playing {
                self.playback_marker(left, y);
            } else if unavailable {
                self.put(left, y, 1, "!", p.marked);
            }
            if marked {
                self.put(
                    left + 1,
                    y,
                    1,
                    self.glyph("x", "×"),
                    if selected { primary } else { p.marked },
                )
            }
            let number = if i < 99 {
                format!(" {:02}", i + 1)
            } else {
                (i + 1).to_string()
            };
            self.put(left + 2, y, digits, number, secondary);
            let title = v.title_of(item);
            self.clipped(title_x, y, title_w, &title, primary);
            if !narrow {
                let subtitle = if music.is_some() {
                    entry
                        .and_then(|row| row.channel.as_deref())
                        .unwrap_or("-")
                        .into()
                } else if item == Item::More {
                    format!("{} to load", self.keycap(Open)).into()
                } else {
                    item.subtitle()
                };
                self.clipped(artist, y, time - artist - 1, &subtitle, secondary)
            }
            let last: std::borrow::Cow<'_, str> = match item {
                _ if unavailable => "N/A".into(),
                Item::Playlist(_) if playlists => "".into(),
                Item::Track(_) if a.is_local() || music.is_some() => {
                    if playing && a.player.duration() > 0 {
                        clock(a.player.duration()).into()
                    } else {
                        "".into()
                    }
                }
                Item::Track(id) => clock(crate::provider::track(id).1).into(),
                Item::Folder(_) => self.glyph("    >", "    ›").into(),
                Item::Album(_) => "Album".into(),
                Item::Artist(_) => "     ".into(),
                Item::Playlist(_) => "Mix".into(),
                Item::More => {
                    let key = self.keycap(Open);
                    if key.width() <= 5 {
                        key.into()
                    } else {
                        "".into()
                    }
                }
            };
            let time_style = if unavailable { p.marked } else { secondary };
            if last.chars().count() >= 5 {
                self.put(time, y, 5, last, time_style);
            } else {
                self.put(time, y, 5, format!("{last:>5}"), time_style);
            }
        }
        if music.is_some() {
            self.scrollbar(end, row, a.page(), v.top, count, Some(Pane::List));
        }
    }
}
