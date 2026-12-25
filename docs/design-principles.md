# UI design principles for Vibes

Vibes is a keyboard-first music player built with Ratatui. A listener should be able to find a song, change what plays next and return to browsing without losing their place. Use these principles when sketching a feature, implementing it or reviewing a change.

## 1. Keep the listener oriented

Make three things easy to distinguish at a glance. **Focus** says where input goes. **Selection** says which item an action affects. **Playback** says what is playing. They can all point to different places.

- Give the focused pane a clear label. Highlight the active row and keep a text cursor in plain and monochrome modes. Give marked songs a separate indicator. Keep the playbar stable as the listener browses.
- Preserve the query, category, scroll position and selected row when returning from an album. Moving through results should leave playback alone.
- Use wording the listener can act on. “1 outside filter” explains why three songs are selected when only two are visible. “1 hidden” leaves the cause unclear.

## 2. Ask only for a decision the listener still needs to make

Choose the smallest interaction that gives the listener enough information to act.

| What does the listener still need to decide? | Use | Example |
| --- | --- | --- |
| Nothing, and the change is easy to reverse | Act immediately and show the result in place | Play next → “Play next: 2” with Undo while safe |
| What to type or find in this pane | An inline field and live results | Filter Queue, then jump to one occurrence |
| Which destination or value to use | One picker with a highlighted choice | Add to playlist → choose a playlist → done |
| Whether to accept a consequence | A short confirmation naming the outcome | Quit the session or revoke access |

One Enter accepts the highlighted choice. Put the intended action first. Esc cancels the current step and restores the previous context. A click on a choice does the same work as accepting it by keyboard.

**Keep the target stable.** Follow the chosen playlist or queue occurrence through a refresh. If it disappears, keep the query, remove the highlight and explain how to choose again. A new row at the same position must never inherit a click. For a group action, check the selected songs and their order again before applying it.

**Protect drafts.** Enter while writing a public comment must never publish it. Show the audience and account, and require a deliberate Submit. Keep permission details readable before enabling consent. If a resize hides a decision, preserve the draft and prevent submission.

Reuse the [inline field](../src/ui/inline.rs) or [dialog](../src/ui/dialog.rs) when the task fits. Give a picker a short title, a line describing what will change, one highlighted row and a visible way to cancel. Name the action in the hint. “Enter Add” tells the listener more than “Enter OK”.

## 3. Make the scope visible before the action

Show what will change, how much will change and where the change will live. Distinguish the session copy of a playlist from a change to an account.

**Keep the target stable.** A listener can hear a song worth saving while marking tracks on another album. Give each task a direct shortcut and a button next to its source. Use one playlist picker. Show the song title and artist or the marked count. Offer a switch only when it would change what gets added. Preserve the chosen destination and filter. If the track ends while the picker is open, keep the original song and label it **Was playing**.

For example, mark three songs and filter the list down to two. The list still says **All 3 marked / 1 outside filter**. Offer **2 matching only** before the edit. Carry that choice into the destination picker. If the selection changes while the picker is open, ask the listener to choose again.

After an edit, show a short result where the listener is already looking. Offer Undo only when the player can still reverse that edit. If a request fails, say what failed and give a useful recovery action. A late response must never replace a newer choice.

## 4. Give space to the task

Let titles and the current action survive compression. Remove decoration and secondary metadata first. Allow quiet space in a tall terminal. An empty area alone is no reason to invent another panel.

- **Width** determines what fits side by side. Move pinned Info below the list when needed. A temporary visit to Browse should leave tracks visible.
- **Height** determines how many rows remain useful. Below 24 rows collapse both sidebars and keep focused Info accessible.
- **Resizing** changes presentation. Preserve pins, focus, drafts and playback. Restore the pane when it fits again.

Use the [resize guide](../vibes-resizing.md) for precise breakpoints and the [layout decisions](decisions/0004-layout.md) for the reasoning.

## 5. Design in terminal cells

Use spacing and alignment to group related information. A frame should identify a distinct area. Let each panel own its border and fill. Keep the outside of rounded corners on the surrounding background.

Use the [shared palette](../src/ui/palette.rs) by meaning. Use `text` for the title a listener is scanning for and `soft` for supporting details. Keep `focus`, `select`, `marked` and `playing` distinct. When the playing song is also selected, its playback marker must still be legible on the highlight.

Measure text in cells, keep grapheme clusters intact and reserve room for actions before truncating a title. Try a long title, 海辺の駅, an accented name and emoji. Use a word, marker or position alongside color. The player should remain understandable in monochrome and with plain controls. Optional graphics and special fonts can refine a complete text frame.

Use [theme roles](themes.md) for waiting, success, recovery and failure. Show the state in words. When playback fails, keep the bound retry action visible alongside the cause. On narrow screens the shortcut can move beside the transport. Keep its click target on the same cells.

## 6. Keep input and drawing in agreement

Use the active key bindings for labels, Help and behavior. Reserve printable keys for typing inside fields. Every visible button needs a matching hit area. A popup owns input until it closes. Resizing must discard obsolete click targets.

In Ratatui, derive the frame and hit areas from the same rectangles. Draw from current state. Handle network requests, time and selection changes outside rendering. A second draw of unchanged state should leave the player unchanged.

## Review a change

1. **Walk the shortest path.** Which decision justifies each extra keypress? Try Enter, Esc and the mouse. Check where focus returns.
2. **Interrupt it.** Resize while typing, cancel a picker, change tracks during an edit and let an old request finish late. Check for an unintended action or a lost draft. Filter a list, refresh it, resize, then act on the visible row. Verify the identity of the song or queue occurrence that receives the action.
3. **Read the smallest frame.** Try 120×35, 64×24 and the 40×20 minimum. Check smaller listening views at 39×41 and 20×10, then grow back. Repeat with plain controls and no color. Check the corners, text clipping and click targets.

For implementation, start with [layout](../src/app/visibility.rs), [rendering](../src/ui.rs), [surfaces](../src/ui/surface.rs), [input](../src/app/input.rs) and [mouse targets](../src/app/mouse.rs). See [keyboard and mouse](keybindings.md) for exact controls and [contributing](../CONTRIBUTING.md) for verification. The [brief](../BRIEF.md) defines requirements and the [roadmap](../ROADMAP.md) records implementation status.
