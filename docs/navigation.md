# Interaction rules

Use the [current keybindings](keybindings.md) or press `?` for the active shortcuts. The [layout decisions](decisions/0004-layout.md) trace the changes from the original Columns design.

## Small terminals

Allow at least **40 columns and 20 rows** for all workflows. The player keeps working in smaller windows where space allows. On the sign-in screen, scroll the upper panel with Up, Down or the wheel. Page Up and Page Down move by a screen. The agreement and buttons stay in place. Press `?` or click a section to read more. Use Up, Down or the wheel to page through the text. Tab moves to the next section and Esc returns to the decision. Copy a wrapped one-time link as one continuous address.

## Return to the same song

1. Run `vibes --no-config --demo --plain`. Press `a` for Browse, move down to Library and press Enter. Type `/night` and press Enter. Open Night Lines with Enter.
2. Type `5s` to reach Signal Lights. Press Ctrl+N to append it, then `s` and Ctrl+N to append Twin Rivers. Check that the footer offers Undo.
3. Press `z` to check the five queue entries, then Right to switch to Lyrics. Esc returns focus to the list.
4. Esc restores the filtered selection. Enter reopens the album at its first row. Press Esc again and check that the queue still has five tracks. Repeat at 80×24 and 120×35. See the [acceptance test](acceptance.md#canonical-keyboard-test), [offline fixtures](../tests/offline.rs) and [input tests](../tests/input.rs).

## YouTube preview

The [signed-in session](authentication.md) opens Playlists. The header keeps Playlists and Search visible. Choose Playlists in Browse or the header to return. Pausing on an uncached playlist can preload its first 50 songs. Enter opens it. Later batches extend the same scrollable list. Use `/` to filter locally and Esc to restore the previous list and selection. Song details are available with the optional `artist` binding.

From the main list, press `a` or use the left edge arrow to reach Browse. Expand Home, Explore or Charts and choose a section. With [signed-in Browse](authentication.md#personalized-music-home), For You replaces Home. Check the bottom status line for channel verification after a fresh load. Click **↻** at the right of the main view header to reload the open section, collection or mix. Refresh keeps the same parent list and leaves playback alone. Under **Mixes**, Top Picks, Radio and Discovery reuse their last successful results in the session.

Choose **Search** in Browse or the header, or press Ctrl+Space. All three open the same search popup. Enter submits your query. Esc cancels and restores your position. Long queries scroll within the field.

[All](previews/search/index.html#A) shows the first supported match once, followed by up to three more songs and two entries per collection type. Select a section heading or tab to see all loaded results of that type. Left and Right cycle through the available tabs. Short windows put the section label beside the first item. The narrowest view shows the current category between arrows.

Counts include the top match and reflect the current local filter. YouTube Music can return fewer songs in a mixed response than in a song search. Press `/` to filter all loaded results, including those outside the overview. Enter opens an album, artist or playlist without changing playback. Esc returns to your selection, then to All. Search playlists stay separate from your owned playlists.

After confirming permission on Linux, press Enter on a song to play in the main view. Only `vibes --youtube --browser-player` opens songs in YouTube Music in a browser. In that mode Esc closes the external player view and leaves the browser running. Press `d` from the main list to focus Info. Press `a` to return to the list. Choose Lyrics, Comments, Related or Queue. Press `z` to reach Queue during in-app playback.

## State and layout

- Keep up to 64 parent views per session. Esc dismisses the active layer or clears a selection before returning to the parent. At the root, Esc leaves the list unchanged. When a parent exists, click the header chevron or the parent name to return with the previous selection and scroll position. Click the current title to focus the main list from Browse or Info. Focus moves one pane at a time between Browse, the main list and Info. Pressing `a` again in Browse or `d` again in Info keeps focus and selection in place. The opposite key returns to the main list. Opening an overlay records its owner, including the owner's selected row. Closing restores it or the nearest visible primary list.
- Key a result by provider, account, entity type and stable occurrence ID. A queue occurrence has a separate ID. Preserve an anchor and a bounded visible page for immediate return. If evicted, reacquire the page and align by ID before painting the cursor. If a row disappeared, choose the next surviving neighbor, then previous, and explain the move. Never silently activate a replacement row.
- Filter the available songs while a signed-in playlist grows. Keep the filter when later batches arrive. In the demo search, a local filter applies to loaded pages. Show loaded count and More when additional pages exist. Sort within loaded results using a stable tie breaker. Restore the unfiltered cursor on clear. Check the original selection again before accepting a playlist destination. Reject changed or unavailable tracks.
- In **Playlists**, opening a playlist clears the filter. Esc returns to the full list with that playlist highlighted. If you cancel the request or the playlist fails to open, your filter stays in place. Opening a collection from Search keeps the search results filtered.
- Playing, queueing or adding the selection to a playlist clears the local filter and keeps the highlighted song. If a match lies beyond the All preview, the Songs tab opens. Cancelling or failing an edit preserves the current filter.
- Marks survive sorting and filtering. Ctrl-click to toggle a song. Shift-click to mark a range or assign a [range shortcut](keybindings.md#custom-shortcuts) to mark consecutive visible rows. The footer counts marks outside the filter. By default an edit includes all marked songs in the chosen sort order. Click **matching only** to use just the marked songs in the filtered list, in the order shown.
- In an unfiltered queue use canonical order for moves. If filtered or sorted, offer Show playback order before moving. Never move an invisible neighbor silently.
- Moving into a collapsed sidebar opens it until focus leaves. Click the inward arrow on the frame or divider to pin it. Click the reversed arrow to unpin and hide that side. The two pins are independent. Changing tabs, moving focus and resizing leave them intact.
- [Resizing](../vibes-resizing.md#current-player) follows the same rules across providers. At 80×24 Info has priority over Browse. At 73 columns pinned Info moves below the list without taking focus. It returns to the right at 78 columns with at least 24 rows. Below 24 rows both inline sidebars collapse. Browse opens to the left of the tracks and temporarily hides stacked Info. From the list, press D to focus Info below the tracks. At 30–39 columns, Cmts opens Comments. Below 30 columns, navigation moves to the track list. The previous pane regains focus at 30 columns. Widen to 30 columns to submit a comment or apply a pane filter.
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

### Share a song

Press **Shift+S** from any pane or click **Share** in the playbar to copy the playing or paused song. To share another song, highlight it and choose **F10 → Share**. Playback and the queue stay as they are.

Vibes sends the plain YouTube Music link to your terminal’s clipboard using OSC 52. Paste it into a message to share it. The link contains only the song ID. Vibes cannot tell whether your terminal accepted the clipboard write.

### Add to a playlist

- **Ctrl+A** or **[+]** beside the playbar title opens the picker for the playing or paused song. You can keep browsing another album. Your marks stay intact. If playback advances, **Was playing** identifies the original song. With no current song, Ctrl+A uses the main list selection.
- In the demo and local player, **[+ Playlist]** opens the picker for the highlighted song or your marks, including the scope you chose in the footer.

Press **Tab** or click the source label on the right to switch when the two choices differ. The highlighted destination and any `/` filter stay in place. Press **Enter** or click a destination. Esc cancels. The queue stays intact.

If YouTube Music refreshes the list, the highlight follows the same playlist. If it disappears or stops matching, the picker keeps your filter and asks you to choose again. Use an arrow key to restore the highlight or click the destination you want.

In [local library mode](local-library.md), the first addition prompts for a playlist name. **F10 → Add to playlist** uses the highlighted song or marked selection. Open **F10 → Local library and playlists** to browse the saved lists. New playlists, edits, renames and deletions persist in this mode.

In YouTube Music, check the channel, destination and song or count. Press **Enter** or click **Save** to return to browsing. Vibes checks ownership and duplicates, saves missing songs and updates the playlist in the background. If the save fails, **Playlist save failed. Try again** stays in the playbar for five seconds, even as you navigate. A partial save shows the count. If Vibes cannot confirm a write, check YouTube before trying again. Anyone who can see the playlist may see the additions. Esc cancels before saving. With `--read-only`, edits are disabled.

Each selected song counts once. If some songs are already in the playlist, Vibes skips those. If all are present, press **Ctrl+A** again or click **Add again** to add another copy. Enter alone cannot add duplicates. If you have moved to another view or opened a dialog, Vibes skips duplicates and leaves you there. Quitting cancels pending saves. Completed additions remain on YouTube. Check YouTube before retrying an interrupted save.

On Linux, `vibes add` opens the same picker in the running in-app YouTube Music player under your user account. Play or pause a song and close other dialogs first. Both terminals need the same private `XDG_RUNTIME_DIR`. The command confirms only that the picker opened. Finish in the player.

## Remove from a playlist

Open one of your YouTube Music playlists, highlight the song and press **F10**. Choose **Remove from playlist**. Check the channel, playlist, song and entry number in the latest playlist order. Click **Remove** or press **Ctrl+D** to confirm. Esc cancels. Enter alone leaves the song in place.

Only that occurrence is removed, even with other songs marked. Playback, queue order and other copies stay intact. Changes persist on YouTube. If the result is uncertain, check YouTube before trying again. Read-only sessions hide this action.
