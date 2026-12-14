//! Shared pane layout and visibility, evaluated after each resize.
use super::{App, Editor, Layer, Pane, SearchPlacement, mouse};
use ratatui::layout::Margin;

impl App {
    /// Help replaces the content area. Ordinary dialogs still expose the panes
    /// underneath, including Quit when it has temporarily displaced Help.
    pub fn visible_context(&self) -> Option<Pane> {
        if self.small() || matches!(self.layer, Some(Layer::Help(_))) {
            return None;
        }
        (self.focus == self.context || self.split() && self.pins.info).then_some(self.context)
    }

    pub fn browse_visible(&self) -> bool {
        !self.small()
            && !matches!(self.layer, Some(Layer::Help(_)))
            && (self.focus == Pane::Browse || self.sidebar_fits() && self.pins.browse)
    }

    pub(crate) fn browse_inline(&self) -> bool {
        self.sidebar_fits() && self.browse_visible()
    }

    pub(crate) fn inline_search(&self) -> Option<&str> {
        match &self.layer {
            Some(Layer::Edit(Editor::MusicSearch(SearchPlacement::Sidebar), text, _)) => Some(text),
            _ => None,
        }
    }

    pub fn wide(&self) -> bool {
        (self.width >= 120 && self.height >= 35)
            || (self.music.is_some() && self.width >= 112 && self.height >= 30)
    }
    pub(crate) fn sidebar_fits(&self) -> bool {
        self.wide() || (self.music.is_some() && self.width >= 80 && self.height >= 24)
    }
    pub(crate) fn rail_width(&self) -> u16 {
        if self.expanded_group().is_some() {
            self.width
                .saturating_sub(if self.split() { 80 } else { 52 })
                .clamp(16, 32)
        } else {
            16
        }
    }
    pub fn split(&self) -> bool {
        self.width >= 100 && (self.height >= 28 || (self.music.is_some() && self.height >= 24))
    }
    pub fn small(&self) -> bool {
        self.width < 40 || self.height < 10
    }
    // Keep breakpoints tied to the terminal, and page through the rows left inside it.
    pub(crate) fn padding(&self) -> Margin {
        if self.config.ui.padding && self.width >= 80 && self.height >= 24 {
            Margin::new(1, 1)
        } else {
            Margin::default()
        }
    }
    pub(crate) fn frame_top(&self) -> u16 {
        if self.height >= 20 { 2 } else { 1 }
    }
    pub(crate) fn expanded_playbar(&self) -> bool {
        self.width >= 80 && self.height >= 24 && !self.external_music()
    }
    /// Bottom rule within the padded area. The separate player needs two gaps,
    /// its own five rows and one row of hints below this rule.
    pub(crate) fn frame_bottom(&self, height: u16) -> u16 {
        height.saturating_sub(if self.expanded_playbar() { 9 } else { 4 })
    }
    pub(crate) fn info_body(&self, pane: Pane) -> ratatui::layout::Rect {
        let w = self.width.saturating_sub(2 * self.padding().horizontal);
        let h = self.height.saturating_sub(2 * self.padding().vertical);
        let width = if self.split() {
            (w / 3).clamp(super::info::INFO_WIDTH, 47)
        } else {
            w.saturating_sub(if self.browse_inline() {
                self.rail_width() + 3
            } else {
                2
            })
        };
        let x = w.saturating_sub(width + 1);
        let y = self.frame_top()
            + if self.height < 20 {
                2
            } else if pane == Pane::Queue {
                4
            } else {
                7
            };
        ratatui::layout::Rect::new(
            x + 2,
            y,
            width.saturating_sub(4),
            self.frame_bottom(h).saturating_sub(y),
        )
    }

    pub(crate) fn list_row(&self) -> u16 {
        self.frame_top()
            + 1
            + if self.wide() {
                3
            } else if self.height >= 20 {
                2
            } else {
                1
            }
    }
    pub fn page(&self) -> usize {
        self.frame_bottom(self.height.saturating_sub(2 * self.padding().vertical))
            .saturating_sub(self.list_row())
            .max(1) as usize
    }
    pub fn resize(&mut self, w: u16, h: u16) {
        if (w, h) != (self.width, self.height) {
            self.pointer = mouse::Pointer::default();
            self.width = w;
            self.height = h;
            self.reflow_thread();
        }
        let page = self.page();
        self.nav.view.ensure_visible(page);
    }
}
