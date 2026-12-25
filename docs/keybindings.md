# Keyboard and mouse controls

These are the development defaults. The published Preview 1 uses Shift+W and Shift+S to move queue entries in the default layout. See [unreleased changes](../CHANGELOG.md#unreleased) for Share and the new Queue shortcuts.

Press `?` for **Help**. Shortcuts are grouped by task. A small arrow marks the group for the focused pane. Help shows the active preset, including your overrides, and adapts to the current player mode. Resize the terminal to see one, two or three columns.

Press `/` or click **Find** to search by task, action or key. Try `queue`, `Ctrl+Q`, `Shift+S` or `unbound`. A single letter looks up keys. If you remapped Filter, use that shortcut to start typing. Esc clears the search and returns to the full list. Press Esc again to close Help. Enter closes Help directly. While browsing, `?` also closes it. Use the movement keys, Page Up, Page Down, Home, End or the mouse wheel to scroll.

The [three interactive prototypes](previews/keybindings/index.html#A) let you compare the **By task** design with **By pane** and **By key**. They use the bundled Left and Vim presets and ignore personal settings.

The [controls review](previews/keybindings/review.html) groups every configurable action by task. Mark each one **Keep**, **Unbind** or **Remove**, then use **Copy decisions** to share your choices. The page saves decisions in your browser when local storage is available and leaves the player unchanged.

In the player, **Search** queries the signed-in music service. **Filter** narrows the current list, side pane or playlist picker. Find, Search and Filter share a rounded field. In short panes the field shrinks to one row and keeps your draft visible. The bar shows a match count when the list is fully loaded and there is room.

While typing a main list filter, click a match or use ↑, ↓ or the wheel to highlight it. Keep typing to refine the list. Double-click to play. Press Enter to apply the filter at the highlighted row, then F10 to open its song menu. Esc cancels the draft and restores your previous selection.

Playing a song, queueing it or adding the selection to a playlist clears the filter and keeps the matched row selected. An external player request clears it when Vibes hands off the song. Cancelling, opening an album, acting on the playing song from the playbar or trying to add a duplicate keeps the filter. To return to the original row, clear the query yourself.

The default layout is **left**. Labels use `⌃` for Ctrl, `Alt+` for Alt and `⇧` for Shift. Space appears as `␣`, a Nerd Font spacebar icon or the word Space in plain mode. Commas separate aliases. A space between keys means press them in sequence. In the left-hand layout, `WASD` means lowercase `w`, `a`, `s` and `d`. A Shift symbol means hold Shift. Use `--plain` for ASCII labels.

| Keys | Behavior |
|---|---|
| `w` / `s` or Up / Down | Move up / down. `5s` moves five rows. Home and End go to the ends |
| `a` / `d` | Move one pane left / right. Stop at Browse on the left and Info on the right |
| `⇧A` / `⇧D` | Seek back / forward five seconds |
| `⇧Q` / `⇧E` | Previous / next song |
| Space | Pause or resume playback |
| Enter | Open a list, select an option or play a highlighted track |
| `Ctrl+A` | Choose a playlist for the playing or paused song. When idle, use the main list selection |
| ⇧S | [Copy the playing or paused song’s YouTube Music link](navigation.md#share-a-song) from any pane |
| F10 → Share | Copy the highlighted song’s link |
| F10 → Remove from playlist | [Review one selected entry](navigation.md#remove-from-a-playlist) in your own YouTube Music playlist. Click Remove or press Ctrl+D to confirm. Esc cancels |
| Tab in the playlist picker | Switch between the playing song and highlighted or marked songs when they differ. Enter adds to the highlighted playlist. Esc cancels |
| `Ctrl+Space` | Open Search in YouTube Music while signed in |
| Left / Right | Switch search categories or cycle tabs when Info has focus |
| `/` | Filter the focused list in place as you type. Esc cancels. Enter applies the filter in the main view or jumps to a matching entry in a side pane. Clear the query to reset |
| `⌃C` | Ask to quit. Enter confirms and Esc returns to the previous screen |
| Esc | Dismiss one layer or return to the parent list |
| Backspace | Delete the last character in a text field |
| Tab / Shift+Tab | Move one pane right / left, stopping at the same edges |
| `+` / `-` / `m` | Raise volume / lower volume / mute |
| `e` | Cycle the audio meter through Spectrum, Echo, Tide and off |
| F10 | Open the menu for the current selection and Settings |
| `v` | Toggle title sort |

**Audio meter** starts off on first use. The player [remembers your last selection](configuration.md#audio-meter), including off. Press `e` during Linux in-app playback to cycle through Spectrum (rising columns), Echo (recent beats moving left), Tide (rolling waves) and off. From 40 columns wide, the meter fills the playbar behind the controls. With a built-in color theme, direct Rex, Ghostty and Kitty sessions show fine detail. Terminal theme uses text. Other terminals use text and shading. Short layouts without color use four characters by the percentage. Pause or mute to hide the effect. Both keyboard layouts use `e`. To reassign it, change `meter` under `[keys]`. Shift+E still skips to the next song.

With the main list focused, open **Menu → Sort by** for title, artist, album, duration or original order where available. Signed-in songs use the channel for artist order when supplied.

**Menu → Settings** shows the controls available for the current source. Click a setting or press Enter to cycle through its values. The panel stays open on the same row. Press Esc or click the close button when done. Quality changes apply to the next song. Clearing history still asks for confirmation. See the [local library guide](local-library.md) for saved playlists, ratings, history and the sleep timer.

Collapsed sidebars open when you move into them and close when you leave. Either inward arrow pins its sidebar, even while you’re visiting it. Only the outward arrow unpins and hides it. Below 74 columns [pinned Info](configuration.md#sidebar-preferences) moves under the list automatically. D focuses it. A or Esc returns to the list and leaves pinned Info visible. In a narrow or short window A opens Browse beside the tracks. Press D or Esc to return to the list.

## Custom shortcuts

Playlists, Refresh and Reload settings are optional. To restore their previous shortcuts, set `playlists = "g p"`, `refresh = "Alt+R"` and `reload = "Shift+R"` under `[keys]`. Backspace, Page Up and Page Down keep working. Help lists them only when remapped.

The following eight actions also have no default shortcut. To restore any of them, copy the corresponding lines into the `[keys]` section of your settings. Theme preview, transliteration and artist or song details require a binding. The other actions also have controls in the player.

```toml
[keys]
theme = "Shift+T"
transliteration = "g t"
mark_scope = "Alt+M"
related = "g e"
follow = "Shift+F"
lyrics = "Shift+L"
artist = "i"
range = "Shift+V"
```

The [bundled TOML](../src/shortcuts.toml) defines the presets. Run `vibes config init` to get a commented list of actions. Override individual entries under `[keys]` in [your config](configuration.md). The first alias drives hints. Saving updates input and Help together, including during signed-in playback. Invalid edits leave the previous bindings active.

Both presets use Shift+S for [Share](navigation.md#share-a-song). Set `share = "Alt+Y"` under `[keys]` to change it or `share = []` to unbind it.

```toml
[keys]
help = ["F2", "?"]
filter = ["/", "g w"]
add_to_playlist = "Alt+Y"
```

Use printable ASCII keys except digits, which enter counts. Special names include `Space`, `Tab`, `Shift+Tab`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp`, `PageDown` and `F1` through `F12`. Use uppercase letters after `Ctrl+`, `Alt+` or `Shift+`. Alt also works with arrows. Separate two keys in a sequence with one space. The active `cancel` key (Esc by default) clears a pending sequence. A single-key `cancel` or `quit` binding cannot finish a sequence.

Ctrl+S and Ctrl+J are unavailable. Ctrl+H, Ctrl+I, Ctrl+M and Ctrl+[ share Backspace, Tab, Enter and Esc respectively. Remapping a command replaces its previous shortcuts. If your terminal intercepts Ctrl+Q, remap `play_next`.

In text fields, printable shortcuts and spaces insert text. The `erase` key deletes one character. The `first` and `last` keys go to the ends of a match list. Assign single nonprinting keys such as F4 or Ctrl+G for use in editors. When `open`, `cancel`, `erase`, `up` or `down` has only printable keys or sequences, text fields use that action’s first nonprinting key from the [preset](../src/shortcuts.toml). For example, `open = "o"` keeps Enter in text fields only. Setting `open = "F4"` replaces Enter everywhere. Editor hints follow the active bindings.

## Vim keymap

Run `vibes --keymap vim` or set `keymap = "vim"` under `[ui]`. This right-hand layout uses `k` / `j` for up / down, `h` / `l` for seeking, `p` / `n` for previous / next, `g g` / `G` for first / last, and `K` / `J` to move queue entries. Use Tab or Shift+Tab for panes and `⌃A` to open the playlist picker. `q` also opens the quit prompt. Use `keymap = "left"` to switch back. Per-action overrides apply on top of either layout.

## Migrating from Classic

Existing `keymap = "classic"` settings and `--keymap classic` commands now select Left. Your explicit `[keys]` overrides still apply. Use `/` to filter and `a` from the main list to focus Browse. To keep any of the old shortcuts, add them under [custom shortcuts](#custom-shortcuts).

## YouTube sign-in and playlist browsing

With [remembered sign-in](authentication.md#remember-a-sign-in), successful validation opens Playlists directly. Click **Remember me** or press Space (the `pause` binding) to toggle keyring storage before agreeing. Shift+Tab from the initial button also focuses the checkbox. Enter toggles the focused checkbox and Tab returns to **Agree & sign in**. Press `?` or click a permission for details. Use W/S to switch sections and Esc to return. Enter accepts the summary and opens sign-in in your default browser on supported Linux desktops. A one-time link appears if needed. Esc on the summary declines and exits.

Sign-in opens Playlists. Press Enter to open the highlighted playlist. The Playlists header link returns to the main list from any section. You can also select Playlists in Browse. Custom `playlists`, `library` and `home` shortcuts share one row in Help while signed in. Use `/` to filter the current list locally. With `artist` assigned, use that key on a song for details and Esc to return. Press Ctrl+A to open the [playlist picker](navigation.md#add-to-a-playlist). Type `/` there to narrow the choices. Choosing a playlist checks its contents. Confirm **Save** to add songs to YouTube Music. Use **Add again** for duplicates. Read-only sessions disable edits.

**In-app audio** is the default in the [private Linux preview](authentication.md#private-audio-preview) and requires permission. Enter plays a song. Space starts the selection when the queue is empty, then pauses or resumes. The playbar starts with `WASD nav   ␣ play/pause   ↵ select` in Browse, the main list and Queue when space permits. The keys follow your TOML bindings. Click the progress line, drag the dot and release, or use `⇧A` and `⇧D` for five-second jumps. Distant jumps may take time to load. Rewinding past the buffer reopens the stream. Playback continues through the queue when a song ends.

**External playback** requires `vibes --youtube --browser-player`. Enter or Space on a song opens YouTube Music or shows a link. The browser manages its own account and queue. In the external player view, playback controls depend on a matching browser player. Esc returns to the selected song.

## Music views

- Ctrl+Space (`⌃␣` or `^Space` in plain mode) and **Search** in Browse or the header open the same popup. Resizing keeps your draft. Enter submits a nonempty query to the current provider. Esc or `[×]` discards it. If your desktop intercepts Ctrl+Space, [remap `music_search`](configuration.md).
- [Search results](navigation.md#youtube-preview) open on **All**. Click a heading or use Left and Right to see **Songs**, **Albums**, **Artists** or **Playlists**. Empty categories are hidden. Esc returns from a category to All. Remap the arrows with `previous_category` and `next_category`. Existing custom bindings for those arrows take priority over the new defaults.
- **Playlists** next to **Search** returns to the main list. Press `/` to filter. Double-click a match to open it directly, or press Enter to apply the filter and Enter again to open the highlighted playlist. Once it opens, Esc returns to the full list with that playlist selected.
- **Browse** expands one group at a time. Open Home (For You with signed-in Browse), Explore or Charts and choose a section. Results vary by region and date. Under **Mixes**, choose Top Picks, Radio or Discovery. Select a song first for Radio. Use `/` to filter the results locally. Demo and local mixes stay offline.
- Click **↻** on **Your playlists** in YouTube Music to reload the collection. Click **↻** in the open playlist’s header to fetch that playlist again. The queue stays in place. Plain text shows `[Refresh]`. The same button refreshes the current Browse section, collection or mix. To change the song behind Radio or Top Picks, highlight it in a playlist or search results, open the section and press Refresh. Esc cancels the request.
- Info reopens on its last tab. Click Lyrics, Comments, Related or Queue. Queue is available for in-app playback and keeps your position when collapsed. From the list, press Tab and use Left or Right to cycle through the visible Info tabs. On wide layouts, click **Follow off** to resume following timed lyrics.
- **Lyrics** follows timed lyrics in the private player. Move to a timed line and press Enter to seek. To enable local import in the signed-in player, set `local_lyrics = "F3"` under `[keys]`. It is unbound by default. Local playback still accepts `--lyrics`.
- **Comments** shows [public threads](authentication.md#public-comments) by default. In a `--read-only` session, **+ Comment** saves a private note that disappears on exit. For public threads, Enter opens the selected comment and its replies. Scroll with the wheel or movement keys. Click **+ Comment** or **Reply** to write. Click **Submit ›** or press Down then Enter to publish immediately. Esc cancels.
- **Related** groups song recommendations by artist match. In the in-app player, double-click a song or press Enter to play it now. Vibes jumps to an existing queue entry or inserts the song just after the current track. Choose **+ Queue** to add it to the end without interrupting playback. Select a different track in **Queue** for **Play next** or **Remove**.

Manage [Google access](authentication.md) in your browser. The optional `revoke` shortcut appears in Help only if you assign it. `remove` (⌃D) only edits Queue.

Top Picks, Radio, Discovery, Comments and Write comment show **Unbound** in Help until you [assign keys](configuration.md). The `write_comment` binding opens the editor.

## Media keys

The demo and local player handle play, pause, stop, previous, next, ten-second seek, volume and mute when the terminal forwards these keys. Previous and next retain a paused state. The private audio preview accepts only play, pause, stop, volume and mute events on its active playback screen. Select tracks with the regular bindings.

Use [`play --mpris`](../README.md#linux-desktop-and-background-playback) for desktop controls outside the terminal on Linux. A desktop Stop retains the queue in interactive mode and exits in background mode. Quit closes either. Desktop registration is unavailable during login.

## Queue editing

Ctrl-click a song to mark or unmark it. Shift-click to mark the range from the previous row. Some terminals reserve Shift-click for text selection. For keyboard access, assign `range` under `[keys]`, then press your shortcut on the first and last tracks to select the whole range. Esc cancels a pending range or clears completed marks. Edits include all marked songs by default, even those outside the filter. When only some marks match, click **matching only** in the footer to limit edits to matching songs. Click **all marked** to include the hidden songs again. Compact labels read **matches** and **all**. An edit leaves excluded marks intact.

| Keys | Action ID | Behavior |
|---|---|---|
| z | `queue` | Focus Queue or return. The song order stays the same |
| ⌃N | `append` | Add the selection to the end immediately. Press `u` or click Undo while safe |
| ⌃Q | `play_next` | Insert the selection after the current song immediately. In Queue, move the highlighted entry there immediately |
| c | `jump` | Find the playing entry in the queue, even when the song appears twice |
| Alt+W / Alt+S | `move_up` / `move_down` | Move the selected queue entry one place, preserving playback |
| ⌃D / u | `remove` / `undo` | Remove one queue entry / undo the last safe queue edit |
| ⌃X | `shuffle` | Shuffle upcoming entries. Toggle again to restore the original order with additions and removals |
| ⌃U | `repeat` | Cycle off, all and one. Explicit skips override repeat-one |
| Enter / Esc | `open` / `cancel` | Play the selected entry / return to the previous pane |

In Related, `⌃N` adds the highlighted song to the end of the queue. If it’s already queued, `⌃N` or **Queued ✓** shows its position in Queue without changing playback.

Removal never deletes a file. Removing the playing entry selects its successor paused, or the previous entry at the end. Moving rows while shuffled changes only the shuffled order. Undo protects an entry that has since started playing.

## Mouse

Mouse input is enabled by default. Vibes ignores right-clicks. Your terminal may still reserve mouse events while tracking is active. Run `vibes --no-mouse` or set `mouse = false` in `[ui]` for native terminal text selection and scrolling. Tiny screens keep keyboard exits only.

Terminals that report movement highlight the control under the pointer. Moving within one target, including a wrapped row, causes no additional redraw. Hover leaves keyboard focus, the current selection and playback alone. Clicking the volume meter does nothing. Use the wheel instead.

| Target | Gesture |
|---|---|
| Sign-in | Click a permission or the highlighted terms for details. Press and release on the same button to agree or decline |
| Navigation | Click Playlists, Search, an edge arrow, an Info tab, the back chevron or a sidebar item |
| Sidebar arrows | Pin Browse with `>` on the left or Info with `<` on the right. Click the reversed arrow to hide that side |
| Sidebar dividers | Drag the line or arrow to resize. Double-click the line away from its arrow to reset that width |
| Main list | Click a song, then click **Menu** in the header when visible or press **F10** |
| List, Queue or Related | Click a row to select. Double-click the same row within 400 ms to open or play. Scroll over rows to move one step at a time |
| Queue | Drag a song onto another visible queue row to move it to that position. Release outside a row to cancel. Press `u` to undo |
| Playback modes | Hover over **Repeat** or **Shuffle** to the right of volume to see its state and shortcut. Click to change it, or use ⌃U for repeat and ⌃X for shuffle. Both shortcuts still work when the buttons are hidden. Plain text shows `RP`, `RA` or `R1` for repeat off, all or one and `SH` or `S*` for shuffle off or on |
| Player | Click previous, play/pause or next. **Share** copies the current YouTube Music link. When space permits, **[+]** beside the title opens the picker for that song |
| Progress bar | Click the line or drag the dot to preview a time. Release to seek once. Paused tracks stay paused. Requires a known duration and in-app playback |
| Volume | Scroll over the meter, percentage or mute label to move one step. The meter treats repeated wheel reports in the same direction within 20 ms as one step. On the full playbar each block spans three steps. A dot and a small square mark the intermediate steps. The percentage shows the control position. Steps 1–30 run from −60 to 0 dB in increments of about 2.07 dB. At 0% the player is silent. Scrolling preserves manual mute. Minimal shows four blocks and accepts the wheel, `+` or `-` |
| Tracks | In the demo or local player, click **[+ Playlist]** for the selection. When signed in, use Ctrl+A and switch to the [selection](navigation.md#add-to-a-playlist) with Tab if needed. Only `play --library` saves local edits across launches |
| Dialog | Scroll inside, click an option by name or click **[×]** to close. The dialog blocks controls behind it |

In split view, press Tab from the list to focus Info and Shift+Tab to return. Use the edge arrow to change the pin. On smaller screens press Esc to leave Browse or stacked Info. The footer buttons for Undo and the marked selection are clickable. Shortcut hints only show the keys.
