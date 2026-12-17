//! Shared pane layout and visibility, evaluated after each resize.
use super::{App, Editor, Layer, Pane, SearchPlacement, mouse};
use ratatui::layout::{Margin, Rect};

#[derive(Debug, Default, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Stage {
    #[default]
    Full,
    Reduced,
    Compact,
    Minimal,
}

#[derive(Debug, Default)]
pub(super) struct Layout {
    stage: Stage,
    suspended_focus: Option<Pane>,
    pub(super) browse: Option<u16>,
    pub(super) info: Option<u16>,
}

impl Layout {
    // Delay expansion by four columns. A large resize can cross several stages.
    fn resize(&mut self, width: u16) {
        use Stage::*;
        let previous = self.stage;
        let fits = |stage, min: u16| width >= min + if previous > stage { 4 } else { 0 };
        self.stage = if fits(Full, 114) {
            Full
        } else if fits(Reduced, 74) {
            Reduced
        } else if fits(Compact, 60) {
            Compact
        } else {
            Minimal
        };
    }
}

pub(crate) struct Stack {
    pub list_end: u16,
    pub tabs: u16,
    pub body: Rect,
}

impl App {
    /// Help replaces the content area. Ordinary dialogs still expose the panes
    /// underneath, including Quit when it has temporarily displaced Help.
    pub fn visible_context(&self) -> Option<Pane> {
        if self.small() || self.titles_only() || matches!(self.layer, Some(Layer::Help(_))) {
            return None;
        }
        // Width moves pinned Info under the list without taking keyboard focus.
        // Losing height alone still collapses both inline sidebars.
        let below_list = self.layout.stage >= Stage::Compact && self.focus == Pane::List;
        (self.focus == self.context || self.pins.info && (self.split() || below_list))
            .then_some(self.context)
    }

    pub fn browse_visible(&self) -> bool {
        !self.small()
            && !self.titles_only()
            && !matches!(self.layer, Some(Layer::Help(_)))
            && (self.focus == Pane::Browse || self.pinned_browse_fits() && self.pins.browse)
    }

    pub(crate) fn inline_search(&self) -> Option<&str> {
        match &self.layer {
            Some(Layer::Edit(Editor::MusicSearch(SearchPlacement::Sidebar), text, _)) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn minimal(&self) -> bool {
        self.layout.stage == Stage::Minimal
    }
    pub fn wide(&self) -> bool {
        !self.minimal() && self.height >= 26
    }
    pub(crate) fn pinned_browse_fits(&self) -> bool {
        self.height >= 24
            && (self.layout.stage == Stage::Full
                || self.layout.stage == Stage::Reduced
                    && (self.focus == Pane::Browse
                        || !self.pins.info && self.focus != self.context))
    }
    pub fn split(&self) -> bool {
        self.height >= 24
            && (self.layout.stage == Stage::Full
                || self.layout.stage == Stage::Reduced && self.focus != Pane::Browse)
    }

    // Width preferences survive compression. Leave 30 cells for the main list
    // and, with both default sidebars, keep the 53-cell artist column layout.
    pub(crate) fn info_width(&self) -> u16 {
        let inside = self.width.saturating_sub(2 + 2 * self.padding().horizontal);
        let left = self.browse_visible();
        let list = if left && self.layout.browse.is_none() && self.layout.info.is_none() {
            53
        } else {
            30
        };
        let room = inside.saturating_sub(list + 1 + if left { 17 } else { 0 });
        self.layout
            .info
            .unwrap_or((inside / 3).clamp(super::info::INFO_WIDTH, 47))
            .min(room)
    }
    pub(crate) fn rail_width(&self) -> u16 {
        let right = if self.split() && self.visible_context().is_some() {
            self.info_width() + 1
        } else {
            0
        };
        let room = self
            .width
            .saturating_sub(33 + 2 * self.padding().horizontal + right);
        let default = if self.expanded_group().is_some() {
            32
        } else {
            16
        };
        // Below 49 columns a temporary visit needs the minimum rail.
        // Leave the remaining 11–29 columns for a list without durations.
        self.layout.browse.unwrap_or(default).min(room.max(16))
    }
    pub fn small(&self) -> bool {
        self.width < 20 || self.height < 10
    }
    pub(crate) fn titles_only(&self) -> bool {
        self.width < 30
    }
    pub(crate) fn padding(&self) -> Margin {
        if self.config.ui.padding && !self.minimal() && self.height >= 24 {
            Margin::new(1, 1)
        } else {
            Margin::default()
        }
    }
    pub(crate) fn frame_top(&self) -> u16 {
        1 + u16::from(!self.minimal() && self.height >= 30)
    }
    pub(crate) fn expanded_playbar(&self) -> bool {
        !self.minimal() && self.height >= 24 && !self.external_music()
    }
    pub(crate) fn frame_bottom(&self, height: u16) -> u16 {
        height.saturating_sub(if self.expanded_playbar() {
            9
        } else if self.minimal() && height >= 16 {
            5
        } else {
            4
        })
    }
    pub(crate) fn stack(&self) -> Option<Stack> {
        if self.split() || self.visible_context().is_none() {
            return None;
        }
        let pad = self.padding();
        let w = self.width - 2 * pad.horizontal;
        let bottom = self.frame_bottom(self.height - 2 * pad.vertical);
        let space = |rows| u16::from(self.minimal() && self.height >= rows);
        let before = space(23);
        let after = space(19);
        let end = bottom - space(22) - space(18);
        let first = self.list_row();
        let available = end - first - 1 - before - after;
        let info = available.div_ceil(2).max(2);
        let list_end = first + available - info;
        Some(Stack {
            list_end,
            tabs: list_end + before,
            body: Rect::new(3, end - info, w - 6, info),
        })
    }
    pub(crate) fn info_body(&self, pane: Pane) -> Rect {
        if let Some(stack) = self.stack() {
            return stack.body;
        }
        let w = self.width.saturating_sub(2 * self.padding().horizontal);
        let h = self.height.saturating_sub(2 * self.padding().vertical);
        let width = if self.split() {
            self.info_width()
        } else {
            w.saturating_sub(2)
        };
        let y = self.frame_top() + if pane == Pane::Queue { 4 } else { 7 };
        Rect::new(
            w.saturating_sub(width + 1) + 2,
            y,
            width.saturating_sub(4),
            self.frame_bottom(h).saturating_sub(y),
        )
    }
    pub(crate) fn list_search_height(&self) -> u16 {
        if self.height >= 17 && matches!(self.layer, Some(Layer::Edit(Editor::Filter, ..))) {
            3
        } else {
            1
        }
    }
    pub(crate) fn list_row(&self) -> u16 {
        self.frame_top()
            + 1
            + u16::from(self.height >= 12)
            + u16::from(self.height >= 20)
            + u16::from(self.wide())
            + (self.list_search_height() - 1)
    }
    pub fn page(&self) -> usize {
        let bottom = self.stack().map_or_else(
            || self.frame_bottom(self.height.saturating_sub(2 * self.padding().vertical)),
            |s| s.list_end,
        );
        bottom.saturating_sub(self.list_row()).max(1) as usize
    }
    pub fn resize(&mut self, w: u16, h: u16) {
        if (w, h) != (self.width, self.height) {
            self.pointer = mouse::Pointer::default();
            self.layout.resize(w);
            self.width = w;
            self.height = h;
            // Never route track navigation to a pane the user cannot see.
            if self.titles_only() {
                if self.focus != Pane::List {
                    self.layout.suspended_focus = Some(self.focus);
                    self.focus = Pane::List;
                }
            } else if let Some(pane) = self.layout.suspended_focus.take() {
                self.focus = pane;
            }
        }
        self.reflow_thread();
        let page = self.page();
        self.nav.view.ensure_visible(page);
        if let Some(view) = &mut self.filter_draft {
            view.ensure_visible(page);
        }
    }
}
