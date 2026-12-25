# Resizing Vibes

[Open the narrow preview at 39×41](docs/previews/resizing/index.html#narrow). Try the 30×10 and 20×10 presets. Press D at 30 columns to focus Info. Shrink to 29 columns to move through track titles with W and S. Widen to 30 columns to restore Info.

## Selected minimal frames · B · Edge tabs

[Try the original B in the resize lab](docs/previews/resizing/index.html#B). This link opens Lyrics at 41×30 with eight tracks and eight Info rows. The tabs sit on the middle frame. The compact playbar keeps the song title between the controls and volume, with the timeline above. Use Reset to return to the wide layout. Narrow the window to 73 columns and pinned Info moves under the list without a keypress.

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

Click a heading to try one design. Play preview advances the silent clock. In Comments, use W and S to move the reading marker, then switch sizes or designs. At 40×10 the padding contracts to preserve a track, the tabs, two reading rows, playback and hints. A or Esc closes Info and D brings it back. The resize lab uses the original B in Minimal. The terminal uses the same split and tabs.

## Try the resize model

[Open the resize lab](docs/previews/resizing/index.html). Drag the right edge, bottom edge or gold corner. The sliders and number fields change the simulated terminal in whole cells. The browser scales the preview to fit. See the [terminal examples](#current-player) for the corresponding player sizes.

**Adjust the sidebars.** Drag either vertical divider or its arrow to set a width. Browse takes 16–32 columns and Info takes 39–47. The lab reserves 30 columns for the list and restores your widths when there is room. At 30–48 columns, opening Browse leaves 11–29 columns for the list, so track durations disappear to make room for titles. Double-click a divider away from its arrow to reset that side. The lab keeps widths until Reset or reload. The terminal keeps them until you quit.

**Try the arrows.** Click the arrow on a pinned pane to close and unpin it. Click its edge arrow to reopen and pin it. From the list, A visits Browse and D visits Info. Esc returns to the list without changing either pin. When only one side fits, a temporary visit takes priority until you return to the list.

Start at 120×35 with both sides pinned. Keep at least 24 rows for this width comparison. At 113 columns Browse collapses first. Info stays beside the list, including at 80×24. With the four-column buffer enabled, Browse returns at 118. At 73 columns pinned Info moves below the list. It returns to the right at 78, ahead of Browse. Disable the buffer to compare. The stage labels show the ranges for the next resize from the current stage.

| Stage | Columns while shrinking | Columns to return with buffer | When the list has focus |
|---|---:|---:|---|
| Full | 114+ | 118 | Browse, list and Info |
| Reduced | 74–113 | 78 | List and Info |
| Compact | 60–73 | 64 | List above pinned Info. |
| Minimal | 40–59 | 40 | List above pinned Info, then compact playback. |
| Minimal | 30–39 | 30 | Short tabs, elapsed time, transport and song title |
| Minimal | 20–29 | 20 | Track titles, elapsed time, transport and volume |

The model budgets four columns for the frame and margins. Browse needs 16, the list needs 53 to show artists and Info needs 39 for its tabs. Each divider takes one column. Full therefore needs `4 + 16 + 1 + 53 + 1 + 39 = 114`. Without Browse, the list and Info fit alongside the artist column at `4 + 53 + 1 + 39 = 97`. At narrower widths the list can drop the artist column. The player reserves 14 columns for the title and 16 for playback state, track number, duration and spacing. This keeps Info beside the list down to `4 + 30 + 1 + 39 = 74`. Compact reserves 60 columns for the list and playbar. The buffer applies when returning to Compact, Reduced and Full. Within Minimal, tab and playback changes take effect immediately in either direction. Below 20 columns or 10 rows, the preview asks for more room and keeps the current selection.

**Height works independently.** Try 160×20. Below 24 rows both inline sidebars collapse, even in Full. A opens Browse beside the tracks. D from the list opens Info below it. Return to 24 rows and the sidebars come back immediately if the width and pins allow. Outside Minimal the full playbar and margins return at 24 rows, column headings at 26 and a gap below the menu at 30. The summary appears at 12 rows and its divider at 20.

**Test continuity.** Select Comments, move down to Mika and press S to move the gold marker through the text. Shrink to 64×24, then 48×19 and 40×10. In Compact and Minimal, focused Info stacks below the list using B. The marked word stays visible as the text wraps. Widen the preview to bring Info back beside the list. Press A or Esc to return to the list. Pinned Info stays visible. Click its outward arrow to close it. To test a moving lyric, select Lyrics and choose Play preview.

In B, reserve space for the frames, padding and a row for the tabs. Of the remaining content rows, give Info half rounded up and the list the rest. The minimum is one track and two Info rows. The preview uses fictional data and a silent clock. The terminal always uses the four-column return buffer.

## Selected minimal layout · B · Phase 6.1

[Try B alone](docs/previews/stacked/index.html#B). The silent preview starts on the track list. Press D to open Info, then A or Esc to hide it. Click a tab to switch views. This earlier study shows how the terminal behaves with Info unpinned.

[Compare three interactive prototypes](docs/previews/stacked/index.html) or open the [lyrics](docs/previews/stacked/lyrics.png) and [comments](docs/previews/stacked/comments.png) comparisons. These studies compare the earlier alternatives.

The owner selected **B · Even split** for the fourth stage. It stacks the main list, Info and the compact playbar in that order. Minimal mode is for focused listening. Browse stays collapsed on entry. The current player moves pinned Info below the list on entry and restores the sidebars as space allows. The active lyric wraps in gold near the middle of Info. Switching to Comments keeps the selected comment in view as the song advances.

| Study | How the space is shared |
|---|---|
| A · List first | Keep the surrounding lyric lines when possible. Allow up to five Info rows for a comment. |
| **B · Even split** | Give each pane about half the available rows. |
| C · Reading room | Keep a few tracks visible and use the rest for Info. |

Try **Play preview** with Lyrics, then select Comments and move down once to the long comment. Use W and S to move through the text. Switch sizes while reading. The same word stays visible after wrapping changes. At 40×10, all three layouts keep one track, the tabs, two Info rows and the compact player. The examples use fictional data and a silent clock. The [resize lab](docs/previews/resizing/index.html) includes the final thresholds.

## Current player

Run `./target/release/vibes --no-config --demo` from the checkout. Leave the list focused and reduce the width from 74 to 73 columns. Lyrics moves below the tracks automatically. Press D to focus Info, then A or Esc to return to the list. The table assumes default padding, both sides pinned and a shrinking window. Sizes are columns × rows.

| Size | With list focus | With Info focus |
|---|---|---|
| 120×35 | Browse, list and Info | Info stays on the right |
| 80×24 | List and Info | Info stays on the right |
| 160×23 | List with compact playback | Info stacks below the list |
| 64×24 | Four tracks and four Info rows | Same split |
| 41×30 | Eight tracks and eight Info rows | Same split |
| 40×10 | One track, tabs and two Info rows | Same split |
| 39×41 | Thirteen tracks and fourteen Info rows | Same split with short tabs |
| 30×10 | One track, short tabs and two Info rows | Same split |
| 20×10 | Four track titles and playback | List takes focus until 30 columns |
| Under 20 columns or 10 rows | Resize prompt | Resize prompt with selection retained |

In Reduced, A temporarily replaces Info with Browse. D returns to the list and restores pinned Info. When Info is unpinned, Browse can remain beside the list. From 30 columns, press A to open Browse on the left. It temporarily hides stacked Info. Browse uses 16 columns at 40×10 and 30×10, leaving 21 and 11 columns for the tracks respectively. The playbar remains visible. Click a track or press D or Esc to return to the list. Neither resizing nor moving focus changes a saved pin.

When space is tight, adjacent frames share a border and the timeline can sit on the playbar’s top edge. Adding height can reduce the reading area when controls return. At 64×23 each pane has seven rows. At 64×24 the full playbar and margins return, leaving four rows each.

The current [playbar](docs/decisions/0004-layout.md#phase-61--repeat-and-shuffle--2026-12-21) groups Repeat and Shuffle three cells after volume. When space runs out, both icons disappear together. Ctrl+U and Ctrl+X still work. Widen the terminal to see the current states and hover for shortcuts. Earlier previews show the layout before this change.

The demo, local playback and YouTube Music use the same [layout rules](src/app/visibility.rs). Browser playback keeps its external player control. See the [terminal snapshots](tests/snapshots) and [sidebar preferences](docs/configuration.md#sidebar-preferences).
