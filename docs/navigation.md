# Interaction rules

Use the [current keybindings](keybindings.md) or press `?` for the active shortcuts. The [layout decisions](decisions/0004-layout.md) trace the changes from the original Columns design.

## Return to the same song

1. Run `vibes --no-config --demo --plain`. Press `g l`, type `/night` and press Enter. Open Night Lines with Enter.
2. Type `5s` to reach Signal Lights. Use Shift+V, `s`, Shift+V to include Twin Rivers. Ctrl+Q previews both tracks in order. Move from Cancel to Confirm with `s` and press Enter.
3. Press `z` to check the five queue entries, then Esc. Shift+L opens Lyrics. Esc returns focus to the list.
4. Esc restores the filtered selection. Enter reopens the album at its first row. Press Esc again and check that the queue still has five tracks. Repeat at 80×24 and 120×35. See the [acceptance test](acceptance.md#canonical-keyboard-test), [offline fixtures](../tests/offline.rs) and [input tests](../tests/input.rs).

## YouTube preview

The [signed-in session](authentication.md) opens Playlists. The header keeps Playlists and Search visible. Use `g p` to return to Playlists. Pausing on an uncached playlist can preload its first 50 songs. Enter opens it. Later batches extend the same scrollable list. Use `/` to filter locally, `i` for details and Esc to restore the previous list and selection.

From the main list, press `a` or use the left edge arrow to reach Browse. Expand Home, Explore or Charts and choose a section. With [signed-in Browse](authentication.md#personalized-music-home), For You replaces Home. Check the bottom status line for channel verification after a fresh load. Click **↻** at the right of the main view header or press `Alt+R` to reload the open section, collection or mix. Refresh keeps the same parent list and leaves playback alone. Under **Mixes**, Top Picks, Radio and Discovery reuse their last successful results in the session.

Click the **Search** field above Browse or select it with Enter to type directly in the sidebar. Ctrl+Space and **Search** in the header always open the popup. Enter submits your query. Esc cancels and restores your position. Long queries scroll within the field.

Enter on a song opens YouTube Music in the browser by default. Esc closes the external player view and leaves the browser running. The opt-in Linux audio preview plays in the main view. Press `d` from the main list to focus Info. Shift+C moves focus between Info and the list. Choose Lyrics, Comments, Related or Queue. Press `z` to reach Queue during in-app playback.

## State and layout

- Keep up to 64 parent views per session. Esc dismisses the active layer or clears a selection before returning to the parent. At the root, Esc leaves the list unchanged. The header chevron appears only when a parent exists. Focus moves one pane at a time between Browse, the main list and Info. Pressing `a` again in Browse or `d` again in Info keeps focus and selection in place. The opposite key returns to the main list. Opening an overlay records its owner, including the owner's selected row. Closing restores it or the nearest visible primary list.
- Key a result by provider, account, entity type and stable occurrence ID. A queue occurrence has a separate ID. Preserve an anchor and a bounded visible page for immediate return. If evicted, reacquire the page and align by ID before painting the cursor. If a row disappeared, choose the next surviving neighbor, then previous, and explain the move. Never silently activate a replacement row.
- Filter the available songs while a signed-in playlist grows. Keep the filter when later batches arrive. In the demo search, a local filter applies to loaded pages. Show loaded count and More when additional pages exist. Sort within loaded results using a stable tie breaker. Restore the unfiltered cursor on clear. Freeze the displayed ordering during a multiselect preview. Changed generation, scope, availability or order invalidates that preview.
- Marks survive sorting and filtering. Range operates on visible rows. Show visible and hidden counts and offer Include all or Visible only before confirmation. In an unfiltered queue use canonical order for moves. If filtered or sorted, offer Show playback order before moving. Never move an invisible neighbor silently.
- Moving into a collapsed sidebar opens it until focus leaves. Click the inward arrow on the frame or divider to pin it. Click the reversed arrow to unpin and hide that side. The two pins are independent. Changing tabs, moving focus and resizing leave them intact.
- In the signed-in player Browse fits beside the list at 80×24 and Info at 100×24. Demo and local playback use 120×35 and 100×28 respectively. Below each threshold, the focused sidebar replaces the list temporarily. A saved pin takes effect again when the pane fits. Measure before the one-cell margin.
- At 60×15 omit art, secondary columns and nonessential hints. Tiny screens prioritize the current action and keyboard exits. Use Esc to cancel an edit and Ctrl+C to request exit. Never confirm obscured changes. No zero-width indexing. Redraw only on visible changes.

| State | Visible text example | Action |
|---|---|---|
| Loading | Loading albums · Esc cancel | Keep existing rows or show skeleton text once. Cancel obsolete work |
| Empty | No matches · Clear filter | Preserve query and restore prior selection on clear |
| Offline | Offline · Showing saved items | Keep permitted local data and queue usable. Retry on request |
| Read failed | Could not load page · Retry | Keep cursor and successful pages, show cooldown on rate limit |
| Write uncertain | Save unconfirmed · Check playlist | Read back before offering another save |
| Unavailable | Track unavailable · Skip or retry | Preserve the entry and avoid retry loops |
| Disabled capability | Lyrics unavailable for this source | Explain why. Keep Esc and playback controls active |

A context pane can be open while the list holds focus. Help lists the active shortcuts. Optional mouse hit areas dispatch the same typed actions. Use the keyboard to mark tracks. Shortcut hints and marks ignore clicks.

### Add to a playlist

Choose **[+ Playlist copy]** when signed in or **[+ Playlist]** in the demo or local player. The keyboard shortcut is `Ctrl+A`. Pick a destination and press Enter to add a single song or Esc to cancel. Review a marked set before confirming. The queue stays intact.

Signed-in additions only affect the copy open in vibes. Press `g p`, open the destination and press End to see new songs in the default order. Duplicate songs are skipped. Quitting discards additions. Your YouTube Music playlists stay unchanged.
