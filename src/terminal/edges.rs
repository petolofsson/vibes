//! Optional edge tiles for direct Kitty graphics terminals. A background color
//! covers an entire text cell, including the space outside a curved box glyph.
//! The optional meter sits below Ratatui text and above the panel fill.
use base64::{Engine, engine::general_purpose::STANDARD};
use ratatui::layout::Rect;
use std::{
    env,
    io::{self, Write},
};
use vibes::ui::{MeterFrame, Surface, Surfaces};

pub(super) fn supported() -> bool {
    let term = env::var("TERM").unwrap_or_default();
    matches!(
        term.as_str(),
        "xterm-ghostty" | "xterm-kitty" | "xterm-256color"
    ) && (matches!(
        env::var("TERM_PROGRAM").as_deref(),
        Ok("ghostty" | "kitty" | "rex")
    ) || term == "xterm-kitty")
        && ["TMUX", "STY", "SSH_CONNECTION"]
            .iter()
            .all(|k| env::var_os(k).is_none())
}

#[derive(Default)]
pub(super) struct Edges {
    committed: Surfaces,
    interrupted: bool,
    invalidated: bool,
}

// End a possibly truncated graphics command, then release only our 64 slots.
// This path is also used by the panic hook. Never allocate tiles here.
pub(super) fn clear_owned(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b\\")?;
    for id in 0x56494201..=0x56494240 {
        write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\")?;
    }
    out.flush()
}

impl Edges {
    pub(super) fn invalidate(&mut self) {
        self.invalidated = true;
    }

    pub(super) fn update(&mut self, out: &mut impl Write, next: Surfaces) -> io::Result<()> {
        if self.interrupted {
            clear_owned(out)?;
            *self = Self::default();
        }
        if self.committed == next && !self.invalidated {
            return Ok(());
        }
        self.interrupted = true;
        // A terminal resize can discard even the sidebar that didn't move.
        let resized = self.invalidated
            || self.committed.player.map(|s| s.rect) != next.player.map(|s| s.rect);
        // Stable, disjoint IDs. Delete only our own placements and pixel data.
        let ink = |s: Surface| (s.outside, s.inside, s.stroke);
        let overlap = |frame: Surfaces| frame.dialog.map(|s| s.rect).unwrap_or_default();
        for (slot, ((old, previous_side), (new, side))) in slots(self.committed)
            .into_iter()
            .zip(slots(next))
            .enumerate()
        {
            let start = 0x56494200 + 16 * slot as u32;
            let previous = pieces(old, previous_side, overlap(self.committed));
            let current = pieces(new, side, overlap(next));
            let repaint = resized || previous_side != side || old.map(ink) != new.map(ink);
            for (index, (before, after)) in previous.into_iter().zip(current).enumerate() {
                if !repaint && before == after {
                    continue;
                }
                let id = start + index as u32 + 1;
                if before.is_some() {
                    write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\")?;
                }
                if let (Some(surface), Some(Piece { rect, x, y })) = (new, after) {
                    let (w, h, pixels) = tile(surface, side, x, y);
                    let format = if side == Side::Meter { 32 } else { 24 };
                    write!(
                        out,
                        "\x1b[{};{}H\x1b_Ga=T,f={format},s={w},v={h},c={},r={},i={id},C=1,q=2;{}\x1b\\",
                        rect.y + 1,
                        rect.x + 1,
                        rect.width,
                        rect.height,
                        STANDARD.encode(pixels)
                    )?;
                }
            }
        }
        if resized || self.committed.meter != next.meter {
            if self.committed.meter.is_some() && (resized || next.meter.is_none()) {
                write!(out, "\x1b_Ga=d,d=I,i={METER_ID},q=2\x1b\\")?;
            }
            if let Some(frame) = &next.meter {
                meter(out, frame)?;
            }
        }
        out.flush()?;
        self.committed = next;
        self.interrupted = false;
        self.invalidated = false;
        Ok(())
    }
}

// The player and sign-in button always have an uninterrupted outer
// right edge, so their second lower-right divider slot is never occupied.
const METER_ID: u32 = 0x56494210;

fn meter(out: &mut impl Write, frame: &MeterFrame) -> io::Result<()> {
    let rect = frame.rect;
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&frame.rgba(), 1);
    let data = STANDARD.encode(compressed);
    // Reuse a single placement between the background and foreground.
    write!(
        out,
        "\x1b[{};{}H\x1b_Ga=T,f=32,o=z,s={},v={},c={},r={},i={METER_ID},p=1,z=-1,C=1,",
        rect.y + 1,
        rect.x + 1,
        MeterFrame::WIDTH,
        frame.pixel_height(),
        rect.width,
        rect.height,
    )?;
    let mut chunks = data.as_bytes().chunks(4096);
    while let Some(bytes) = chunks.next() {
        let more = u8::from(chunks.len() != 0);
        write!(out, "q=2,m={more};")?;
        out.write_all(bytes)?;
        out.write_all(b"\x1b\\")?;
        if more != 0 {
            out.write_all(b"\x1b_G")?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Player,
    Meter,
    Left,
    Right,
    Stacked { shared_bottom: bool },
    Dialog,
    Button,
}

// Sign-in and the player never coexist. Reuse the two idle slot groups so
// cleanup and panic recovery still own exactly the same 64 graphics IDs.
fn slots(frame: Surfaces) -> [(Option<Surface>, Side); 4] {
    let (first, third) = match frame.buttons {
        Some([accept, exit]) => {
            debug_assert!(frame.player.is_none() && frame.info.is_none());
            ((Some(accept), Side::Button), (Some(exit), Side::Button))
        }
        None => {
            let side = match frame.info {
                Some(info) if !info.has_handle => Side::Stacked {
                    shared_bottom: frame.player.is_some_and(|p| p.rect.intersects(info.rect)),
                },
                _ => Side::Right,
            };
            let player = if frame.meter.is_some() {
                Side::Meter
            } else {
                Side::Player
            };
            ((frame.player, player), (frame.info, side))
        }
    };
    [
        first,
        (frame.browse, Side::Left),
        third,
        (frame.dialog, Side::Dialog),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Piece {
    rect: Rect,
    x: i8,
    y: i8,
}

// One stable slot per corner and edge. A dialog can bisect a straight
// strip, so keep a second slot for the exposed part on its far side.
fn pieces(surface: Option<Surface>, side: Side, dialog: Rect) -> [Option<Piece>; 16] {
    let mut result = [None; 16];
    let Some(s) = surface else { return result };
    let r = s.rect;
    let mut add = |slot: usize, rect: Rect, x, y| {
        if rect.is_empty() {
            return;
        }
        let piece = |rect| Some(Piece { rect, x, y });
        if matches!(side, Side::Dialog | Side::Button) || !rect.intersects(dialog) {
            result[slot] = piece(rect);
            return;
        }
        // Corner tiles cannot be stretched to a partial cell span.
        if x != 0 && y != 0 {
            return;
        }
        let cut = rect.intersection(dialog);
        let (first, last) = if y == 0 {
            (
                Rect::new(rect.x, rect.y, 1, cut.y - rect.y),
                Rect::new(rect.x, cut.bottom(), 1, rect.bottom() - cut.bottom()),
            )
        } else {
            (
                Rect::new(rect.x, rect.y, cut.x - rect.x, 1),
                Rect::new(cut.right(), rect.y, rect.right() - cut.right(), 1),
            )
        };
        result[slot] = piece(first).filter(|p| !p.rect.is_empty());
        result[slot + 1] = piece(last).filter(|p| !p.rect.is_empty());
    };
    let left = side != Side::Right;
    let right = side != Side::Left;
    // Each edge owns four IDs. The horizontal edges end with two corner tiles.
    for (slot, rule, y) in [(0, s.top_rule, 1), (4, s.bottom_rule, -1)] {
        // Stacked Info leaves the tab row and any shared playback row to text
        // or to the adjacent player, including the two corner cells.
        if let Side::Stacked { shared_bottom } = side
            && (y == 1 || shared_bottom)
        {
            continue;
        }
        let row = if y == 1 { r.y } else { r.bottom() - 1 };
        let start = r.x + if left { 2 } else { 1 };
        let end = r.right() - if right { 2 } else { 1 };
        add(
            slot,
            Rect::new(start, row, end - start, 1).intersection(rule),
            0,
            y,
        );
        add(slot + 2, Rect::new(r.x, row, start - r.x, 1), 1, y);
        add(slot + 3, Rect::new(end, row, r.right() - end, 1), -1, y);
    }
    for (slot, col, x, outer) in [(8, r.x, 1, left), (12, r.right() - 1, -1, right)] {
        if !s.has_handle || outer {
            add(slot, Rect::new(col, r.y + 1, 1, r.height - 2), x, 0);
        } else {
            let handle = r.y + (r.height - 1) / 2;
            add(slot, Rect::new(col, r.y + 1, 1, handle - r.y - 1), x, 0);
            add(
                slot + 2,
                Rect::new(col, handle + 1, 1, r.bottom() - handle - 2),
                x,
                0,
            );
        }
    }
    result
}

// Signed distance to the rounded rectangle in a 12×24 reference cell. The
// terminal scales each small tile to its own cell metrics. No frame-sized bitmap.
fn tile(s: Surface, side: Side, x: i8, y: i8) -> (usize, usize, Vec<u8>) {
    let junction = y != 0 && matches!((side, x), (Side::Left, -1) | (Side::Right, 1));
    let width = if x == 0 {
        1
    } else if y == 0 || junction {
        12
    } else {
        24
    };
    let height = if y == 0 { 1 } else { 24 };
    let channels = if side == Side::Meter { 4 } else { 3 };
    let mut pixels = Vec::with_capacity(width * height * channels);
    let distance = |pos: usize, n: usize, direction: i8, inset: f32| match direction {
        0 => 20.,
        1 => pos as f32 + 0.5 - inset,
        _ => (n - pos) as f32 - 0.5 - inset,
    };
    // Only the expanded five-row playbar borrows space from its border
    // cells for padding. Keep the compact outline aligned with the text.
    let inset = if matches!(side, Side::Player | Side::Meter) && s.rect.height == 5 {
        0.7
    } else {
        12.
    };
    for row in 0..height {
        let dy = distance(row, height, y, inset);
        for col in 0..width {
            let dx = distance(col, width, x, 6.);
            // A sidebar's inner corners meet the main frame in a T.
            let d = if junction {
                if dy <= 0. { dy } else { dx.clamp(-dy, dy) }
            } else {
                let radius = if side == Side::Button { 6.0 } else { 10.5 };
                radius - (radius - dx).max(0.).hypot((radius - dy).max(0.))
            };
            let base = if d > 0. { s.inside } else { s.outside };
            let coverage = (1.15 - d.abs()).clamp(0., 1.);
            // The stroke and exterior mask the meter, while the interior
            // lets it show all the way to the rounded border.
            if side == Side::Meter && d > 0. {
                pixels.extend_from_slice(&s.stroke);
                pixels.push((coverage * 255.).round() as u8);
                continue;
            }
            for (bg, line) in base.into_iter().zip(s.stroke) {
                pixels.push((bg as f32 + (line as f32 - bg as f32) * coverage).round() as u8);
            }
            if side == Side::Meter {
                pixels.push(255);
            }
        }
    }
    (width, height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn meter_round_trips_below_text_and_releases_its_placement() -> io::Result<()> {
        use vibes::{
            app::App,
            playback::{Levels, MeterStyle, Status, Update},
            ui,
        };
        let mut a = App::local(vec!["Track".into()], true, false);
        a.config.ui.theme = vibes::config::Theme::Rose;
        a.resize(120, 35);
        a.player.effects.meter = MeterStyle::Echo;
        let intent = a.player.intent();
        for i in 0..32 {
            a.player.apply(Update {
                levels: Some(Levels {
                    millis: i * 100,
                    bands: [72 + (i % 23) as u8, 76, 52],
                }),
                generation: intent.generation,
                seek: intent.seek,
                status: Status::Playing,
                seconds: i / 10,
                duration: 240,
            });
        }
        let mut buf = ratatui::buffer::Buffer::empty(Rect::new(0, 0, a.width, a.height));
        let frame = ui::render_frame(&mut buf, &a, false, &mut Default::default(), true);
        let mut edges = Edges::default();
        let mut out = vec![];
        edges.update(&mut out, frame)?;
        let commands = String::from_utf8(out).unwrap();
        let (_, payload) = commands
            .split_once(&format!("i={METER_ID},p=1,z=-1,C=1,"))
            .unwrap();
        let mut encoded = String::new();
        for command in payload.split_terminator("\x1b\\") {
            let (flags, data) = command.split_once(';').unwrap();
            assert!(data.len() <= 4096);
            if flags.ends_with("m=1") {
                assert_eq!(data.len(), 4096);
            }
            encoded.push_str(data);
        }
        assert!(payload.contains("m=0;"));
        let raw = STANDARD.decode(encoded).unwrap();
        assert_eq!(
            miniz_oxide::inflate::decompress_to_vec_zlib(&raw).unwrap(),
            frame.meter.unwrap().rgba()
        );
        let mut out = vec![];
        edges.update(&mut out, frame)?;
        assert!(out.is_empty());
        edges.invalidate();
        edges.update(&mut out, frame)?;
        assert!(String::from_utf8_lossy(&out).contains("z=-1,"));
        out.clear();
        edges.update(
            &mut out,
            Surfaces {
                meter: None,
                ..frame
            },
        )?;
        let restored = String::from_utf8(out).unwrap();
        assert!(restored.ends_with(&format!("\x1b_Ga=d,d=I,i={METER_ID},q=2\x1b\\")));
        assert_eq!(restored.matches("a=T,f=24,").count(), 8);
        assert!(!restored.contains("f=32,"));
        Ok(())
    }

    struct InterruptedWrite {
        remaining: usize,
        fail_flush: bool,
    }

    impl Write for InterruptedWrite {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let n = data.len().min(self.remaining).min(7);
            self.remaining -= n;
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            if self.fail_flush {
                Err(io::ErrorKind::BrokenPipe.into())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn short_writes_and_failed_flush_never_commit_a_partial_frame() {
        let mut app = vibes::app::App::default();
        app.config.ui.theme = vibes::config::Theme::Rose;
        let mut buf = ratatui::buffer::Buffer::empty(Rect::new(0, 0, app.width, app.height));
        let frame = vibes::ui::render_into(&mut buf, &app, false, &mut Default::default());
        let mut full = vec![];
        Edges::default().update(&mut full, frame).unwrap();
        assert!(full.len() > 100);
        for remaining in [0, 5, 21, 100, full.len() - 1, full.len()] {
            let mut edges = Edges::default();
            let mut broken = InterruptedWrite {
                remaining,
                fail_flush: true,
            };
            assert!(edges.update(&mut broken, frame).is_err());
            assert_eq!(edges.committed, Surfaces::default());
            let mut recovery = Vec::new();
            edges.update(&mut recovery, frame).unwrap();
            assert!(recovery.ends_with(&full));
            assert_eq!(
                String::from_utf8_lossy(&recovery)
                    .matches("Ga=d,d=I,i=")
                    .count(),
                64
            );
            let mut failed_delete = InterruptedWrite {
                remaining: 4,
                fail_flush: false,
            };
            assert!(
                edges
                    .update(&mut failed_delete, Surfaces::default())
                    .is_err()
            );
            assert_eq!(edges.committed, frame);
            let mut cleanup = Vec::new();
            edges.update(&mut cleanup, Surfaces::default()).unwrap();
            assert_eq!(
                String::from_utf8_lossy(&cleanup)
                    .matches("Ga=d,d=I,i=")
                    .count(),
                64
            );
        }
    }

    // Replay the actual wire instructions. A descriptor alone can't detect a
    // missing delete or a strip painted over the modal's title or close button.
    #[derive(Default)]
    struct Display {
        writer: Edges,
        live: BTreeMap<u32, Rect>,
    }

    impl Display {
        fn present(&mut self, frame: Surfaces) {
            let mut out = Vec::new();
            // After a resize the emulator may have dropped every placement.
            // Each previously live ID must be explicitly retired before reuse.
            let mut stale = BTreeSet::new();
            if self.writer.invalidated {
                stale.extend(self.live.keys().copied());
            }
            let unchanged = !self.writer.invalidated && self.writer.committed == frame;
            self.writer.update(&mut out, frame).unwrap();
            if unchanged {
                assert!(out.is_empty());
            }
            for command in std::str::from_utf8(&out)
                .unwrap()
                .split_terminator("\x1b\\")
            {
                let (cursor, graphics) = command.split_once("\x1b_G").unwrap();
                let (header, data) = graphics.split_once(';').unwrap_or((graphics, ""));
                let fields: BTreeMap<_, _> = header
                    .split(',')
                    .map(|s| s.split_once('=').unwrap())
                    .collect();
                let id = fields["i"].parse::<u32>().unwrap();
                assert!((0x56494201..=0x56494240).contains(&id));
                if fields["a"] == "d" {
                    assert_eq!(fields["d"], "I");
                    assert!(self.live.remove(&id).is_some(), "orphan delete {id}");
                    stale.remove(&id);
                    continue;
                }
                assert_eq!((fields["a"], fields["f"]), ("T", "24"));
                let (y, x) = cursor
                    .strip_prefix("\x1b[")
                    .unwrap()
                    .strip_suffix('H')
                    .unwrap()
                    .split_once(';')
                    .unwrap();
                let number = |name: &str| fields[name].parse::<u16>().unwrap();
                let rect = Rect::new(
                    x.parse::<u16>().unwrap() - 1,
                    y.parse::<u16>().unwrap() - 1,
                    number("c"),
                    number("r"),
                );
                let rgb = STANDARD.decode(data).unwrap();
                assert_eq!(
                    rgb.len(),
                    3 * usize::from(number("s")) * usize::from(number("v"))
                );
                assert!(!rect.is_empty() && !rgb.is_empty());
                assert!(self.live.insert(id, rect).is_none(), "missing delete {id}");
            }
            assert!(stale.is_empty(), "reused discarded tiles {stale:?}");
            let mut occupied = BTreeSet::new();
            let buttons = frame.buttons;
            let panels = [
                frame.player.or(buttons.map(|b| b[0])),
                frame.browse,
                frame.info.or(buttons.map(|b| b[1])),
                frame.dialog,
            ];
            for (index, panel) in panels.into_iter().enumerate() {
                let mut actual = BTreeSet::new();
                for (&id, rect) in &self.live {
                    if (id - 0x56494201) / 16 == index as u32 {
                        for p in rect.positions() {
                            assert!(occupied.insert((p.x, p.y)), "overlap at {p:?}");
                            actual.insert((p.x, p.y));
                        }
                    }
                }
                // Independent cell mask. The inner side of a rail has a
                // one-cell junction and a gap in its vertical line for the handle.
                let mut expected = BTreeSet::new();
                if let Some(s) = panel {
                    let r = s.rect;
                    let button = buttons.is_some() && matches!(index, 0 | 2);
                    let cut = frame
                        .dialog
                        .filter(|_| index != 3 && !button)
                        .map(|d| d.rect)
                        .unwrap_or_default();
                    let handle = r.y + (r.height - 1) / 2;
                    let stacked = !button && index == 2 && !s.has_handle;
                    for p in r.positions().filter(|p| !cut.contains(*p)) {
                        if stacked
                            && (p.y == r.top()
                                || frame.player.is_some_and(|bar| bar.rect.contains(p)))
                        {
                            continue;
                        }
                        let left = p.x == r.left();
                        let right = p.x + 1 == r.right();
                        let edge = if p.y == r.top() || p.y + 1 == r.bottom() {
                            let corner = if (index != 2 || button || stacked) && p.x < r.x + 2 {
                                Some(Rect::new(r.x, p.y, 2, 1))
                            } else if index != 1 && p.x >= r.right() - 2 {
                                Some(Rect::new(r.right() - 2, p.y, 2, 1))
                            } else {
                                None
                            };
                            match corner {
                                Some(tile) => !tile.intersects(cut),
                                None => {
                                    left || right
                                        || s.top_rule.contains(p)
                                        || s.bottom_rule.contains(p)
                                }
                            }
                        } else {
                            (left && (index != 2 || !s.has_handle || p.y != handle))
                                || (right && (index != 1 || !s.has_handle || p.y != handle))
                        };
                        if edge {
                            expected.insert((p.x, p.y));
                        }
                    }
                }
                assert_eq!(actual, expected, "panel {index}");
            }
        }
    }

    #[test]
    fn stacked_edges_leave_tabs_handles_and_shared_playback_rows_uncovered() {
        use ratatui::buffer::Buffer;
        use vibes::{app::App, ui};
        let mut app = App::default();
        app.config.ui.theme = vibes::config::Theme::Rose;
        let mut display = Display::default();
        for (w, h) in [
            (66, 41),
            (52, 41),
            (40, 22),
            (40, 21),
            (40, 16),
            (40, 15),
            (40, 10),
            (39, 41),
            (30, 10),
            (80, 24),
        ] {
            app.resize(w, h);
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            let frame = ui::render_into(&mut buf, &app, false, &mut Default::default());
            let panel = frame.info.unwrap();
            assert_eq!(frame.player.is_some(), h >= 16);
            assert_eq!(panel.has_handle, app.split());
            if !app.split() {
                let r = panel.rect;
                assert_eq!(buf[(r.right() - 1, r.y)].symbol(), ">");
                assert!(
                    r.rows()
                        .next()
                        .unwrap()
                        .positions()
                        .all(|p| buf[p].bg == buf[(0, 0)].bg)
                );
                for x in [r.left(), r.right() - 1] {
                    assert_eq!(buf[(x, r.bottom() - 1)].bg, buf[(0, 0)].bg);
                }
            }
            display.writer.invalidate();
            display.present(frame);
            display.present(frame);
            if w == 52 {
                use crossterm::event::KeyCode;
                app.input(KeyCode::Char('a').into(), 0);
                let mut buf = Buffer::empty(buf.area);
                let browse = ui::render_into(&mut buf, &app, false, &mut Default::default());
                let bar = browse.player.unwrap();
                assert!(bar.top_rule.is_empty());
                assert!(
                    bar.rect
                        .rows()
                        .next()
                        .unwrap()
                        .positions()
                        .any(|p| buf[p].symbol() == "┴")
                );
                display.present(browse);
                app.input(KeyCode::Char('d').into(), 0);
            }
        }
        display.present(Surfaces::default());
    }

    #[test]
    fn sign_in_keeps_the_logo_divider_and_both_ribbon_corners_on_resize() {
        use vibes::{
            config::Config,
            ui::startup::{self, Access, Stage},
        };
        let mut config = Config::default();
        config.ui.theme = vibes::config::Theme::Rose;
        let access = Access {
            personal: false,
            private_audio: true,
            comments: true,
            cache: true,
            remember: false,
        };
        let mut display = Display::default();
        for (w, h) in [
            (127, 35),
            (93, 35),
            (94, 35),
            (94, 35),
            (123, 36),
            (112, 24),
            (40, 20),
            (60, 16),
            (80, 24),
            (127, 35),
        ] {
            let mut buf = ratatui::buffer::Buffer::empty(Rect::new(0, 0, w, h));
            let frame = startup::draw(
                &mut buf,
                &config,
                false,
                true,
                access,
                Stage::Consent { expired: false },
                &Default::default(),
            )
            .unwrap()
            .surfaces;
            display.writer.invalidate();
            display.present(frame);
            display.present(frame);
            if let Some(logo) = frame.browse {
                assert!(!logo.has_handle);
            }
            let panel = frame.dialog.unwrap();
            let ribbon = panel.rect;
            let [accept, exit] = frame.buttons.unwrap();
            assert_ne!(accept.inside, panel.inside);
            for button in [accept, exit] {
                assert_eq!(button.outside, panel.inside);
                for (x, y) in [(1, 0), (0, 1), (1, 1)] {
                    let (_, _, pixels) = tile(button, Side::Button, x, y);
                    assert!(pixels.starts_with(&button.outside));
                    assert!(pixels.ends_with(&button.inside));
                }
            }
            for x in [ribbon.x, ribbon.right() - 2] {
                let corner = Rect::new(x, ribbon.bottom() - 1, 2, 1);
                assert!(display.live.values().any(|r| *r == corner));
            }
        }
        display.present(Surfaces::default());
        assert!(display.live.is_empty());
    }

    #[test]
    fn search_lifecycle_preserves_exposed_edges() {
        use crossterm::event::{
            KeyCode::{self, Char, Enter, Esc},
            KeyEvent, KeyModifiers,
        };
        use ratatui::buffer::Buffer;
        use vibes::{
            app::{
                App,
                music::{CatalogQuery, MusicPage, MusicRequest, MusicRow},
            },
            provider::Item,
            ui,
        };
        let render = |app: &App| {
            let mut buf = Buffer::empty(Rect::new(0, 0, app.width, app.height));
            ui::render_into(&mut buf, app, false, &mut Default::default())
        };
        let press = |app: &mut App, key: KeyCode| {
            app.input(key.into(), 0);
            app.resolve_pending();
        };
        let mut app = App::music(Default::default(), true);
        app.config.ui.theme = vibes::config::Theme::Rose;
        app.resize(119, 41);
        app.show_music(
            MusicPage {
                key: Some(1),
                collection: Some(0),
                rows: vec![MusicRow {
                    song_key: None,
                    item: Item::Track(11),
                    title: "Test".into(),
                    channel: None,
                    duration: None,
                    available: true,
                }],
                ..Default::default()
            }
            .into(),
        );
        let mut display = Display::default();
        let base = render(&app);
        assert!(base.browse.is_some() && base.info.is_some() && base.player.is_some());
        display.present(base);
        for (pinned, submit) in [(true, false), (true, true), (false, false), (false, true)] {
            app.pins.browse = pinned;
            let base = render(&app);
            display.present(base);
            app.input(KeyEvent::new(Char(' '), KeyModifiers::CONTROL), 0);
            let search = render(&app);
            assert!(search.dialog.is_some());
            assert_eq!(
                Surfaces {
                    dialog: None,
                    ..search
                },
                base
            );
            display.present(search);
            app.paste("Seaside");
            let typed = render(&app);
            assert_eq!(typed, search);
            display.present(typed);
            display.present(render(&app));
            if submit {
                press(&mut app, Enter);
                assert_eq!(
                    app.take_music_request(),
                    Some(MusicRequest::Catalog(CatalogQuery::Search(
                        "Seaside".into()
                    )))
                );
                assert!(app.take_music_request().is_none());
            } else {
                app.resize(80, 24);
                let compact = render(&app);
                assert!(compact.dialog.is_some());
                assert!(compact.browse.is_none());
                assert!(compact.info.is_some());
                display.present(compact);
                press(&mut app, Esc);
                display.present(render(&app));
                app.resize(119, 41);
            }
            assert_eq!(render(&app), base);
            display.present(base);
        }
        // At 80 columns only one sidebar fits beside the list.
        app.resize(80, 24);
        for pinned in [true, false] {
            app.pins.browse = pinned;
            for key in ['d', 'z', 'b', 'C', 'C', 'd', 'a'] {
                press(&mut app, Char(key));
                let frame = render(&app);
                assert_eq!(frame.info.is_some(), app.visible_context().is_some());
                display.present(frame);
            }
            press(&mut app, Esc);
        }
        app.resize(119, 41);
        display.present(render(&app));
        press(&mut app, Char('?'));
        let help = render(&app);
        assert!(help.dialog.is_some() && help.info.is_none() && help.browse.is_none());
        display.present(help);
        press(&mut app, Esc);
        display.present(render(&app));
        display.present(Surfaces::default());
        assert!(display.live.is_empty());
    }

    fn panel(rect: Rect) -> Surface {
        Surface {
            rect,
            top_rule: rect,
            bottom_rule: rect,
            has_handle: true,
            inside: [64, 32, 32],
            outside: [32, 16, 16],
            stroke: [96, 48, 48],
        }
    }

    #[test]
    fn edges_are_cached_repainted_on_resize_and_removed_when_hidden() -> io::Result<()> {
        let mut edges = Edges::default();
        let mut screen = Surfaces {
            player: Some(panel(Rect::new(1, 25, 118, 5))),
            browse: Some(panel(Rect::new(1, 3, 18, 21))),
            ..Default::default()
        };
        let mut draw = |next| -> io::Result<(usize, usize)> {
            let mut out = Vec::new();
            edges.update(&mut out, next)?;
            let commands = String::from_utf8_lossy(&out);
            let sent = commands.matches("_Ga=T,").count();
            let removed = commands.matches("_Ga=d,d=I,").count();
            if sent + removed == 0 {
                assert!(out.is_empty());
            }
            Ok((sent, removed))
        };
        assert_eq!(draw(screen)?, (17, 0));
        assert_eq!(draw(screen)?, (0, 0));
        screen.player = Some(panel(Rect::new(1, 25, 119, 5)));
        assert_eq!(draw(screen)?, (17, 17));
        screen.browse = None;
        assert_eq!(draw(screen)?, (0, 9));
        assert_eq!(draw(Surfaces::default())?, (0, 8));
        Ok(())
    }

    #[test]
    fn dialogs_clip_only_the_covered_part_of_each_sidebar() {
        let s = panel(Rect::new(1, 3, 18, 22));
        for side in [Side::Left, Side::Right] {
            let cells = |dialog| {
                let mut covered = std::collections::BTreeSet::new();
                for p in pieces(Some(s), side, dialog).into_iter().flatten() {
                    for cell in p.rect.positions() {
                        assert!(covered.insert((cell.x, cell.y)));
                    }
                }
                covered
            };
            let all = cells(Rect::default());
            for dialog in [
                Rect::new(8, 10, 64, 5),
                Rect::new(8, 2, 64, 26),
                Rect::new(0, 3, 10, 22),
                Rect::new(6, 3, 5, 6),
            ] {
                let mut visible = all.clone();
                visible.retain(|&xy| !dialog.contains(xy.into()));
                assert_eq!(cells(dialog), visible);
            }
        }
    }

    #[test]
    fn meter_edges_mask_the_exterior_and_expose_the_inner_padding() {
        for height in [4, 5] {
            let s = panel(Rect::new(1, 27, 118, height));
            let (_, _, top) = tile(s, Side::Meter, 0, 1);
            let (_, _, bottom) = tile(s, Side::Meter, 0, -1);
            assert!(top.chunks_exact(4).eq(bottom.chunks_exact(4).rev()));
            assert_eq!(top[3], 255);
            assert_eq!(top.last(), Some(&0));
            let (_, _, corner) = tile(s, Side::Meter, 1, 1);
            assert_eq!(&corner[..3], &s.outside);
            assert_eq!(corner[3], 255);
            assert_eq!(corner.last(), Some(&0));
        }
    }

    #[test]
    fn corners_keep_outer_pixels_clear_and_both_sidebar_handles_exposed() -> io::Result<()> {
        let s = panel(Rect::new(1, 3, 18, 22));
        let (_, _, pixels) = tile(s, Side::Player, 1, 1);
        assert_eq!(&pixels[..3], &s.outside);
        assert_eq!(&pixels[pixels.len() - 3..], &s.inside);
        let (_, _, opposite) = tile(s, Side::Player, -1, -1);
        assert!(pixels.chunks_exact(3).eq(opposite.chunks_exact(3).rev()));
        for (side, x) in [(Side::Left, 18), (Side::Right, 1)] {
            for Piece { rect, .. } in pieces(Some(s), side, Rect::default()).into_iter().flatten() {
                assert!(!rect.contains((x, 13).into()));
                assert_eq!(rect.intersection(s.rect), rect);
            }
        }
        Ok(())
    }
}
