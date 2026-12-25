//! Pointer input for controls, the progress bar and menu/list rows.
use super::{App, Layer, Prefix};
use crate::{
    actions::Action::{self, *},
    navigation::Pane,
    provider::Item,
};
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

fn right_button(kind: MouseEventKind) -> bool {
    use MouseButton::Right;
    use MouseEventKind::*;
    matches!(kind, Down(Right) | Drag(Right) | Up(Right))
}

/// Pointer feedback is visual only, independent of keyboard focus and selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feedback<T> {
    #[default]
    Idle,
    Hover(T),
    Pressed(T),
}

impl<T: Copy + Eq> Feedback<T> {
    pub fn update(&mut self, kind: MouseEventKind, hit: Option<T>) -> bool {
        use MouseButton::Left;
        use MouseEventKind::*;
        if right_button(kind) {
            return false;
        }
        let next = match (kind, hit) {
            (Moved, Some(t)) => Self::Hover(t),
            (Down(Left), Some(t)) => Self::Pressed(t),
            (Drag(Left), Some(t)) if *self == Self::Pressed(t) => *self,
            (Up(Left), Some(t)) if *self == Self::Pressed(t) => Self::Hover(t),
            _ => Self::Idle,
        };
        let changed = next != *self;
        *self = next;
        changed
    }

    pub(crate) fn active(self) -> Option<(T, bool)> {
        match self {
            Self::Idle => None,
            Self::Hover(t) => Some((t, false)),
            Self::Pressed(t) => Some((t, true)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum MouseEffect {
    None,
    Paint,
    Action,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Target {
    SearchTab(crate::navigation::SearchTab),
    Row(Pane, usize),
    Button(Action),
    ParentList,
    CurrentList,
    Divider(bool),
    PinBrowse,
    PinInfo,
    Info(Pane, Action),
    Reply,
    Submit,
    Thread,
    Parent(usize),
    Scroll,
    HelpFind,
    Scrollbar(Option<Pane>, usize),
    Volume,
    Progress,
    OnlineLyrics,
    Close,
    Choice(usize),
    SwitchSource,
}

#[derive(Default)]
pub struct HitMap {
    targets: Vec<(Rect, Target)>,
    // Both provider rows and queue order can change before the next paint.
    revision: (u64, u64),
}

impl HitMap {
    pub(crate) fn clear(&mut self) {
        self.targets.clear();
    }
    pub(crate) fn begin_frame(&mut self, app: &App) {
        self.clear();
        self.revision = app.target_versions();
    }
    pub(crate) fn retain_list(&mut self) {
        self.targets.retain(|(_, target)| {
            matches!(
                target,
                Target::Row(Pane::List, _) | Target::Scrollbar(Some(Pane::List), _)
            )
        });
    }
    pub(crate) fn add(&mut self, area: Rect, target: Target) {
        if area.is_empty() {
            return;
        }
        // One wrapped row is one hover target, even across several lines.
        if matches!(target, Target::Row(..))
            && let Some((last, previous)) = self.targets.last_mut()
            && *previous == target
            && last.x == area.x
            && last.width == area.width
            && last.bottom() == area.y
        {
            *last = last.union(area);
            return;
        }
        self.targets.push((area, target));
    }
    fn at(&self, event: MouseEvent) -> Option<(Rect, Target)> {
        self.targets
            .iter()
            .rev()
            .find(|(area, _)| area.contains((event.column, event.row).into()))
            .copied()
    }
}

#[derive(Default, Debug)]
pub(super) struct Pointer {
    feedback: Feedback<(Rect, Target)>,
    click: Option<RowClick>,
    scrub: Option<Scrub>,
    queue_drag: Option<QueueDrag>,
    divider: Option<DividerDrag>,
    divider_click: Option<(bool, u16, u64)>,
    volume_wheel: Option<(u64, bool)>,
}

#[derive(Debug)]
struct RowClick {
    pane: Pane,
    row: usize,
    at: u64,
    queue_revision: u64,
}

#[derive(Debug)]
struct QueueDrag {
    from: usize,
    revision: u64,
    dragged: bool,
}

#[derive(Debug)]
struct DividerDrag {
    browse: bool,
    origin: u16,
    width: u16,
    arrow: bool,
    dragged: bool,
}

#[derive(Clone, Copy, Debug)]
struct Scrub {
    bar: Rect,
    generation: u64,
    offset: u16,
}

// Use the centers of the first and last cells as the two ends of the bar.
fn scale(value: u32, from: u32, to: u32) -> u32 {
    let span = u64::from(from.max(1));
    ((u64::from(value.min(from)) * u64::from(to) + span / 2) / span) as u32
}

impl App {
    pub(crate) fn can_scrub(&self) -> bool {
        use crate::playback::Status;
        !self.external_music()
            && self.layer.is_none()
            && self.player.duration() > 0
            && !self.player.intent().stopped
            && matches!(
                self.player.status,
                Status::Demo | Status::Playing | Status::Paused
            )
    }

    pub(crate) fn playhead(&self, width: u16) -> (u16, u32) {
        let duration = self.player.duration();
        let span = u32::from(width.saturating_sub(1));
        let current = self.player.seconds;
        let offset = scale(current, duration, span) as u16;
        if let Some(scrub) = self.pointer.scrub
            && scrub.bar.width == width
            && scrub.generation == self.player.intent().generation
            && self.can_scrub()
            && scrub.offset != offset
        {
            let seconds = scale(u32::from(scrub.offset), span, duration);
            return (scrub.offset, seconds.min(duration.saturating_sub(1)));
        }
        (offset, current)
    }

    fn point_at(&mut self, pane: Pane) {
        if self.focus != pane {
            match pane {
                Pane::Lyrics => self.action(Lyrics),
                Pane::Related => self.action(Related),
                Pane::Comments => self.action(Comments),
                Pane::Queue => self.action(Queue),
                Pane::Browse | Pane::List => {
                    self.owner = None;
                    self.focus = pane;
                }
            }
        }
    }

    pub(crate) fn feedback(&self, map: &HitMap) -> Option<(Rect, bool)> {
        let (hit, pressed) = self.pointer.feedback.active()?;
        map.targets.contains(&hit).then_some((hit.0, pressed))
    }

    pub(crate) fn hovered_button(&self, map: &HitMap) -> Option<Action> {
        let Feedback::Hover(hit @ (_, Target::Button(action))) = self.pointer.feedback else {
            return None;
        };
        map.targets.contains(&hit).then_some(action)
    }

    fn target_versions(&self) -> (u64, u64) {
        (self.target_revision, self.player.revision())
    }

    // Row numbers can be reused after a refresh, even between two presses
    // on freshly painted frames. Leave independent drag captures intact.
    pub(super) fn invalidate_targets(&mut self) {
        self.target_revision = self.target_revision.wrapping_add(1);
        self.pointer.click = None;
        self.pointer.feedback = Feedback::Idle;
    }

    pub(super) fn reset_pointer(&mut self) {
        self.invalidate_targets();
        self.pointer = Pointer::default();
    }

    pub fn mouse(&mut self, map: &HitMap, event: MouseEvent, ms: u64) -> MouseEffect {
        if right_button(event.kind) {
            return MouseEffect::None;
        }
        if !self.config.ui.mouse || self.small() || map.revision != self.target_versions() {
            self.pointer = Pointer::default();
            return MouseEffect::None;
        }
        let hit = map.at(event);
        let visual = hit.filter(|(_, t)| match t {
            Target::Scroll | Target::Thread => false,
            Target::Volume => event.kind == MouseEventKind::Moved,
            _ => true,
        });
        let changed = self.pointer.feedback.update(event.kind, visual);
        if event.kind != MouseEventKind::Moved && self.dispatch_mouse(hit, event, ms) {
            MouseEffect::Action
        } else if changed {
            MouseEffect::Paint
        } else {
            MouseEffect::None
        }
    }

    fn toggle_pin(&mut self, browse: bool) {
        match browse {
            true => {
                self.pins.browse = !(self.pins.browse && self.browse_visible());
                if !self.pins.browse && self.owner == Some(Pane::Browse) {
                    self.owner = None;
                }
                if !self.pins.browse && self.focus == Pane::Browse {
                    self.point_at(Pane::List);
                } else if self.pins.browse && !self.pinned_browse_fits() {
                    self.point_at(Pane::Browse);
                }
            }
            false => {
                self.pins.info = !(self.pins.info && self.visible_context().is_some());
                if !self.pins.info && self.focus == self.context {
                    self.point_at(Pane::List);
                } else if self.pins.info && !self.split() {
                    self.point_at(self.context);
                }
            }
        }
    }

    fn drag_divider(&mut self, mut drag: DividerDrag, event: MouseEvent) -> bool {
        let released = event.kind == MouseEventKind::Up(MouseButton::Left);
        let delta = i32::from(event.column) - i32::from(drag.origin);
        drag.dragged |= delta != 0;
        if drag.dragged {
            self.pointer.divider_click = None;
            let width = i32::from(drag.width);
            if drag.browse {
                self.layout.browse = Some((width + delta).clamp(16, 32) as u16);
            } else {
                self.layout.info = Some((width - delta).clamp(39, 47) as u16);
            }
            self.reflow_thread();
        } else if released && drag.arrow {
            self.toggle_pin(drag.browse);
            return true;
        }
        let changed = drag.dragged;
        if !released {
            self.pointer.divider = Some(drag);
        }
        changed
    }

    fn dispatch_mouse(&mut self, hit: Option<(Rect, Target)>, event: MouseEvent, ms: u64) -> bool {
        use MouseEventKind::{ScrollDown, ScrollUp};
        // Commit once on release so a drag is a single undoable edit.
        if let Some(mut drag) = self.pointer.queue_drag.take()
            && matches!(
                event.kind,
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left)
            )
            && (drag.dragged || matches!(event.kind, MouseEventKind::Drag(_)))
        {
            self.pointer.click = None;
            if self.layer.is_some()
                || self.focus != Pane::Queue
                || drag.revision != self.player.revision()
            {
                return false;
            }
            let row = hit.filter(|(_, t)| matches!(t, Target::Row(Pane::Queue, _)));
            if matches!(event.kind, MouseEventKind::Drag(_)) {
                drag.dragged = true;
                self.pointer.queue_drag = Some(drag);
                self.pointer.feedback = row.map_or(Feedback::Idle, Feedback::Hover);
            } else if let Some((_, Target::Row(_, to))) = row {
                self.queue_cursor = self
                    .player
                    .move_entry(drag.from, to as isize - drag.from as isize);
            }
            return true;
        }
        if let Some(drag) = self.pointer.divider.take()
            && matches!(
                event.kind,
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left)
            )
        {
            return self.drag_divider(drag, event);
        }
        // Capture only a drag that began on the bar. Preview freely, then send
        // a single seek on release, even if the pointer strays off the row.
        if let Some(mut scrub) = self.pointer.scrub.take()
            && matches!(
                event.kind,
                MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left)
            )
        {
            if !self.can_scrub() || scrub.generation != self.player.intent().generation {
                return false;
            }
            scrub.offset = event
                .column
                .saturating_sub(scrub.bar.x)
                .min(scrub.bar.width - 1);
            self.pointer.scrub = Some(scrub);
            if event.kind == MouseEventKind::Up(MouseButton::Left) {
                let (_, seconds) = self.playhead(scrub.bar.width);
                self.pointer.scrub = None;
                if seconds != self.player.seconds {
                    self.seek(seconds);
                }
            }
            return true;
        }
        if event.column >= self.width || event.row >= self.height {
            return false;
        }
        let last = if matches!(event.kind, MouseEventKind::Down(_)) {
            self.pointer.click.take()
        } else {
            None
        };
        let Some((area, target)) = hit else {
            return false;
        };
        // Plain clicks navigate the draft. Apply it only when a row action
        // needs the normal list, so the first click never shifts the rows.
        if self.filtering_list()
            && let Target::Row(Pane::List, i) = target
        {
            if i >= self.list_view().rows.len() {
                return false;
            }
            if event.kind == MouseEventKind::Down(MouseButton::Left)
                && matches!(event.modifiers, KeyModifiers::CONTROL | KeyModifiers::SHIFT)
            {
                self.modal(Some(Open), None);
            }
        }
        match event.kind {
            ScrollUp | ScrollDown => {
                let up = event.kind == ScrollUp;
                match target {
                    Target::Volume => {
                        // Some terminals send several scroll reports for a single notch.
                        // Measure from the last accepted step so a long spin keeps moving.
                        const BURST_MS: u64 = 20;
                        if self.pointer.volume_wheel.is_some_and(|(last, direction)| {
                            direction == up && ms >= last && ms - last < BURST_MS
                        }) {
                            return false;
                        }
                        self.pointer.volume_wheel = Some((ms, up));
                        self.action(if up { Louder } else { Quieter });
                    }
                    Target::Thread | Target::Parent(_) | Target::Reply => {
                        self.point_at(Pane::Comments);
                        self.action(if up { Up } else { Down });
                    }
                    Target::Info(pane, _)
                    | Target::Row(pane, _)
                    | Target::Scrollbar(Some(pane), _) => {
                        self.point_at(pane);
                        self.prefix = Prefix::default();
                        self.queue_notice = None;
                        self.notice.clear();
                        if pane == Pane::List && self.music.is_some() {
                            let height = self.page();
                            let view = self.list_view_mut();
                            view.top = view
                                .top
                                .saturating_add_signed(if up { -1 } else { 1 })
                                .min(view.rows.len().saturating_sub(height));
                        }
                        self.action(if up { Up } else { Down });
                    }
                    Target::Choice(_)
                    | Target::HelpFind
                    | Target::Scroll
                    | Target::Scrollbar(None, _) => {
                        self.modal(Some(if up { Up } else { Down }), None);
                    }
                    _ => return false,
                }
                self.pointer.click = None;
                return true;
            }
            MouseEventKind::Down(MouseButton::Left)
                if !matches!(target, Target::Scroll | Target::Thread | Target::Volume) => {}
            _ => return false,
        }
        let previous = self.pointer.divider_click.take();
        if matches!(
            target,
            Target::PinBrowse | Target::PinInfo | Target::Divider(_)
        ) {
            let browse = matches!(target, Target::PinBrowse | Target::Divider(true));
            let arrow = !matches!(target, Target::Divider(_));
            let inline = if browse {
                self.browse_visible()
            } else {
                self.split() && self.visible_context().is_some()
            };
            if !inline {
                self.toggle_pin(browse);
                return true;
            }
            if !arrow {
                if previous.is_some_and(|(side, row, time)| {
                    side == browse && row == event.row && ms.saturating_sub(time) <= 350
                }) {
                    if browse {
                        self.layout.browse = None;
                    } else {
                        self.layout.info = None;
                    }
                    self.reflow_thread();
                    return true;
                }
                self.pointer.divider_click = Some((browse, event.row, ms));
            }
            self.pointer.divider = Some(DividerDrag {
                browse,
                origin: event.column,
                width: if browse {
                    self.rail_width()
                } else {
                    self.info_width()
                },
                arrow,
                dragged: false,
            });
            return false;
        }
        self.prefix = Prefix::default();
        self.queue_notice = None;
        self.notice.clear();
        self.pending = None;
        self.retry = None;
        match target {
            Target::Button(action) => self.action(action),
            Target::SearchTab(tab) => self.choose_search_tab(tab),
            Target::ParentList => self.return_to_parent(),
            Target::CurrentList => self.point_at(Pane::List),
            Target::Divider(_) | Target::PinBrowse | Target::PinInfo => unreachable!(),
            Target::Thread => return false,
            Target::Parent(index) => {
                self.point_at(Pane::Comments);
                if self.conversation.open && index < self.remote_notes().len() {
                    self.side_cursor = index;
                    self.open_thread();
                }
            }
            Target::Reply => {
                self.point_at(Pane::Comments);
                self.compose(true);
            }
            Target::Submit => {
                if let Some(Layer::Edit(super::Editor::Comment(_), _, n)) = &mut self.layer {
                    *n = 1;
                    self.modal(Some(Open), None);
                }
            }
            Target::Info(pane, action) => {
                self.point_at(pane);
                if action == Follow && self.lyric.is_none() {
                    self.lyric = Some(self.active_line());
                } else if action == WriteComment {
                    self.compose(false);
                } else {
                    self.action(action);
                }
            }
            Target::Progress => {
                self.pointer.scrub = Some(Scrub {
                    bar: area,
                    generation: self.player.intent().generation,
                    offset: event.column - area.x,
                });
            }
            Target::OnlineLyrics => {
                self.point_at(Pane::Lyrics);
                self.action(Open);
            }
            Target::SwitchSource => self.modal(Some(Focus), None),
            Target::HelpFind => self.modal(Some(Filter), None),
            Target::Close if matches!(self.layer, Some(Layer::Help(_))) => self.layer = None,
            Target::Close => self.modal(Some(Cancel), None),
            Target::Scroll | Target::Volume => return false,
            Target::Scrollbar(None, i) => {
                if let Some(
                    Layer::Edit(super::Editor::Destination, _, cursor) | Layer::Playlists(cursor),
                ) = self.layer.as_mut()
                {
                    *cursor = i;
                    self.choose_row();
                } else if let Some(Layer::Help(state)) = &mut self.layer {
                    state.offset = i;
                }
            }
            Target::Scrollbar(Some(pane), i) => {
                self.point_at(pane);
                match pane {
                    Pane::List => {
                        let height = self.page();
                        let view = self.list_view_mut();
                        view.cursor = i.min(view.rows.len().saturating_sub(1));
                        view.top = view.cursor.saturating_sub(height / 2);
                        view.ensure_visible(height);
                    }
                    Pane::Browse => self.browse = i,
                    Pane::Queue => self.queue_cursor = i,
                    Pane::Lyrics => self.lyric = Some(i),
                    Pane::Comments if self.conversation.open => {
                        self.conversation.anchor = None;
                        self.conversation.offset = i.min(self.thread_limit())
                    }
                    Pane::Comments | Pane::Related => self.side_cursor = i,
                }
            }
            Target::Row(pane, i) => {
                self.point_at(pane);
                match pane {
                    Pane::List => {
                        let previous = self.list_view().cursor;
                        self.list_view_mut().cursor = i;
                        if self.allowed(Range)
                            && let Some(Item::Track(id)) = self.view().selected()
                        {
                            let view = &mut self.nav.view;
                            if event.modifiers == KeyModifiers::CONTROL {
                                view.range = None;
                                view.matching_only = false;
                                if !view.marks.remove(&id) {
                                    view.marks.insert(id);
                                }
                                return true;
                            }
                            if event.modifiers == KeyModifiers::SHIFT {
                                view.range = Some(previous);
                                view.range();
                                return true;
                            }
                        }
                    }
                    Pane::Browse => self.browse = i,
                    Pane::Queue => self.queue_cursor = i,
                    Pane::Lyrics => {
                        self.lyric = Some(i);
                        if self.music.is_none() || self.seek_lyric_selection() {
                            self.action(Open);
                        }
                        return true;
                    }
                    Pane::Related | Pane::Comments => self.side_cursor = i,
                }
                if pane == Pane::Browse
                    || last.is_some_and(|click| {
                        click.pane == pane
                            && click.row == i
                            && ms.saturating_sub(click.at) <= 400
                            && (pane != Pane::Queue
                                || click.queue_revision == self.player.revision())
                    })
                {
                    if pane == Pane::List && self.filtering_list() {
                        self.modal(Some(Open), None);
                    }
                    self.action(Open);
                } else {
                    if pane == Pane::Queue && self.allowed(MoveDown) {
                        self.pointer.queue_drag = Some(QueueDrag {
                            from: i,
                            revision: self.player.revision(),
                            dragged: false,
                        });
                    }
                    self.pointer.click = Some(RowClick {
                        pane,
                        row: i,
                        at: ms,
                        queue_revision: self.player.revision(),
                    });
                }
            }
            Target::Choice(i) => {
                match self.layer.as_mut() {
                    Some(Layer::ConfirmQuit(_)) => {}
                    Some(
                        Layer::Playlists(n)
                        | Layer::Edit(super::Editor::Destination | super::Editor::PaneFilter, _, n),
                    ) => {
                        *n = i;
                        self.choose_row();
                    }
                    Some(Layer::Panel(_, n) | Layer::Edit(_, _, n) | Layer::Themes(n)) => *n = i,
                    _ => return false,
                }
                self.modal(Some(Open), None);
            }
        }
        true
    }
}
