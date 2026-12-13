//! Provider groups and their current sections. The host owns remote keys.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Group(usize),
    Section(usize, usize),
    Reload(usize),
    Command(Action),
}

#[derive(Default, Debug)]
pub(super) struct Menu {
    groups: Vec<String>,
    expanded: Option<(usize, Vec<String>)>,
    rows: Vec<Entry>,
}

impl Menu {
    fn rebuild(&mut self) {
        self.rows.clear();
        // Search has no default shortcut. Keep it keyboard accessible.
        self.rows.push(Entry::Command(MusicSearch));
        for group in 0..self.groups.len() {
            self.rows.push(Entry::Group(group));
            if let Some((active, sections)) = &self.expanded
                && group == *active
            {
                self.rows
                    .extend((0..sections.len()).map(|i| Entry::Section(group, i)));
                self.rows.push(Entry::Reload(group));
            }
        }
        self.rows
            .extend([Recommendations, Radio, Discovery, RevokeAccess].map(Entry::Command));
    }
}

impl App {
    pub fn browse_request_current(&self, request: &MusicRequest) -> bool {
        match *request {
            MusicRequest::Sections { group, refresh } => {
                let row = if refresh {
                    Entry::Reload(group)
                } else {
                    Entry::Group(group)
                };
                self.focus == Pane::Browse && self.browse_entry(self.browse) == Some(row)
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

    pub(crate) fn browse_len(&self) -> usize {
        self.music
            .as_ref()
            .map_or_else(|| self.sidebar().len(), |m| m.menu.rows.len())
    }

    pub(crate) fn browse_entry(&self, index: usize) -> Option<Entry> {
        self.music.as_ref()?.menu.rows.get(index).copied()
    }

    pub(super) fn music_browse_title(&self, index: usize) -> String {
        let Some(music) = &self.music else {
            return String::new();
        };
        match self.browse_entry(index) {
            Some(Entry::Group(group)) => music.menu.groups[group].clone(),
            Some(Entry::Section(_, i)) => music
                .menu
                .expanded
                .as_ref()
                .and_then(|(_, labels)| labels.get(i))
                .cloned()
                .unwrap_or_default(),
            Some(Entry::Reload(_)) => "Refresh".into(),
            Some(Entry::Command(RevokeAccess)) => "Account".into(),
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
            Entry::Group(group) | Entry::Reload(group) => {
                self.music_request(MusicRequest::Sections {
                    group,
                    refresh: matches!(entry, Entry::Reload(_)),
                });
            }
            Entry::Section(group, index) => {
                self.music_request(MusicRequest::Shelf { group, index });
            }
            Entry::Command(action) => {
                self.focus = Pane::List;
                self.action(action);
            }
        }
    }
}
