//! Provider groups and their current sections. The host owns remote keys.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Group(usize),
    Section(usize, usize),
    Command(Action),
    Playlist(u16),
}

#[derive(Default, Debug)]
pub(super) struct Menu {
    groups: Vec<String>,
    expanded: Option<(usize, Vec<String>)>,
    rows: Vec<Entry>,
}

impl Menu {
    pub(super) fn spotify(&mut self) {
        self.rows = vec![
            Entry::Command(MusicSearch),
            Entry::Command(Playlists),
            Entry::Command(Queue),
        ];
    }

    fn rebuild(&mut self) {
        self.rows.clear();
        // Keep Search reachable even when its shortcut is disabled.
        self.rows
            .extend([MusicSearch, Playlists].map(Entry::Command));
        for group in 0..self.groups.len() {
            self.rows.push(Entry::Group(group));
            if let Some((active, sections)) = &self.expanded
                && group == *active
            {
                self.rows
                    .extend((0..sections.len()).map(|i| Entry::Section(group, i)));
            }
        }
        self.rows
            .extend([Recommendations, Radio, Discovery].map(Entry::Command));
    }
}

impl App {
    pub fn browse_request_current(&self, request: &MusicRequest) -> bool {
        match *request {
            MusicRequest::Sections { group } => {
                self.focus == Pane::Browse
                    && self.browse_entry(self.browse) == Some(Entry::Group(group))
            }
            MusicRequest::RefreshBrowse { page } | MusicRequest::RefreshPlaylist { page } => {
                self.music_page().and_then(|p| p.key) == Some(page)
            }
            MusicRequest::Folder { page, index } => {
                self.focus == Pane::List
                    && self.music_page().and_then(|p| p.key) == Some(page)
                    && self.view().selected() == Some(Item::Folder(index))
            }
            _ => true,
        }
    }

    pub fn set_browse_groups(&mut self, names: &[&str]) {
        if let Some(music) = &mut self.music {
            music.menu.groups = names.iter().map(|name| clean(name)).collect();
            music.menu.expanded = None;
            music.menu.rebuild();
            self.browse = 0;
        }
    }

    pub fn show_sections(&mut self, group: usize, titles: Vec<String>) {
        if let Some(music) = &mut self.music
            && group < music.menu.groups.len()
        {
            music.menu.expanded = Some((group, titles));
            music.menu.rebuild();
            self.pointer = mouse::Pointer::default();
            self.browse = music
                .menu
                .rows
                .iter()
                .position(|row| *row == Entry::Group(group))
                .unwrap_or_default();
        }
    }

    /// A refresh follows the open page even if the sidebar has since moved.
    pub fn refresh_sections(&mut self, group: usize, titles: Vec<String>, index: usize) {
        if self.expanded_group() == Some(group) && index < titles.len() {
            self.show_sections(group, titles);
            self.browse += 1 + index;
        }
    }

    pub(super) fn browse_entries(&self) -> &[Entry] {
        use Entry::{Command, Playlist};
        if let Some(music) = &self.music {
            &music.menu.rows
        } else if self.library.is_some() {
            &[
                Command(Home),
                Command(Recommendations),
                Command(Playlists),
                Command(Queue),
                Command(Radio),
                Command(Discovery),
            ]
        } else if self.is_local() {
            &[
                Command(Home),
                Command(Recommendations),
                Command(Playlists),
                Playlist(0),
                Playlist(1),
                Playlist(2),
                Command(Queue),
                Command(Radio),
                Command(Discovery),
            ]
        } else {
            &[
                Command(Home),
                Command(Library),
                Command(Playlists),
                Playlist(0),
                Playlist(1),
                Playlist(2),
                Command(Queue),
                Command(Recommendations),
                Command(Radio),
                Command(Discovery),
            ]
        }
    }

    pub(crate) fn browse_len(&self) -> usize {
        self.browse_entries().len()
    }

    pub(crate) fn browse_entry(&self, index: usize) -> Option<Entry> {
        self.browse_entries().get(index).copied()
    }

    pub(crate) fn browse_title(&self, index: usize) -> String {
        match self.browse_entry(index) {
            Some(Entry::Playlist(id)) => PLAYLISTS[usize::from(id)].into(),
            Some(Entry::Command(Queue)) => format!("Queue   {:>3}", self.player.queue().len()),
            Some(Entry::Command(Home)) if self.is_local() => "Local files".into(),
            Some(Entry::Group(group)) => self
                .music
                .as_ref()
                .map(|m| m.menu.groups[group].clone())
                .unwrap_or_default(),
            Some(Entry::Section(_, i)) => self
                .music
                .as_ref()
                .and_then(|m| m.menu.expanded.as_ref())
                .map(|(_, labels)| labels[i].clone())
                .unwrap_or_default(),
            Some(Entry::Command(action)) => self.label(action).into(),
            None => String::new(),
        }
    }

    pub(crate) fn expanded_group(&self) -> Option<usize> {
        self.music
            .as_ref()?
            .menu
            .expanded
            .as_ref()
            .map(|(group, _)| *group)
    }

    pub(super) fn open_browse_entry(&mut self) {
        let Some(entry) = self.browse_entry(self.browse) else {
            return;
        };
        match entry {
            Entry::Group(group) if self.expanded_group() == Some(group) => {
                self.set_music_loading(None);
                if let Some(music) = &mut self.music {
                    music.menu.expanded = None;
                    music.menu.rebuild();
                    self.browse = music
                        .menu
                        .rows
                        .iter()
                        .position(|row| *row == Entry::Group(group))
                        .unwrap_or_default();
                }
            }
            Entry::Group(group) => self.music_request(MusicRequest::Sections { group }),
            Entry::Section(group, index) => {
                self.music_request(MusicRequest::Shelf { group, index });
            }
            Entry::Playlist(id) => self.push(Route::Collection(Item::Playlist(id))),
            Entry::Command(MusicSearch) => self.open_music_search(SearchPlacement::Sidebar),
            Entry::Command(action) => {
                if self.music.is_some() {
                    self.focus = Pane::List;
                }
                self.action(action);
            }
        }
    }
}
