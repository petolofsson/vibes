# Resizing vibes

## Selected minimal frames · B · Edge tabs

[Try the original B in the resize lab](docs/previews/resizing/index.html#B). This link opens Lyrics at 41×30 with eight tracks and eight Info rows. The tabs sit on the middle frame. The compact playbar keeps the song title between the controls and volume, with the timeline above. Use Reset to return to the wide layout. During normal resizing a pin alone leaves the stack closed.

The owner confirmed [original B](docs/previews/minimal/index.html#B) after reviewing the variants. The lab reduces gaps and padding as height falls. At 40×10 it keeps one track, the tabs, two Info rows and the framed playbar.

## Edge tab variants

[Compare B1, B2 and B3](docs/previews/minimal/index.html#variants) or view the [lyrics](docs/previews/minimal/variants-lyrics.png) and [comments](docs/previews/minimal/variants-comments.png) screenshots. Choose a heading for a single design. Original B restores the previous design at the same size and reading position.

| Variant | Spacing and playback | Visible rows at 41×30 |
|---|---|---|
| [B1 · Close fit](docs/previews/minimal/index.html#B1) | Reduce the gaps between frames. | 9 tracks, 9 Info rows |
| [B2 · Wide margins](docs/previews/minimal/index.html#B2) | Inset the text and leave a row between timeline and controls when height allows. | 7 tracks, 8 Info rows |
| [B3 · Song title](docs/previews/minimal/index.html#B3) | Put the title and artist on the playbar border. Keep controls on one line and show volume as a percentage alone below 46 columns. | 8 tracks, 9 Info rows |

The track marker shows playback state. Red `II` means paused and green `▶` means playing. The playbar button shows the available action. The previews use the two ASCII letters from the [plain playbar](src/ui/playbar.rs). The browser fits them into one icon space. A terminal needs two cells for those letters.

## Minimal borders and padding

[Compare three interactive designs](docs/previews/minimal/index.html) or open the [lyrics](docs/previews/minimal/lyrics.png) and [comments](docs/previews/minimal/comments.png) screenshots. All three keep the selected even split. The letters here refer only to the frame designs. The comparison starts with Info open at 41×30, the estimated size of the reference.

| Design | Treatment | Visible rows at 41×30 |
|---|---|---|
| [A · Nested](docs/previews/minimal/index.html#A) | Inset both rounded panels inside the original frame. | 9 tracks, 9 Info rows |
| [B · Edge tabs](docs/previews/minimal/index.html#B) | Align the three frames and set the tabs into the top border of Info. | 8 tracks, 8 Info rows |
| [C · Spaced](docs/previews/minimal/index.html#C) | Separate the tabs from the text with a rule. Leave a blank row between the timeline and controls when height allows. | 7 tracks, 7 Info rows |

Click a heading to try one design. Play preview advances the silent clock. In Comments, use W and S to move the reading marker, then switch sizes or designs. At 40×10 the padding contracts to preserve a track, the tabs, two reading rows, playback and hints. A or Esc closes Info and D brings it back. The resize lab uses the original B in Minimal. The native player still uses its existing layout.

## Try the proposed resize model

[Open the resize lab](docs/previews/resizing/index.html). Drag the right edge, bottom edge or gold corner. The sliders and number fields change the simulated terminal in whole cells. The browser scales the preview to fit. The player still follows the [current rules](#current-player).

**Adjust the sidebars.** Drag either vertical divider or its arrow to set a width. Browse takes 16–32 columns and Info takes 39–47. The lab keeps at least 30 columns for the list and restores your widths when there is room. Double-click a divider away from its arrow to reset that side. The choices last until Reset or reload.

**Try the arrows.** Click the arrow on a pinned pane to close and unpin it. Click its edge arrow to reopen and pin it. From the list, A visits Browse outside Minimal and D visits Info. Esc returns to the list without changing either pin. When only one side fits, a temporary visit takes priority until you return to the list.

Start at 120×35 with both sides pinned. At 113 columns Browse collapses first. Info stays beside the list, including at 80×24. With the four-column buffer enabled, Browse returns at 118. If you shrink to 73 first, Info returns at 78, ahead of Browse. Disable the buffer to compare. The stage labels show the ranges for the next resize from the current stage.

| Stage | Columns while shrinking | Columns to return with buffer | When the list has focus |
|---|---:|---:|---|
| Full | 114+ | 118 | Browse, list and Info |
| Reduced | 74–113 | 78 | List and Info |
| Compact | 60–73 | 64 | List. D opens Info below the list. |
| Minimal | 40–59 | 40 | List and compact playbar. D opens B below the list. |

The model budgets four columns for the frame and margins. Browse needs 16, the list needs 53 to show artists and Info needs 39 for its tabs. Each divider takes one column. Full therefore needs `4 + 16 + 1 + 53 + 1 + 39 = 114`. Without Browse, the list and Info fit alongside the artist column at `4 + 53 + 1 + 39 = 97`. At narrower widths the list can drop the artist column. The trial reserves 14 columns for the title and 16 for playback state, track number, duration and spacing. This keeps Info beside the list down to `4 + 30 + 1 + 39 = 74`. Compact reserves 60 columns for the list and playbar. The buffer only delays a return to a wider layout. Below 40 columns or 10 rows, the preview asks for more room and keeps the current selection.

**Height works independently.** Try 160×20. Both sides fit and the playbar shrinks. Outside Minimal, the preview adds the full playbar at 22 rows, margins at 24, column headings at 26 and a gap below the menu at 30. The summary appears at 12 rows and its divider at 20. These are trial thresholds.

**Test continuity.** Select Comments, move down to Mika and press S to move the gold marker through the text. Shrink to 64×24, then 48×19 and 40×10. In Compact and Minimal, focused Info stacks below the list using B. The marked word stays visible as the text wraps. Widen the preview to bring Info back beside the list. Press A or Esc to return to the list. A pin alone leaves the stack closed. To test a moving lyric, select Lyrics and choose Play preview.

In B, reserve space for the frames, padding and a row for the tabs. Of the remaining content rows, give Info half rounded up and the list the rest. The minimum is one track and two Info rows. The preview uses fictional data and a silent clock. The breakpoints, buffer and focus behavior are proposals for review.

## Selected minimal layout · B · Phase 6.1

[Try B alone](docs/previews/stacked/index.html#B). The silent preview starts on the track list. Press D to open Info, then A or Esc to hide it. Click a tab to switch views. These controls demonstrate one possible way to enter the stack.

[Compare three interactive prototypes](docs/previews/stacked/index.html) or open the [lyrics](docs/previews/stacked/lyrics.png) and [comments](docs/previews/stacked/comments.png) comparisons. These studies leave the running player unchanged.

The owner selected **B · Even split** for the fourth stage. It stacks the main list, Info and the compact playbar in that order. Minimal mode is for focused listening. Browse stays collapsed on entry. A saved pin alone never opens Info here. Preserve both pins for larger layouts. The active lyric wraps in gold near the middle of Info. Switching to Comments keeps the selected comment in view as the song advances.

| Study | How the space is shared |
|---|---|
| A · List first | Keep the surrounding lyric lines when possible. Allow up to five Info rows for a comment. |
| **B · Even split** | Give each pane about half the available rows. |
| C · Reading room | Keep a few tracks visible and use the rest for Info. |

Try **Play preview** with Lyrics, then select Comments and move down once to the long comment. Use W and S to move through the text. Switch sizes while reading. The same word stays visible after wrapping changes. At 40×10, all three layouts keep one track, the tabs, two Info rows and the compact player. The examples use fictional data and a silent clock. The sample sizes leave the final breakpoints open.

## Current player

The rules below describe YouTube Music with native playback and both sidebars pinned.

All dimensions are measured in terminal columns × rows.

## 1. Full layout — 160 × 50 and above

```text
┌─────────────────────────────────────────────────────────┐
│                       Top menu                          │
├──────────┬─────────────────────────────┬────────────────┤
│          │ # Title        Artist  Time │                │
│          │                             │                │
│   Left   │                             │     Right      │
│ Sidebar  │          Main view          │    Sidebar     │
│          │                             │                │
│          │                             │                │
├──────────┴─────────────────────────────┴────────────────┤
│                        Playbar                          │
│                                                         │
└─────────────────────────────────────────────────────────┘
  WASD Nav   Space play/pause   Enter Select   ...
```

- Left sidebar occupies 16 columns, expanding up to 32.
- Right sidebar occupies approximately one-third of the available width, between 39 and 47 columns.
- Main view receives all remaining space.
- Full column headings.
- Full playbar with square volume indicators.
- Outer padding enabled.
- All available shortcut hints displayed when they fit.

There is no maximum size. Additional space primarily benefits the main view.

## 2. Shrinking down to 112 × 30

The full layout remains intact.

- Main view becomes narrower.
- Song titles are truncated when necessary.
- The artist column disappears if the main list becomes narrower than 53 columns.
- Shortcut hints progressively disappear as space becomes limited.
- Fewer songs are visible vertically.

Both sidebars remain pinned.

## 3. Below 112 × 30, down to 100 × 24

```text
┌────────────────────────────────────────────┐
│                 Top menu                   │
├────────┬─────────────────────┬─────────────┤
│        │                     │             │
│  Left  │      Main view      │    Right    │
│        │                     │             │
├────────┴─────────────────────┴─────────────┤
│                  Playbar                   │
└────────────────────────────────────────────┘
  WASD Nav   Space play/pause   ...
```

- The dedicated column heading row disappears.
- Both sidebars can still remain pinned.
- The full playbar remains.
- Outer padding remains.
- The main view continues to compress.

## 4. Below 100 columns, down to 80 × 24

```text
┌─────────────────────────────────────┐
│              Top menu               │
├────────┬────────────────────────────┤
│        │                            │
│  Left  │         Main view          │
│        │                            │
├────────┴────────────────────────────┤
│              Playbar                │
└─────────────────────────────────────┘
  WASD Nav   Space play/pause   ...
```

- **Right sidebar collapses.**
- Navigating into it opens it temporarily as an overlay.
- Left sidebar remains pinned.
- Main view reclaims the available space.
- Full playbar and square volume indicators remain.

## 5. Below 80 columns OR 24 rows

```text
┌───────────────────────────────┐
│           Top menu            │
├───────────────────────────────┤
│                               │
│           Main view           │
│                               │
├───────────────────────────────┤
│ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ │
│ ◀  ▶  ▶   Song       VOL 80% │
└───────────────────────────────┘
  WASD Nav   Space play/pause
```

This is the biggest layout transition.

- **Both sidebars collapse.**
- Both become temporary overlays when navigated into.
- Outer padding disappears.
- The separate five-row playbar becomes a compact two-row playbar integrated into the main frame.
- Square volume indicators become a percentage.
- Playback time changes to elapsed and total duration.
- Shortcut hints continue to adapt.

## 6. Below 60 columns

- Volume indicator disappears entirely.
- Mouse wheel volume control over the indicator becomes unavailable.
- Keyboard volume controls remain functional.
- Playback controls become more compact.
- Song titles become increasingly truncated.

## 7. Below 20 rows

- Additional vertical spacing disappears.
- The separator underneath the list summary disappears.
- The secondary information column disappears.
- More space is dedicated to displaying songs.

## 8. Minimum functional size — 40 × 10

```text
┌────────────────────────────┐
│ Top menu                   │
│ Main view                  │
│ Song 1                     │
│ Song 2                     │
│ Song 3                     │
├────────────────────────────┤
│ ━━━━━━━━━━━━━━━━━━━━━━━━━━ │
│ ◀ ▶ ▶  Song                │
└────────────────────────────┘
  WASD Nav   ...
```

This is the smallest supported interactive layout.

## 9. Below 40 columns OR 10 rows

The application enters its minimum-size safety screen.

```text
  vibes

  Enlarge to continue

  Playing: Song title
```

- Normal interaction is suspended.
- Mouse interaction is disabled.
- Playback continues.
- Quit and cancellation remain available.
- Enlarging the terminal restores the interface.

## Summary of breakpoints

| Minimum size | Behaviour |
|---|---|
| 112 × 30 | Full layout with column headings |
| 100 × 24 | Both sidebars, simplified main view |
| 80 × 24 | Left sidebar only, full playbar |
| 60 × 20 | No inline sidebars, compact playbar |
| Below 60 columns | Volume indicator disappears |
| Below 20 rows | Reduced vertical spacing |
| 40 × 10 | Minimum interactive layout |
| Below 40 × 10 | Enlarge-to-continue screen |

## Important behaviour

Width and height are evaluated independently. A terminal measuring **160 × 23** will therefore collapse both sidebars and compress the playbar, despite having plenty of horizontal space.

Pinned sidebars remember their state and automatically return when sufficient space becomes available.

There is also a current inconsistency between providers. Local music and demo mode use different breakpoints.

| Feature | YouTube Music | Local / Demo |
|---|---:|---:|
| Full layout | 112 × 30 | 120 × 35 |
| Left sidebar | 80 × 24 | 120 × 35 |
| Right sidebar | 100 × 24 | 100 × 28 |

The size at which the player enters the minimal layout remains open. In particular, a wide terminal with few rows may still have room for both sidebars.

These are the current implementation rules in [visibility.rs](src/app/visibility.rs), [list.rs](src/ui/list.rs) and [playbar.rs](src/ui/playbar.rs).
