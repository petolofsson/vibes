//! Hold begin_frame from capture through the last graphics write.
use super::{Failure, Guard, begin_frame};
use crossterm::event::MouseEvent;
use ratatui::{Terminal, backend::Backend};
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
) -> Result<ui::Surfaces, Failure> {
    draw(screen, guard, Failure::Draw, |buf, graphics| {
        let area = buf.area;
        crate::diagnostics::log::frame(area.width, area.height);
        app.resize(area.width, area.height);
        after_resize(app);
        ui::render_frame(buf, app, mono, hits, graphics)
    })
}

/// A sub-second sample can change the frame without changing the song, library,
/// desktop controls or preloads. Let normal playback handle all other updates.
pub(crate) fn levels<B: Backend>(
    screen: &mut Terminal<B>,
    guard: Option<&mut Guard>,
    app: &mut App,
    mono: bool,
    hits: &mut HitMap,
    update: vibes::playback::Update,
) -> Result<bool, Failure> {
    let dancing = app.player.effects.dancing();
    if !app.player.apply_levels(update) {
        return Ok(false);
    }
    if app.layer.is_none() && !app.small() && (app.width >= 40 || dancing) {
        let _frame = begin_frame().map_err(|_| Failure::Worker)?;
        present(screen, guard, app, mono, hits, |_| {})?;
    }
    Ok(true)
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
) -> Result<bool, Failure> {
    match app.mouse(hits, event, ms) {
        MouseEffect::Action => Ok(true),
        MouseEffect::None => Ok(false),
        MouseEffect::Paint => {
            let _frame = begin_frame().map_err(|_| Failure::Worker)?;
            draw(screen, guard, Failure::MouseDraw, |buf, graphics| {
                ui::render_frame(buf, app, mono, hits, graphics)
            })?;
            Ok(false)
        }
    }
}

fn draw<B: Backend>(
    screen: &mut Terminal<B>,
    guard: Option<&mut Guard>,
    failure: Failure,
    render: impl FnOnce(&mut ratatui::buffer::Buffer, bool) -> ui::Surfaces,
) -> Result<ui::Surfaces, Failure> {
    let mut surfaces = ui::Surfaces::default();
    screen
        .draw(|frame| {
            surfaces = render(
                frame.buffer_mut(),
                guard.as_deref().is_some_and(Guard::graphics_enabled),
            );
        })
        .map_err(|_| failure)?;
    if let Some(guard) = guard {
        guard.surfaces(surfaces).map_err(|_| Failure::Graphics)?;
    }
    Ok(surfaces)
}
