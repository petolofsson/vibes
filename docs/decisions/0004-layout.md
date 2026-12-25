# ADR 0004 · Terminal layout

**A · Approved 2026-12-12 for Phase 1**

The owner chose A, then asked to judge the layouts from pictures. [Compare all three at both sizes](../previews/index.html) or review the [wireframes](../wireframes.md) and [journey](../navigation.md). A keeps rows stable while showing navigation and context. B prioritizes wide titles. C places details near the cursor and keeps the next tracks visible. The choice of layout does not decide the [architecture](0001-session.md).

All choices share the same actions, history and 80×24 overlay semantics. Phase 1 exercised the return journey at both main sizes and inspected [snapshots](../../tests/snapshots) across six sizes, including plain glyphs and monochrome. Actual terminal font, accessibility and platform coverage remain open. Revisit if the compact path loses state or requires a special chord.

## Phase 1 input follow-up · 2026-12-12

The owner requested mouse support and gitcake-style shortcuts. Retain the approved Columns geometry. Group key labels by the active pane. The initial prototype allowed clicks on shortcut labels. The following review supersedes that behavior.

The new classic keymap uses `w` / `s` and `q` for navigation and filtering. Vim stays the default because `s` and `q` already sort and quit there. Both maps keep arrows, `j` / `k`, literal editor input and a keyboard-only exit. Mouse capture starts enabled and can be disabled. These defaults are available for owner review.

## Phase 1 visual and input review · 2026-12-12

The owner highlighted gitcake’s gentle colors, fine lines and rounded boxes. After reviewing its Ratatui layout and palette, we kept the Columns structure and softened Midnight. The [wide](../previews/input-120.png) and [compact](../previews/input-80.png) views share a rounded frame around content and playback. Thin dividers meet at square junctions. The selected row has a faint tint and a cursor. Rounded dialogs keep the same spacing and accents.

The owner asked for simpler mouse interaction and `⌃` and `⎇` labels. The footer and shortcut columns are keyboard hints only. Mouse targets cover navigation, list rows, menu names, dialog close, playback buttons and [playlist selection](../previews/input-playlist.png). No drag tracking. We chose `⌃A` for [Actions](../previews/input-actions.png), keeping `a` as a fallback, and `⌃L` for Add to playlist. Shift+A remains queue append. The ASCII mode and TOML retain text alternatives.

## Phase 1 shortcuts · 2026-12-12

The owner accepted the visual baseline, deferred further tuning and requested a human-readable shortcut file with dynamic labels. Keep the existing TOML format. Generate a commented starter file from the same actions used for dispatch, help, menus, command search and key hints. The first configured binding supplies the primary label. Text editors keep literal typing and show their editing keys. See [settings](../configuration.md).

## Phase 3 · Terminal logo · 2026-12-12

The owner supplied the [original PNG](../../assets/vibes.png). Keep it unchanged in the checkout. The [terminal version](../../src/ui/logo.rs) uses shaded blocks with punctuation in [wide Help](../previews/logo-help-120.png). At [80×24](../previews/logo-help-80.png) each bar shrinks to two cells. Keep the player visible and the shortcut list clear. Reserve its normal width if custom bindings need more space. Hide decorative glyphs in plain mode and respect monochrome. No image decoder, splash screen, timer or mouse action.

## Phase 3 · Header and volume review · 2026-12-12

The owner asked for a quieter header. Show `vibes` in one light text color and keep the bars in Help. Remove the `BROWSE` heading from the [sidebar](../previews/logo-120.png). Keep the Browse control at the top right so [compact layouts](../previews/logo-80.png) can open navigation and show focus.

The volume readout accepts wheel input only. Use the same actions as the volume keys and display the level even while muted. Scrolling over a list keeps moving through rows. A dialog blocks the player behind it.

## Phase 3 · Player spacing and divider · 2026-12-12

The owner requested 5 px on each side and accepted cells as a fallback. Ratatui draws whole cells. In the demo and local player reserve one column and row on each side starting at 80×24. Choose the layout from the terminal dimensions before applying that margin. Measure the page size and mouse targets inside it. Use `padding = false` in `[ui]` for a full grid or [terminal padding](../themes.md#window-padding).

At 100×28 and larger, put a single `>` halfway down the [lyrics or queue divider](../previews/logo-120.png). Clicking it expands the list to the [right frame](../previews/logo-collapsed.png). Place `<` there at the same height. A click restores the same pane, preserving the manual lyric position or queue cursor. Both arrows dispatch the existing `context` action. The rest of the line stays inert. Smaller screens keep the single-pane overlay with **‹ Back**.

## Before Phase 6 · Terminal colors · 2026-12-12

The owner wants Vibes to fit each listener’s terminal by default. Keep the terminal foreground and background, including the selected row. Use ANSI slots for rules and configurable accents. Keep the cursor, bold emphasis, text and playback symbols so the user can distinguish states even when colors are similar. The terminal controls palette updates. This avoids color queries and works with both [dark](../previews/rose-120.png) and [light](../previews/rose-light.png) palettes.

Keep the original Midnight theme as an explicit choice. Offer [Vibes Rosé](../themes.md#vibes-rose) separately for people who want the logo red and warm Midnight colors across their terminal. Leave existing user settings alone.

## Phase 6 · Continuous lists and Rose · 2026-12-12

Display signed-in playlists and songs as complete lists with keyboard movement, wheel scrolling and a clickable scrollbar. Keep the picker left of Browse. Show the sidebar at 80×24. Show Lyrics, Comments and Related across the top at compact widths and in the right pane from 100×24. Use `< ▶ >` and `< ⏸ >` for the in-app player.

The owner asked to turn off terminal following for visual review. Use `theme = "rose"` for that user's preview. Keep Terminal as the default for fresh installations. [Rose](../previews/rose-app.png) uses Midnight's muted text, cream selection and rose accents on warmer red charcoal. The terminal presets share the base color. Panel and selection fills come from the player theme.

The owner selected [option B](../previews/rose-controls.png) with smaller center icons, green Play and red Pause. In Rose, use the selection background for the full button and muted skip icons. Keep the Nerd Font symbols optional via `[ui]` → `nerd_font = true`. The reference shows 75% of the original icon size. The terminal renders regular weight glyphs in fixed cells, so their exact size varies by font. Keep the standard symbols by default and ASCII with `--plain`.

## Phase 6 · Six themes and left-hand controls · 2026-12-12

This decision supersedes the earlier palette defaults. Offer just the [six supplied themes](../themes.md) in the picker, CLI and settings. Default to Rosé. Keep ANSI rendering as a separate setting and continue honoring `NO_COLOR`. The bundled [collection](../../assets/themes/collection.toml) supplies UI roles and both terminal formats. Explicit setup installs missing user presets. Ordinary startup writes nothing. Changing the player theme leaves the terminal configuration alone.

The [left-hand layout](../keybindings.md) is the default. Keep Vim movement opt-in. Show one Help screen using the active TOML bindings, use Shift+T for the theme picker and `v` for sorting. Leave lowercase `t` free. Show Info in the header, Top Picks in Browse and keep Playlists to the left of Browse.

## Phase 6 · WASD and the progress bar · 2026-12-13

Use W/S for rows and A/D for adjacent visible panes in the left-hand and classic layouts. Retain Tab and Shift+Tab. Shift+A and Shift+D now seek five seconds back and forward. Alt+A keeps the session playlist picker on the left hand. Preserve the Vim preset's movement and playlist controls. Leave Search, Top Picks, Radio, Discovery, Comments and Write comment unassigned. Show their labels with blank key columns in Help until the user assigns keys in TOML.

The progress bar is an exception to the earlier restriction on dragging. Capture a left press on the line, preview the time under the pointer and seek once on release. Use the centered dot for the chosen [font](../../assets/fonts/README.md). Keep [theme files](../../assets/themes/collection.toml) in `assets/themes/` and fonts in `assets/fonts/`. Existing terminal installation paths stay the same.

### Phase 6 · Signed-in playlist navigation · 2026-12-13

The signed-in sidebar has one Playlists destination for the complete collection. Show the quick picker next to Browse when viewing a playlist's songs or other results. Hide that button on the collection itself. Preserve the existing `library` and `playlists` configuration keys and show Playlists and Playlist picker respectively in Help. The offline demo has a separate saved-music Library.

## Phase 6.1 · Sidebars and playbar · 2026-12-13

The owner approved independent Browse and Info sidebars. From the main list, A opens Browse and D opens Info using the active movement bindings. Returning to the main list closes a temporary sidebar. A click on a collapsed edge arrow opens and pins that side. The reverse arrow collapses it. Persist each pin independently. At compact widths, preserve these preferences while using a single working pane. Restore selection and scroll position on return.

Keep Queue separate from Info. Keep the rounded frame, thin rules, current themes and shortcuts. Remove the duplicate signed-in Home menu item and highlight only the focused row. Preserve the separate offline navigation and the existing binding names.

The playbar has one row for progress and one for controls, song information and volume. The owner chose [C](../previews/playbar/C.png) from the [three visual studies](../previews/playbar/index.html). Center the song and artist between the transport controls and volume meter. Place elapsed and remaining time at either end of the line above.

Keep the title and surrounding controls stationary on pause and resume. The compact player reserves seven cells for `Playing` or `Paused`. In the three studies, the transport icon changes in place, the current row shows the playback state and the footer reserves six cells for `pause` or `resume`. Use the same title width and volume display in both states.

## Phase 6.1 · Playbar C · 2026-12-13

Give the playbar one blank row above the timeline and one below the controls. Use space from the scrollable list. The lighter red fill should follow the rounded corners without square patches or gaps. The [second comparison](../previews/playbar-c/index.html) uses a short title and the bundled Nerd Font. Browse and Info can open independently at 120 columns.

The owner chose [C3](../previews/playbar-c/C3.png) for its separate rounded frame. Remove the rounded backgrounds around transport and volume. Leave one blank row between the timeline and controls, keeping the padding above and below. This takes one additional row from the playlist.

The [playbar comparison](../previews/playbar-c3/index.html) keeps that frame and spacing fixed. [C3a](../previews/playbar-c3/C3a.png) retains the stepped meter. [C3b](../previews/playbar-c3/C3b.png) aligns the controls with the time labels and emphasizes play and pause. [C3c](../previews/playbar-c3/C3c.png) uses fine rules and a speaker icon.

**Audio meter review · 2026-12-23** — Use a separate transparent background behind the playbar text when the owner enables a meter on a direct graphics terminal. Let the animation reach the top and bottom borders. Clip it to the rounded outline and preserve the control positions and hit targets. Generate pixels locally from the level history and theme colors. Keep text fallbacks under the same conditions as the borders.

**C3b · Approved and implemented 2026-12-13** — Align Previous with elapsed time and the volume percentage with remaining time. Leave the transport icons and ten volume ticks unboxed. Green Play and red Pause share a position. Center the title with the artist or channel, omitting the separator when that field is missing.

The in-app player uses C3b from 80×24. Smaller terminals and external playback keep the compact layout. See the fixture renders at [120×35 playing](../previews/playbar-c3/vibes-120.png), [119×41 with the playing row selected](../previews/playbar-c3/vibes-119.png) and [80×24 paused](../previews/playbar-c3/vibes-80-paused.png).

**C3b · Terminal spacing and fill · 2026-12-13** — The outer margin separates sections. One padded Ratatui rectangle aligns both playbar rows. Each sidebar and the playbar own their background and border. In a built-in color theme, the selected row uses one highlight and a bold title. Only the playing track gets a playback icon. Plain, monochrome and terminal palette modes retain a cursor. The YouTube label uses the theme’s red.

Text backgrounds cover whole cells. For the expanded player in a direct Ghostty, Rex or Kitty session, draw small RGB strips over the border cells to follow the rounded outline. Leave the handles and content uncovered. Cache the placements across playback updates and remove them when the panel closes. These tiles contain only generated edges. Plain text, monochrome, terminal palette mode, SSH and multiplexers skip the graphics. The text frame uses box glyphs and blended edge cells where colors permit. Exact curves and icon size still depend on the terminal and font.

**C3b · Shortcut labels and volume · 2026-12-13** — The Alt glyph overlapped the next letter in the owner’s font. Use `Alt+A` and show Space as a Nerd Font spacebar icon, `␣` in Unicode mode or `Space` in plain text. Keep the details binding in Help and omit it from the footer. Each volume wheel step is five percentage points. A small half tick shows the intermediate level without widening the meter.

## Phase 6.1 · Related · 2026-12-13

The owner chose [R3](../previews/info-studies/related.png). Group results under “More by [artist]” and “Similar songs”. Show the duration beside each title and expand the selection with its artist and queue action. Identify the source accurately. The prototype uses fictional data. Integration with song-specific catalog results is pending.

## Phase 6.1 · Comments prototype · 2026-12-13

The [C1 + C3 study](../previews/info-studies/comments-flow.html) uses a single **Submit ›** action for comments and replies. Keep the song, author and reply context visible while writing. Submit adds the message immediately. Esc cancels the draft. This study runs offline.

## Phase 6.1 · Shared Info and Playlists navigation · 2026-12-13

This supersedes the earlier decisions to separate Queue from Info and open a quick playlist picker. Use color for the active top-right controls and bold in monochrome. Show Queue as the fourth Info tab for in-app playback. Browse and the queue binding open the same tab. The Info button and divider hide or restore the pane together with its selected tab and queue position.

Keep one filterable Playlists list in the main view. Hide the header shortcut while that list is open. Group the signed-in playlist, library and home bindings on one Help row while keeping each TOML setting. Keep the destination dialog for Add to playlist so choosing a destination preserves the tracks selected in the main view.

Use the same frame and tab spacing for Lyrics, Comments, Related and Queue. Reserve at least 39 columns in split view for the four labels, three spaced separators and padding. In compact view round the exposed outer corners. When Browse touches Info, let Browse draw their shared divider and handle once. The Queue tab already identifies the list. Put the track count and any active playback modes on the divider beneath it to leave more room for tracks.

## Phase 6.1 · Implement the four Info tabs · 2026-12-13

The owner approved the [interactive study](../previews/info-studies/sidebar.html). [Revision 33](../../BRIEF.md#navigation) keeps the common frame, rounded fill, dividers and collapse control. In Lyrics, make space for the active text to wrap. Highlight the timestamp and text together and show up to three previous lines while following.

Expand the selected comment in the list. Use a scrollable thread for long messages and replies. The editor stays in the pane. Group Related by matching artist first, then similar songs. Show the artist and queue action for the selection. Keep the playing entry recognizable while moving the cursor in Queue. Expand the selected title, offer Play next and Remove for other tracks, and leave unknown times blank.

## Phase 6.1 · A3 sign-in · 2026-12-13

**Resize follow-up · 2026-12-24.** Let the frame grow with the terminal. When the gatefold no longer fits, wrap the same disclosures, drop the frame and narrow the buttons as needed. Keep both buttons three rows tall. Page the details with the configured Up and Down keys. Require the complete summary and agreement for acceptance, and only display a one-time link when it fits on one line.

The owner selected [A3 Gatefold](../previews/startup/A3.png). Use the existing terminal logo beside the permissions from 112 columns up. Drop the artwork first on smaller screens and in plain mode. If the full summary cannot fit, keep cancellation available and disable acceptance. Use one decision for the selected mode and keep the private sign-in link and any retry on the same screen. The browser handles Google's own authorization. [Revision 37](../../BRIEF.md#playback) makes Agree and Retry open the default browser immediately on supported desktops. Show a one-time link only if the handoff needs help. Replace it with progress when the browser arrives.

The sample playlists belong only to the design study. After sign-in, open the selected channel's Playlists in the existing player and wait for the user to start playback.

## Phase 6.1 · Pointer feedback and sign-in spacing · 2026-12-13

Use one [interaction state](../../src/app/mouse.rs) and [palette](../../src/ui.rs) for sign-in and the player. Enable Crossterm motion reporting while mouse input is enabled. Reuse the visible controls for hit testing. Keep hover separate from keyboard focus and selection. Only a change of target or state needs a pointer redraw. Keep actions on their existing gestures, including a matching press and release for consent and a single seek on release for the timeline.

Use the same [panel fill](../../src/ui/surface.rs) for the sign-in artwork and decision area as for the player. The wide agreement uses two lines of text beside the action buttons and gives way to the browser link or retry in place. Move shortcut labels into the footer. Keep the scope identifier in the details and the broad permission warning in the summary.

## Phase 6.1 · Hover design rule · 2026-12-13

**Highlight the entire clickable control.** Use one rectangle for layout, hit testing, hover and press. Adapt Modern Web Guidance on natural interactions and accessibility to terminal cells.

- Give buttons a visible boundary at rest. Pair equally sized buttons with a clear gap. Center each label and include the padding and outline in the target. Keep the primary action distinct through its fill.
- Give actionable rows the whole space between separators, including their numbers, descriptions, padding and chevrons. Keep separators, gutters and keyboard hints inert. Inline links own only the linked text.
- Apply the [theme feedback styles](../../src/ui.rs) immediately. Use a subtle tint on hover and a stronger fill on press. Keep keyboard focus visible even when the pointer is elsewhere. Preserve selection, playback state, labels and layout. Support underline and reverse video when RGB fills are unavailable.
- Use the existing [pointer state](../../src/app/mouse.rs). Repaint on a change of target or state. Moving within a control must never activate it or cause extra redraws. Keep every action accessible from the keyboard.

On [sign-in](../../src/ui/startup.rs), use 21×3 cells for each decision button with a two-cell gap. Place the pair below the agreement when the combined width would crowd the text. Keep the same bounds on retry. Check the first and last cells of each control, the gaps, and simultaneous hover and keyboard focus.

On sign-in, keep the parent background beneath every outline glyph. Use the same rounded edge tiles for the agreement panel and its decision buttons on graphics-capable terminals. Match the fill inside the tiles to the button background on hover and press. In the text fallback, emphasize the label and outline without adding a stripe behind the text. Rebuild all visible edges after a resize, including those whose coordinates stayed fixed. Only interactive sidebars reserve space for a collapse arrow in their divider.

### Phase 6.1 · Signed-in navigation · 2026-12-13

Keep Playlists and Search stable in the header. Edge arrows control Browse and Info. Keep Search reachable from Browse for keyboard users without a binding. The left pane accepts group names from the provider. Expand one group at a time, show its returned sections, and scroll the menu to the selection. Show collections in the main list. Opening a group or collection never starts playback. Keep Queue inside Info.

### Phase 6.1 · Help and shortcut overrides · 2026-12-13

The owner asked for a clear distinction between viewing the queue and adding to it. Put all three actions together at the top of Help when Vibes manages playback. Use `z` to show or hide Queue, Ctrl+Q to add at the end and Ctrl+N to play after the current song. Ctrl+A opens the playlist destination picker. These defaults apply to all three presets. The classic preset drops its Ctrl+Q quit alias and Vim drops its Shift+A playlist alias.

Keep physical shortcut assignments in [TOML](../../src/shortcuts.toml). Use the same resolved actions for keyboard input, sign-in prompts and hints. Mouse targets invoke actions directly. In text fields, reserve printable characters for typing. Use a preset nonprinting alternative only for essential editor commands that have no usable single key. Keep these alternatives inside the editor. See [custom shortcuts](../keybindings.md#custom-shortcuts).

### Phase 6.1 · Left replaces Classic · 2026-12-13

The owner selected Left (WASD) as the default and retired Classic. Ship two layouts in the [bundled TOML](../../src/shortcuts.toml). Vim overrides the default bindings for right-hand use. Accept `classic` as a compatibility alias for `left` in old configurations and command lines so upgrades keep loading user overrides. List only Left and Vim in CLI help and write the canonical name in new configurations. See the [migration notes](../keybindings.md#migrating-from-classic).

### Phase 6.1 · Search · 2026-12-14

Use Ctrl+Space for Search in the shared [TOML defaults](../../src/shortcuts.toml). The shortcut opens the signed-in search field. Enter submits the query. Keep Space for playback and `/` for filtering the focused list. Preserve explicit `music_search = []` overrides and keep search accessible through the header and Browse.

## Phase 6.1 · Returning to a list · 2026-12-14

The playbar offered Backspace even at the root, where pressing it produced an error. Remove browser-style Back and Forward. Keep a bounded stack of parent lists for Esc and the header chevron. Returning restores the filter, order, marks and cursor without a new provider read. Esc at the root is silent. The TOML action `erase` handles text deletion only.

## Phase 6.1 · Sidebar focus and pins · 2026-12-14

The owner confirmed that moving focus should open a collapsed sidebar for the duration of the visit. Keep the existing `prev_focus` and `focus` bindings for Browse, the main list and the last Info tab. The [edge rule](#phase-61--sidebar-edges--2026-12-14) supersedes the original wraparound behavior. The Browse, Info and tab commands move focus or return. This supersedes hiding a pinned pane with the Info command. Keep the active tab and row on return.

Only clicking an arrow changes a pin. An inward arrow pins the sidebar even during a temporary visit. The reversed arrow unpins and hides it. Preserve the existing default layout where space permits. A compact overlay gives way to the list when focus leaves and the saved pin takes effect when the pane fits again. Store the [two flags](../configuration.md#sidebar-preferences) independently of account data and shortcut settings. Leave keyboard pin controls for a later decision.

## Phase 6.1 · One component per player region · 2026-12-14

The owner requested one top menu, left sidebar, main view, right sidebar and playbar. The [player layout](../../src/ui.rs) renders each region once when visible. Pass changes through application state, including provider results, tab choices, focus, selection and playback. Keep controls and pointer targets together. Use the same components when resizing, pinning and showing temporary sidebars. Help and dialogs can cover content.

The earlier separate compact and expanded playbar paths allowed shortcut labels to drift. Keep [one playbar](../../src/ui/playbar.rs) and let the available space determine positioning and which hints fit. Give navigation, play/pause and select priority over optional list actions. Enter selects in Browse, the main view and Queue, including when selecting a song starts playback. Keep the Playlists command in Help and the signed-in top menu. Browser playback exposes its handoff action in the same component. See [brief revision 48](../../BRIEF.md#navigation).

## Phase 6.1 · Volume meter · 2026-12-14

The [30-step control](0002-audio.md#phase-61--logarithmic-volume--2026-12-14) supersedes the five percentage point increments in C3b. Keep the ten cells and right-aligned percentage. The owner chose to restore the original `▮` blocks. Dim the unused ones, substituting `▯` when the foreground colors match. Use `·` for one third and the original small square `▪` for two thirds. Plain text uses `#`, `-`, `.` and `+`. Over volume only, group same-direction reports within 20 ms of the last accepted step. Accept a reversal immediately. Round the displayed percentage from the step position. At zero show an empty meter. Reserve `MUTED` for the manual toggle so users can tell whether turning the volume up will restore sound.

## Phase 6.1 · Main view refresh · 2026-12-14

The owner selected option B. Show one `↻` button at the right of the main view header, with a three-cell click target and a `[Refresh]` plain-text fallback. Keep its position stable when the playlist action appears. Remove the sidebar Refresh rows. The button and the configured Refresh action target the open Browse section, its collection, Top Picks, Radio or Discovery. Keep the existing automatic account playlist sync and explicit search workflow. Replace a successful result in place so Esc still returns to the parent.

## Phase 6.1 · Browse layout C and inline Search · 2026-12-14

The owner chose [C with section titles](../previews/browse/compare.png). In the signed-in [left sidebar](../../src/ui/left_sidebar.rs), align Search with the top-level destinations. Put Home or For You, Explore and Charts under BROWSE. Put Top Picks, Radio and Discovery under MIXES. Indent expanded sections. Drop the blank rows first, then the headings when space is tight. Only destinations take keyboard focus.

Choose the presentation when Search opens. The owner clarified that selecting the sidebar field edits in place. The header and the configured `music_search` action open the popup even when Browse has focus. Keep that choice across resizes. Both use the same editor and [submission logic](../../src/app/dialogs.rs). Enter submits a nonempty query once. Esc cancels. Typing sends no requests. Opening the field leaves the pins alone.

The Account label suggested broad access to personal information. Remove the row and direct listeners to their browser to manage Google access. Keep the explicit, unbound-by-default `revoke` shortcut for existing configurations. This changes neither the requested permissions nor how sign-in is stored.

## Phase 6.1 · Sidebar edges · 2026-12-14

The owner clarified that horizontal movement stops at the outer edges. In Browse, another step left does nothing. In any Info tab, another step right does nothing. Keep the active tab, row, pins and Esc destination. Moving inward returns to the main list. Apply this rule to the [pane actions](../../src/app/navigation.rs) so A and D, Shift+Tab and Tab, and custom bindings behave consistently. Pinned, temporary and compact sidebars follow the same rule.

## Phase 6.1 · Stacked Info · 2026-12-14

The owner selected **B · Even split** from the [three studies](../previews/stacked/index.html) for the minimal layout. Share the content rows roughly equally between the main list above and Info below. Keep the compact playbar at the bottom. Allow for wrapping and keep at least one track visible. At 40×10 the study fits one track, the tabs and two Info rows.

In [Lyrics](../previews/stacked/lyrics.png), center the current line during follow mode. In [Comments](../previews/stacked/comments.png), preserve the selected comment and the passage being read when it wraps at a new width. The [brief](../../BRIEF.md#navigation) records the design.

The owner clarified that minimal mode is for focused listening. Browse is primarily for exploration on larger screens. Keep Browse collapsed on entry and preserve both pins for larger layouts. A saved Info pin alone must never open the stack upon entering minimal mode. The size threshold and handling of an already active Info pane remain open.

## Phase 6.1 · Sidebar priority · 2026-12-14

The owner clarified that the right sidebar takes priority during resizing. With both sides pinned, collapse Browse first. Keep Lyrics, Comments, Related and Queue beside the list while space permits. Restore Info before Browse as space returns. Preserve the active lyric or reading position. The minimal layout keeps its separate rule for pins.

[Brief revision 59](../../BRIEF.md#navigation) records this order. The [resize lab](../previews/resizing/index.html) tries hiding the artist column to keep Info visible at 80×24. The exact widths and return buffer remain proposals. The native player still uses the [current rules](../../vibes-resizing.md#current-player).

## Phase 6.1 · Minimal frames · 2026-12-15

The owner selected [B · Edge tabs](../previews/minimal/index.html#B). Align the rounded frames for the main list, Info and playback. Set the tabs into the top border of Info and keep padding inside both lower frames while space permits. [Brief revision 60](../../BRIEF.md#navigation) retains the even split and the reading position. After reviewing the [three variants](../previews/minimal/index.html#variants), the owner confirmed original B. Keep padding inside the aligned frames and the song title between the controls and volume. The timeline sits directly above the controls. The [resize lab](../previews/resizing/index.html#B) reduces gaps as height falls.

At the owner's request the prototypes use the ASCII pause pair from the plain playbar. The current row shows the playback state and the playbar offers the next action. Check the two-cell width in the terminal before adopting it there.

## Phase 6.1 · Terminal resizing · 2026-12-15

The owner approved implementation after reviewing the [resize lab](../previews/resizing/index.html#B). [Revision 61](../../BRIEF.md#navigation) adopts the four width stages and four-column return buffer. The owner confirmed the 24-row minimum for inline sidebars in both the terminal and preview, with focused Info still accessible. Below it, or in Compact and Minimal, focused Info stacks under the list and Browse opens temporarily over the list. This supersedes the earlier single-pane Info overlay and the separate provider thresholds.

Keep pins independent of resize and drag events. Reserve at least 30 columns for the list. A divider drag changes only the preferred width for this session. A click on the arrow changes the pin on release. Double-clicking the plain divider restores that side’s automatic width. See the [size examples](../../vibes-resizing.md#current-player).

## Phase 6.1 · Automatic vertical layout · 2026-12-15

The owner clarified that width must trigger the vertical layout. [Revision 62](../../BRIEF.md#navigation) supersedes the earlier rule that a saved pin could never open the stack. On shrinking from 74 to 73 columns, move pinned Info under the list in both the terminal and the [lab](../previews/resizing/index.html#B). Keep list focus and selection. A Browse visit temporarily hides the stack. Unpinned Info still requires a visit.

Return Info to the right at 78 columns with at least 24 rows. Reducing height alone still collapses both inline sidebars below 24 rows and keeps focused Info accessible.

## Phase 6.1 · Browse beside the tracks · 2026-12-15

The owner reported that opening Browse took over the window. [Revision 63](../../BRIEF.md#navigation) supersedes the earlier overlay rule in the player and [resize lab](../previews/resizing/index.html#B). Keep the track list and playbar visible while visiting Browse. Hide stacked Info during the visit and restore it on return if pinned. Keep both pin settings unchanged.

At 40–48 columns, allow an exception to the 30-column list minimum. Give Browse 16 columns and the list 21–29. Omit track durations in this range to leave room for titles. Restore the preferred sidebar width as space permits.

## Phase 6.1 · Narrow playback · 2026-12-16

The owner approved lowering the minimum from 40×10 to 20×10 after a tall, narrow terminal showed only the resize prompt. [Revision 64](../../BRIEF.md#navigation) keeps the existing layout from 40 columns and adds two width ranges within Minimal. [Try 39×41 in the resize lab](../previews/resizing/index.html#narrow).

- At 30–39 columns, shorten the Info tabs and keep the elapsed time, timeline, transport and song title. Browse still uses 16 columns on a visit, leaving at least 11 for tracks.
- At 20–29 columns, hide both panes and use the main list for navigation. Keep track titles, elapsed time, transport and volume visible. Restore the previous pane focus at 30 columns without changing pins. Keep pane filters and comment drafts pending until the pane is available again.
- Below 20 columns or 10 rows, preserve selection and show the minimum size. The four-column buffer applies only when returning to Compact, Reduced or Full.

## Phase 6.1 · Grouped search · 2026-12-16

The owner selected [A, grouped tabs](../previews/search/index.html#A), with category counts from [B](../previews/search/index.html#B) where they fit. This keeps the list width available for titles and follows the Info tab layout. [Revision 65](../../BRIEF.md#navigation) applies to signed-in YouTube Music search.

All leads with the first supported match and omits that duplicate from the short groups. Each category contains its full set of loaded matches. Counts describe the current filtered response. Keep category selection local and remember each cursor. Left and Right cycle through populated categories and All. A and D retain pane navigation. On short screens place headings beside results to keep the rows selectable. When the tab names no longer fit, show the current category between arrows.

### Phase 6.1 · Queue shortcuts · 2026-12-16

The owner swapped the two [queue shortcuts](../keybindings.md#queue-editing) in Left and Vim. Ctrl+Q now plays the selection after the current song and Ctrl+N adds it to the end. Keep the existing action IDs, confirmation steps and Help order.

### Phase 6.1 · Fewer popups · 2026-12-16

The owner approved the [popup proposal](../previews/dialogs/research.html). [Revision 67](../../BRIEF.md#navigation) supersedes the earlier queue and multi-song confirmation steps. The [UI design principles](../design-principles.md) explain when to act directly, edit in place, offer a choice or ask for confirmation.

- Ctrl+Q and Ctrl+N apply immediately. A result in the footer offers Undo while the edit is reversible. Ctrl+A still needs a destination. Enter or a click accepts that playlist for the whole selection. Reject a stale selection.
- Keep marks across filters. Show how many marks fall outside the filter and include them by default. The new Alt+M binding switches to matching marks only. Keep excluded marks after that edit.
- Filter the focused pane inline. Enter applies the main filter or jumps to the matching side pane entry. Esc discards the draft. Keep private notes and public comments in context. Publishing requires a separate Submit action.
- Put the intended action first for open choices. Esc cancels. Retain explicit decisions for quitting, permission and revocation. Keep local lyric import available through an optional binding and local playback through `--lyrics`.

### Phase 6.1 · Playing song and list selection · 2026-12-16

The owner approved two ways into the same [playlist picker](../navigation.md#add-to-a-playlist). [Revision 68](../../BRIEF.md#navigation) keeps the shortest path available while the listener browses another album.

- Ctrl+A or the playbar **[+]** starts with the playing or paused song. When idle, Ctrl+A uses the main list selection. Alt+A and the list button always use the highlighted or marked songs, including the chosen filter scope.
- Capture both sources before loading destinations. Show the song and artist or the selection count. If playback advances, keep the original song and change its label to **Was playing**. Saving that song leaves marks intact.
- Offer Tab and a clickable switch when the sources differ. Keep the destination and filter. Enter or a click adds to the chosen session playlist. Esc cancels and preserves the focused pane. No account writes.

### Phase 6.1 · Help by task · 2026-12-17

The owner selected [A · By task](../previews/keybindings/index.html#A). Keep a single [Help screen](../keybindings.md) with one, two or three columns. A compact meter in the wide header leaves room for shortcuts. Keep the queue actions together and put Play next before Append. An arrow marks the group for the focused pane.

Use the active preset and configured aliases. Show shortcuts for the current player mode and group aliases that reach the same destination. The Filter shortcut starts a Help query. Esc clears it before closing Help. Resizing keeps the query visible and leaves the timeline and transport controls available below the list.

Use the [prototype’s search field](../previews/keybindings/index.html#A) for Find, catalog search and filters. Center the text in a three-row frame with a tinted background. The outline counts as part of the clickable field. Keep a single row where the border would crowd out results. Use ASCII borders in plain mode and bracketed shortcuts when the terminal supplies the colors.

### Phase 6.1 · Fewer default shortcuts · 2026-12-17

The owner approved removing the five overlapping shortcuts in the [controls review](../previews/keybindings/review.html). Both presets leave `browse`, `context`, `home`, `library` and `add_selection` unbound. Keep explicit bindings working and omit these commands from Help unless assigned.

From the list, move left for Browse or right for Info. The demo offers Home and Library in Browse. When signed in, choose Playlists in Browse or the header. Ctrl+A opens the playlist picker and Tab switches sources when they differ. The list button still opens the selection directly.

### Phase 6.1 · Playlist refresh and optional shortcuts · 2026-12-17

Leave Playlists, Refresh and Reload settings unbound in both presets. Keep keyboard access to Playlists through Browse and reload settings automatically. Keep `g e` for Related and `Shift+F` for Follow lyrics. Show Backspace, Page Up and Page Down in Help only when remapped.

Click **↻** in the playlist header to fetch the open playlist from YouTube or Spotify. Keep the current list visible until the request succeeds. Preserve playback, the queue and songs added to the session copy.

### Phase 6.1 · Seven more optional shortcuts · 2026-12-17

The owner selected the first seven candidates in the next review. Leave theme preview, transliteration, mark scope, Related, Follow, Lyrics and artist or song details unbound in both presets. Show them in Help when assigned. Existing user settings remain effective.

Keep the mark scope button clickable without a shortcut and shorten its labels as the terminal narrows. With Info focused, use the existing previous and next category bindings to switch visible tabs in display order. With the search results focused, those bindings still select search categories.

### Phase 6.1 · Sort and range selection · 2026-12-17

Keep `v` for title sorting. Leave range selection unbound in both presets. Show it in Help when the listener assigns a shortcut.

### Phase 6.1 · Everyday controls · 2026-12-17

Keep the filter while exploring and on cancellation. Once a song action succeeds, restore the full list at the matched row. External playback uses the handoff request as its completion point. Keep the parent filter when entering an album.

Provide mouse selection without reinstating Shift+V. A queue drop uses the existing move and Undo operations. Cancel on resize, a changed queue or release outside a queue row. Reserve space for active playback modes so toggling repeat leaves the title in place. Compact labels share the space beside Next. The keyboard controls remain available on narrower screens.

## Phase 6.1 · Song menu and settings · 2026-12-17

Use a single configurable F10 shortcut and a header button where space permits. Group less frequent operations here to limit default shortcuts. Keep `v` for title order. Offer additional sort fields when the list supplies their values. Keep settings specific to the current source and reserve saved collections and history for explicit [local library](../local-library.md) sessions.

## Phase 6.1 · Repeat and shuffle · 2026-12-21

The owner approved [layout E](../previews/playback-modes/index.html#E) with responsive sizing. This updates C3b and the compact placement beside Next. Leave three blank cells after the volume percentage, then show Repeat and Shuffle in fixed two-cell buttons. Toggling either keeps the track and volume in place. The owner requested no dots beside active icons. Use the playback color and bold weight. Show the current state and configured shortcut on hover, above the controls when there is a blank row or in the footer when space permits.

Reserve space for the transport, volume and any inline clock first. Hide both buttons in Minimal or when showing them would leave fewer than 20 cells for the track and playlist action. Keep the shortcuts and playback state across resizes.

## Phase 6.1 · Signed-in menus · 2026-12-21

The owner replaced the December 14 inline Search field with an ordinary Browse row styled like Playlists. Route the row, the header link and the shortcut through the same Search action and provider-aware popup. Preserve Browse focus on cancel and the draft across resizes.

Remove the confusing **[+ Playlist copy]** button from signed-in lists. Keep the session-only explanation in the picker, accessible through Ctrl+A and the playbar. Leave the local and demo playlist buttons in place.

## Phase 6.1 · Terminal theme and optional fonts · 2026-12-24

This supersedes the December 12 default. Start with **Terminal theme** and keep it selectable before the six color presets. Preserve explicit theme choices and old terminal-following settings. Only the six named presets generate terminal configuration files. Keep Vibes Mode unbound. Package both [Vibes Mono 1.02 editions](../../assets/fonts/README.md) with their licenses alongside the player. Choosing a font stays with the terminal user.

## Phase 6.1 · Whole-app minimum · 2026-12-25

The owner set **40×20** as the smallest supported terminal for every workflow. Wrap sign-in disclosures, keep both decisions reachable and page longer details with the keyboard and mouse wheel. Recompute rows and click targets on resize. Preserve the existing smaller listening layouts, including the 20×10 fallback. A resize prompt should point to the whole-app minimum.

The owner rejected the borderless compact sign-in screen. Keep the Gatefold frames, internal padding, numbered sections and horizontal dividers across sizes. Scroll the full permission descriptions inside the upper panel and keep the agreement and decisions in the lower panel. Tab brings a focused section into view. Keep the same frames during the browser handoff and retries.

## Phase 6.1 · Security and Privacy · 2026-12-25

The owner requested **04 Security and Privacy** as a permanent part of sign-in. Keep the [privacy promise](../authentication.md#security-and-privacy) specific to Vibes. Explain local storage and Google’s separate policy. Open this section through Help, the privacy notice or the numbered row. Reading it never grants access.

## Phase 6.1 · Share and terminal mouse controls · 2026-12-25

The owner reserves right-click for terminal menus and paste. Vibes ignores right-button presses, drags and releases. Select a row and use F10 or the header Menu button for song actions.

Shift+S copies the playing or paused song’s YouTube Music link from any pane. F10 → Share copies the selected song’s link. Queue moves use Alt+W and Alt+S in the default layout. Vim keeps K and J.
