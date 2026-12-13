# Interaction rules

Use the [current keybindings](keybindings.md) or press `?` for the active shortcuts. The [layout decisions](decisions/0004-layout.md) trace the changes from the original Columns design.

## Return to the same song

1. Run `vibes --no-config --demo --plain`. Press `g l`, type `/night` and press Enter. Open Night Lines with Enter.
2. Type `5s` to reach Signal Lights. Use Shift+V, `s`, Shift+V to include Twin Rivers. Ctrl+A previews both tracks in order. Move from Cancel to Confirm with `s` and press Enter.
3. Press `z` to check the five queue entries, then Esc. Shift+L opens Lyrics. Esc returns focus to the list.
4. Backspace restores the filtered selection. Alt+Right returns to the same album row without appending again. Repeat at 80×24 and 120×35. See the [acceptance test](acceptance.md#canonical-keyboard-test), [offline fixtures](../tests/offline.rs) and [input tests](../tests/input.rs).

## YouTube preview

The [signed-in session](authentication.md) opens Playlists. The header keeps Playlists and Search songs visible. Use `g p` to return to Playlists. Pausing on an uncached playlist can preload its first 50 songs. Enter opens it. Later batches extend the same scrollable list. Use `/` or `f` to filter locally, `i` for details and Backspace to restore the previous list and selection.

From the main list, press `a` or use the left edge arrow to reach Browse. Expand Home, Explore or Charts and choose a public section. The group's Refresh row requests fresh sections. Search songs sends an explicit catalog query. Top Picks, Radio and Discovery reuse their last successful mixes in the session.

Enter on a song opens YouTube Music in the browser by default. Esc closes the external player view and leaves the browser running. The opt-in Linux audio preview plays in the main view. The right edge arrow or Shift+C toggles Info. Choose Lyrics, Comments, Related or Queue. Press `z` to reach Queue during in-app playback.

## State and layout

- Maintain at most 64 back/forward entries per session. Pushing a new route after Back clears Forward. Closing a layer never pushes history. Pane focus cycles in visual order and skips hidden or disabled panes. Opening an overlay records its owner, including the owner's selected row. Closing restores it or the nearest visible primary list.
- Key a result by provider, account, entity type and stable occurrence ID. A queue occurrence has a separate ID. Preserve an anchor and a bounded visible page for immediate return. If evicted, reacquire the page and align by ID before painting the cursor. If a row disappeared, choose the next surviving neighbor, then previous, and explain the move. Never silently activate a replacement row.
- Filter the available songs while a signed-in playlist grows. Keep the filter when later batches arrive. In the demo search, a local filter applies to loaded pages. Show loaded count and More when additional pages exist. Sort within loaded results using a stable tie breaker. Restore the unfiltered cursor on clear. Freeze the displayed ordering during a multiselect preview. Changed generation, scope, availability or order invalidates that preview.
- Marks survive sorting and filtering. Range operates on visible rows. Show visible and hidden counts and offer Include all or Visible only before confirmation. In an unfiltered queue use canonical order for moves. If filtered or sorted, offer Show playback order before moving. Never move an invisible neighbor silently.
- At 120×35 and above show navigation beside the primary list. At 100×28 and above, lyrics or queue can share the screen with the list. Click the divider arrow or press Shift+C to expand the list and use the same control to restore the previous side pane. The player measures these thresholds before applying its one-cell margin. At 80×24 collapse navigation and open context as a temporary full-pane layer. During resize retain the same owner, cursor and layer. Keep a single interaction target.
- At 60×15 omit art, secondary columns and nonessential hints. Tiny screens prioritize the current action and keyboard exits. Use Esc to cancel an edit and Ctrl+C to request exit. Never confirm obscured changes. No zero-width indexing. Redraw only on visible changes.

| State | Visible text example | Action |
|---|---|---|
| Loading | Loading albums · Esc cancel | Keep existing rows or show skeleton text once. Cancel obsolete work |
| Empty | No matches · Clear filter | Preserve query and restore prior selection on clear |
| Offline | Offline · Showing saved items | Keep permitted local data and queue usable. Retry on request |
| Read failed | Could not load page · Retry | Keep cursor and successful pages, show cooldown on rate limit |
| Write uncertain | Save unconfirmed · Check playlist | Read back before offering another save |
| Unavailable | Track unavailable · Skip or retry | Preserve the entry and avoid retry loops |
| Disabled capability | Lyrics unavailable for this source | Explain why. Keep Back and playback controls active |

A context pane can be open while the list holds focus. Help lists the active shortcuts. Optional mouse hit areas dispatch the same typed actions. Use the keyboard to mark tracks. Shortcut hints and marks ignore clicks.

### Add to a demo playlist

Choose **[+ Playlist]** or press `Alt+A` in a track list. Pick a destination and press Enter to add a single song or Esc to cancel. Review a marked set before confirming. The queue stays intact. Quitting discards additions, including edits to signed-in session copies.
