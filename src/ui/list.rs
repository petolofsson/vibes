use super::*;
use crate::navigation::SearchTab;

impl Screen<'_> {
    fn heading(&mut self, x: u16, width: u16, label: &str, focused: bool) {
        let text = if focused {
            format!(" {} {label} ", self.cursor())
        } else {
            format!(" {label} ")
        };
        self.put(
            x,
            self.app.frame_top(),
            width.min(14),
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
        let v = a.list_view();
        let p = self.p;
        let top = a.frame_top() + 1;
        let row = a.list_row();
        let pad = if self.area.width >= 75 { 2 } else { 1 };
        let left = x + pad;
        let end = x + w - pad;
        let search = v.is_music_search();
        let overview = search && v.search_tab == SearchTab::All;
        let folders = a
            .music_page()
            .is_some_and(|page| page.mix == Some(Browse) && !page.positions.is_empty());
        let title = match &v.route {
            Route::Music(_) if search => "SEARCH",
            Route::Music(_) if folders => "BROWSE",
            Route::Collection(Item::Album(_) | Item::Playlist(_)) => "TRACKS",
            Route::Collection(_) => "ALBUMS",
            Route::Search(_) => "RESULTS",
            Route::Library => "LIBRARY",
            Route::Home => "HOME",
            Route::Music(page) if page.songs() => "TRACKS",
            Route::Music(_) | Route::Playlists => "PLAYLISTS",
            Route::Local(_) => "LOCAL FILES",
            Route::Shelf(_, None) if a.library.is_some() => "LOCAL LIBRARY",
            Route::Shelf(_, Some(_)) if a.library.is_some() => "TRACKS",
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
        let focused = a.focus == Pane::List;
        if !search || top < row {
            self.heading(left - 1, w, title, focused);
        }
        let music = a.music_page();
        let playlists = music.is_some_and(|page| !page.songs())
            || (a.library.is_some() && matches!(v.route, Route::Shelf(_, None)));
        if music.is_some_and(|page| page.key.is_none()) {
            if a.page() < 5 {
                self.hit(left, row, end - left, Target::Row(Pane::List, 0));
                if focused {
                    self.row_cursor(left, row);
                }
                self.put(left + 3, row, end - left - 3, "Load playlists", p.focus);
                return;
            }
            self.put(
                left,
                top,
                end - left,
                if a.is_spotify() {
                    "Signed in   /   Spotify"
                } else if a.public_comments() {
                    "Signed in   /   Public comments"
                } else {
                    "Signed in   /   Read-only access"
                },
                p.soft,
            );
            self.line(left, row, end - left);
            self.hit(left, row + 1, end - left, Target::Row(Pane::List, 0));
            if focused {
                self.fill(left, row + 1, end - left, 1, p.bar);
                self.row_cursor(left, row + 1);
            }
            self.put(
                left + 3,
                row + 1,
                (end - left).saturating_sub(3),
                format!("Load playlists   {}", self.keycap(Open)),
                if focused { p.select } else { p.text },
            );
            if self.area.height >= 15 {
                let height = if a.page() >= 7 { 3 } else { 1 };
                let prompt = Rect::new(left, row + 2, end - left, height);
                self.search_prompt(prompt, false);
                self.hit_area(prompt, Target::Button(MusicSearch));
                self.put(
                    left,
                    prompt.bottom(),
                    end - left,
                    if a.is_spotify() {
                        "Keep the browser tab open for audio."
                    } else {
                        "Your YouTube Music library may differ."
                    },
                    p.soft,
                );
                self.put(
                    left,
                    prompt.bottom() + 1,
                    end - left,
                    format!("{} Close session", self.keycap(Quit)),
                    p.soft,
                );
            }
            return;
        }
        let count = v.rows.len() - usize::from(v.rows.last() == Some(&Item::More));
        let position = (v.cursor + 1).min(count);
        let counter = format!(" {position:02} / {count:02} ");
        let counter_x = left + title.len() as u16 + 4;
        if (!search || top < row) && (a.width >= 40 || counter_x + counter.len() as u16 <= end) {
            self.put(
                counter_x,
                a.frame_top(),
                15.min(end.saturating_sub(counter_x)),
                counter,
                p.soft,
            );
        }
        let status = if v.range.is_some() {
            "Range".into()
        } else if !v.marks.is_empty() {
            let hidden = v.hidden();
            if hidden > 0 {
                self.selection_summary()
            } else {
                format!("{} {} marked", self.glyph("x", "×"), v.marks.len())
            }
        } else if let Some(status) = a.music_tail() {
            status.into()
        } else if v.sorted {
            match v.sort_by {
                crate::navigation::SortBy::Title => "Title A-Z",
                crate::navigation::SortBy::Artist => "Artist A-Z",
                crate::navigation::SortBy::Album => "Album A-Z",
                crate::navigation::SortBy::Duration => "Shortest first",
            }
            .into()
        } else {
            String::new()
        };
        if !status.is_empty() && (!search || top < row) {
            let sw = status.width() as u16 + 2;
            let sx = end.saturating_sub(sw).max(left + title.len() as u16 + 13);
            self.put(
                sx,
                a.frame_top(),
                end.saturating_sub(sx),
                format!(" {status} "),
                p.marked,
            );
        }
        if top == row && a.supported(Refresh) && w >= 21 {
            let refresh = self.glyph("[Refresh]", " ↻ ");
            self.button(
                end - refresh.width() as u16,
                a.frame_top(),
                refresh,
                Refresh,
                p.focus,
            );
        }
        if search {
            self.search_tabs(left, row - 1, end - left);
        }
        if top < row && (!search || row - top > 1) {
            let subtitle = match &v.route {
                Route::Collection(item @ Item::Album(_)) if w < 30 => item.title().into_owned(),
                Route::Collection(item @ Item::Album(_)) if a.width < 40 => {
                    format!("{}  /  {}", item.title(), item.subtitle())
                }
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
                        format!("{}  /  {name}", v.heading())
                    }
                }
                Route::Home => "Featured albums, artists and playlists".into(),
                Route::Library => "Saved music and artists".into(),
                _ => v.heading(),
            };
            let line = if v.filter.is_empty() {
                subtitle
            } else {
                format!("{} {}   |   {subtitle}", self.keycap(Filter), v.filter)
            };
            let mut limit = end;
            if a.supported(Refresh) && limit - left > 10 {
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
            if a.width >= 40
                && a.allowed(AddSelection)
                && limit.saturating_sub(left) > add.len() as u16
            {
                limit -= add.len() as u16;
                self.button(
                    limit,
                    top,
                    add,
                    AddSelection,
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
            if self.area.height >= 20 && (!search || a.wide()) {
                self.line(left, top + 1, end - left);
            }
        }
        let narrow = playlists
            || (a.is_local() && !v.tags.iter().any(|t| !t.artist.is_empty()))
            || w < 53
            || self.area.height < 20;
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
        let extra = u16::from(a.minimal());
        let titles_only = a.titles_only() || w < 21;
        // Use a separate line per section when the entire overview fits.
        // On shorter screens, keep one selectable result per terminal row.
        let sections = overview
            && v.rows.len()
                + (0..v.rows.len())
                    .filter(|&i| v.search_heading(i).is_some())
                    .count()
                <= a.page();
        let inline = overview && !sections;
        let title_x = if inline {
            left + if w >= 34 { 14 } else { 7 }
        } else if titles_only || overview {
            left + 3
        } else {
            left + 4 + digits + extra
        };
        let show_time = w >= 30;
        let title_w = if !show_time {
            end - title_x
        } else if narrow {
            time - title_x - 1
        } else {
            artist - title_x - 1
        };
        if a.wide() && !search {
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
            if show_time && (music.is_none() || (!playlists && a.player.duration() > 0)) {
                self.put(time, row - 1, 5, " TIME", p.soft.bold());
            }
        }
        if v.rows.is_empty() {
            self.put(
                left,
                row,
                end - left,
                if a.library.is_some() && v.filter.is_empty() {
                    match v.route {
                        Route::Shelf(_, Some(crate::library::RECENT | crate::library::TOP)) => {
                            "No plays yet. See Settings for history".into()
                        }
                        _ => "No songs here yet".into(),
                    }
                } else if music.is_some() && v.filter.is_empty() {
                    if playlists {
                        "No owned playlists".into()
                    } else if search {
                        "No search results".into()
                    } else {
                        "No entries in this playlist".into()
                    }
                } else {
                    format!("No matches. {} Edit filter", self.keycap(Filter))
                },
                p.soft,
            );
        }
        let mut offset = 0;
        for (i, &item) in v.rows.iter().enumerate().skip(v.top).take(a.page()) {
            let mut y = row + (i - v.top) as u16 + offset;
            let heading = v.search_heading(i);
            if sections && let Some(tab) = heading {
                self.search_section(left, y, end - left, tab);
                y += 1;
                offset += 1;
            }
            let start = if music.is_some() || titles_only {
                x
            } else {
                left + 2
            };
            self.hit(start, y, end - start, Target::Row(Pane::List, i));
            let selected = i == v.cursor && focused;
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
                    left + 1 + extra,
                    y,
                    1,
                    self.glyph("x", "×"),
                    if selected { primary } else { p.marked },
                )
            }
            if inline && let Some(tab) = heading {
                let label = match (tab, w >= 34) {
                    (SearchTab::All, true) => match music.map(|p| p.search_tab(item)) {
                        Some(SearchTab::Albums) => "Top album",
                        Some(SearchTab::Artists) => "Top artist",
                        Some(SearchTab::Playlists) => "Top list",
                        _ => "Top song",
                    },
                    (SearchTab::All, false) => "Top",
                    (t, true) => t.label(),
                    (SearchTab::Songs, _) => "Sng",
                    (SearchTab::Albums, _) => "Alb",
                    (SearchTab::Artists, _) => "Art",
                    (SearchTab::Playlists, _) => "PL",
                };
                self.put(
                    left + 3,
                    y,
                    label.len() as u16,
                    label,
                    if selected { primary } else { p.focus },
                );
                if tab != SearchTab::All {
                    self.hit(left + 3, y, label.len() as u16, Target::SearchTab(tab));
                }
            } else if !overview && !titles_only {
                let number = if i < 99 {
                    format!(" {:02}", i + 1)
                } else {
                    (i + 1).to_string()
                };
                self.put(left + 2 + extra, y, digits, number, secondary);
            }
            let title = v.title_of(item);
            self.clipped(title_x, y, title_w, &title, primary);
            if !narrow {
                let subtitle = if let Some(tag) = v.tag(item) {
                    tag.artist.as_str().into()
                } else if music.is_some() {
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
            if !show_time {
                continue;
            }
            let last: std::borrow::Cow<'_, str> = match item {
                _ if unavailable => "N/A".into(),
                Item::Playlist(_) if playlists => "".into(),
                Item::Track(_) if a.is_local() || music.is_some() => {
                    if playing && a.player.duration() > 0 {
                        clock(a.player.duration()).into()
                    } else if let Some(seconds) = v.tag(item).and_then(|t| t.duration) {
                        clock(seconds).into()
                    } else if search && let Some(seconds) = entry.and_then(|r| r.duration) {
                        clock(seconds).into()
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
