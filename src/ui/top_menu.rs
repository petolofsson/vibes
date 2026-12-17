use super::*;

impl Screen<'_> {
    pub(super) fn top_menu(&mut self, temporary_browse: bool) {
        let a = self.app;
        let p = self.p;
        self.put(1, 0, 5, "vibes", p.text.bold());
        let (source, ink) = if a.player.status == Status::Demo {
            if self.area.width < 64 {
                ("DEMO", p.soft)
            } else {
                ("OFFLINE DEMO", p.soft)
            }
        } else if a.is_spotify() {
            ("SPOTIFY", p.pause.bold())
        } else if a.music_page().is_some() {
            ("YOUTUBE", p.pause.bold())
        } else if a.is_local() {
            if a.player.silent {
                ("MPV SILENT", p.soft)
            } else {
                ("LOCAL MPV", p.soft)
            }
        } else if a.player.silent {
            ("FIXTURE NULL", p.soft)
        } else {
            ("MPV FIXTURE", p.soft)
        };
        let right = self.area.width - source.len() as u16 - 1;
        self.put(right, 0, 12, source, ink);
        let mut stop = right - 2;
        let active_ink = if p.brand == p.text { p.focus } else { p.brand };
        let music = a.music_page().is_some();
        let links: &[_] = if music {
            &[
                (MusicSearch.label(), MusicSearch, false),
                ("Playlists", Playlists, false),
            ]
        } else {
            &[
                ("Info", Context, a.visible_context().is_some()),
                ("Browse", Browse, a.focus == Pane::Browse),
                ("Playlists", Playlists, false),
            ]
        };
        for &(label, action, active) in links {
            if !music && action == Playlists && a.at_playlists() {
                continue;
            }
            if !a.supported(action) || stop < label.len() as u16 + 9 {
                continue;
            }
            stop -= label.len() as u16;
            self.button(
                stop,
                0,
                label,
                action,
                if active { active_ink } else { p.text },
            );
            stop -= 2;
        }
        if stop >= 28 {
            stop -= 4;
            self.button(stop, 0, "Menu", Menu, p.focus);
            stop -= 2;
        }
        let mut x = 8;
        if temporary_browse && stop >= x + 7 {
            self.button(x, 0, self.glyph("< Back", "‹ Back"), Cancel, p.focus);
            x += 8;
        } else if let Some(parent) = a.nav.parents.last() {
            if stop >= x + 2 {
                self.put(x, 0, 2, self.glyph("< ", "‹ "), p.focus);
                self.hit(x, 0, 2, Target::ParentList);
                x += 2;
            }
            if a.width >= 80 {
                let crumb = format!("{} / ", parent.heading());
                let width = crumb.width() as u16;
                if width <= stop.saturating_sub(x) / 2 {
                    self.put(x, 0, width, crumb, p.soft);
                    x += width;
                }
            }
        }
        let available = stop.saturating_sub(x);
        let title = a.view().heading();
        if title.width() <= available as usize {
            self.put(x, 0, available, title, p.text.bold());
        }
    }
}
