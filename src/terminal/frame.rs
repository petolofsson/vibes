//! Hold begin_frame from capture through the last graphics write.
use super::{Guard, begin_frame};
use crossterm::event::MouseEvent;
use ratatui::{Terminal, backend::Backend};
use std::io;
use vibes::{
    app::{
        App,
        mouse::{HitMap, MouseEffect},
    },
    ui,
};

pub(crate) fn present<B: Backend>(
    screen: &mut Terminal<B>,
    guard: Option<&mut Guard>,
    app: &mut App,
    mono: bool,
    hits: &mut HitMap,
    after_resize: impl FnOnce(&mut App),
) -> io::Result<ui::Surfaces> {
    draw(screen, guard, |buf| {
        let area = buf.area;
        crate::diagnostics::log::frame(area.width, area.height);
        app.resize(area.width, area.height);
        after_resize(app);
        ui::render_into(buf, app, mono, hits)
    })
}

/// Only an action should fall through to playback and provider dispatch.
/// Repaint feedback from the current state without reflowing or fetching data.
pub(crate) fn mouse<B: Backend>(
    screen: &mut Terminal<B>,
    guard: Option<&mut Guard>,
    app: &mut App,
    mono: bool,
    hits: &mut HitMap,
    event: MouseEvent,
    ms: u64,
) -> io::Result<bool> {
    match app.mouse(hits, event, ms) {
        MouseEffect::Action => Ok(true),
        MouseEffect::None => Ok(false),
        MouseEffect::Paint => {
            let _frame = begin_frame()?;
            draw(screen, guard, |buf| ui::render_into(buf, app, mono, hits))?;
            Ok(false)
        }
    }
}

fn draw<B: Backend>(
    screen: &mut Terminal<B>,
    guard: Option<&mut Guard>,
    render: impl FnOnce(&mut ratatui::buffer::Buffer) -> ui::Surfaces,
) -> io::Result<ui::Surfaces> {
    let mut surfaces = ui::Surfaces::default();
    screen
        .draw(|frame| {
            surfaces = render(frame.buffer_mut());
        })
        .map_err(|_| io::Error::other("terminal draw failed"))?;
    if let Some(guard) = guard {
        guard.surfaces(surfaces)?;
    }
    Ok(surfaces)
}
