# Configuration

## Phase 1

### Create your file

Run `vibes config init` for the left-hand defaults or `vibes --keymap vim config init` for the [right-hand Vim layout](keybindings.md#vim-keymap). From a checkout use `cargo run --release -- config init`. The command prints the path, creates any missing directories and never replaces an existing file. Startup works without a configuration file and never creates one automatically.

| System | Default location |
|---|---|
| Linux | `$XDG_CONFIG_HOME/vibes/config.toml` when the root is absolute, otherwise `~/.config/vibes/config.toml` |
| macOS | `~/Library/Application Support/vibes/config.toml` |

Use `vibes --config PATH` to select one file explicitly. For example, try `vibes --config examples/shortcuts.toml` from this checkout. Add `config check` to validate the effective settings without opening the player. `vibes --no-config` runs with built-in settings for one session.

### Music source

On first launch, `vibes` shows YouTube Music, Local music and Demo. The Spotify shortcut is for the separate test build. Use `vibes setup` to reopen the chooser with your previous source highlighted. This command also installs missing terminal presets. Use `vibes setup --check` for the offline report alone. JSON and redirected output skip the chooser.

Once the player opens, vibes saves one word (`youtube`, `local` or `demo`) in a private `last-source` file beside the [sidebar preferences](#sidebar-preferences). Launching a source directly updates the same file. A one-off `vibes play <file>`, a background job, cancelled sign-in or a failed launch leaves it unchanged. If a library or client file becomes unavailable, the chooser offers another source. With `--no-config`, the player skips both reading and saving this preference.

Returning to YouTube opens the standard `vibes login` consent flow. In-app audio still requires permission. For browser audio (`--browser-player`), read-only access, a particular client file or a saved grant, supply the relevant [login options](authentication.md) again. The source preference contains no credentials, permissions, filenames or login flags.

### Audio meter

Press `e` to cycle through Spectrum, Echo, Tide and off. Local playback and in-app YouTube Music share the last selection. The private `audio-meter` file beside the [sidebar preferences](#sidebar-preferences) stores only the style. With `--no-config` or no key bound to `meter`, the player starts with the effect off and leaves that file alone.

### Sidebar preferences

Clicking a sidebar arrow saves the two pin choices separately for YouTube Music, local playback and the demo. Linux uses `$XDG_STATE_HOME/vibes/` or `~/.local/state/vibes/`. macOS uses `~/Library/Application Support/vibes/`. The files are `youtube.sidebars`, `local.sidebars` and `demo.sidebars`. Each stores only a version and two flags. Keyboard navigation leaves these files alone. With `--no-config`, pins last for one session.

Drag a visible divider or its arrow to change the width for this session. Browse uses 16–32 columns and Info uses 39–47. Double-click the divider away from its arrow to reset that side. The [resize rules](../vibes-resizing.md#current-player) preserve your pins and preferred widths as space changes.

### Player log

The demo, local playback and interactive login use these defaults even with an older configuration. Add the section once to change them.

```toml
[logging]
enabled = true
level = "warn"
```

`warn` includes warnings and errors. Set `level = "error"` to keep only errors, including panics. For a temporary [playback timing trace](troubleshooting.md#reading-signed-in-player-errors), set `level = "timing"`. This adds timestamped stream events to warnings and errors. It can reveal when you listen and change songs. Set `enabled = false` to stop new reports. The interactive player applies valid changes on reload. An invalid edit keeps the previous settings. Background playback reads the file at startup. `--no-config` also disables the log for that run. Existing files are left in place.

The [private log](troubleshooting.md#unexpected-exits) shares the sidebar state directory. It is separate from the music cache. `login --no-cache` and `cache clear` leave logging settings and files alone. Startup validation errors and offline checks such as `doctor` and `login --check` use command output only.

### Edit shortcuts

The starter file contains every action with its default keys and a short description. Under `[keys]`, remove the leading `#` from the lines you want to edit. Keep one `[keys]` section. This example is a complete file.

```toml
schema_version = 1

[ui]
keymap = "left"

[keys]
help = ["Ctrl+E", "?"]
filter = "e"
add_to_playlist = "Alt+Y"
```

Press Ctrl+E or `?` for Help. The first key in the list appears in the shortcut bar as `⌃E`. The shortcut for adding the playing song appears as `Alt+Y`. Use [literal key names](keybindings.md#custom-shortcuts) in the file. A string or a list of one to eight strings replaces that action’s preset bindings. Comment the line out again to restore the preset. Changing `keymap` switches the defaults for all actions without overrides.

The playlist picker (`add_to_playlist`, Ctrl+A) starts with the playing song or the main list selection when idle. Tab switches between them when they differ. Bind `add_selection` to open it directly on the highlighted or marked songs.

Search defaults to Ctrl+Space in both layouts. Set `music_search = "F3"` under `[keys]` to change it, or `music_search = []` to disable the shortcut. The header and Browse controls remain available. `previous_category` and `next_category` default to Left and Right. They switch categories in search results and tabs in Info. Both accept `[]`. An existing shortcut on either arrow disables the corresponding category default.

When a filter excludes some marked songs, `mark_scope` switches between all marks and matching marks. Click the footer control or assign an optional shortcut.

An empty list in the [default bindings](../src/shortcuts.toml) means the shortcut is optional. See [custom shortcuts](keybindings.md#custom-shortcuts) to restore previous defaults. Other actions require at least one shortcut unless noted above.

### Apply and recover

Save the file while vibes is running. It waits for a short pause in file changes, validates the whole file, then updates input, menus, help and hints together. It handles editors that replace the file on save. Invalid edits leave the active settings in place. If there is a collision, the message names both actions. Fix the file and save again.

The player detects a settings directory created by `vibes config init` after launch. If file notifications are unavailable, restart to apply changes. To enable manual reload, set `reload = "Shift+R"` under `[keys]`. To diagnose a startup failure, run `vibes config check`. An invalid file exits with code 2. A missing default file uses built-ins. An explicit path must exist for reading.

### Other settings and limits

- `schema_version = 1` is required. Optional sections are `[ui]`, `[roles]`, `[keys]` and `[logging]`. Unknown fields or versions are rejected. See the [theme example](../examples/config.toml) and [terminal colors](themes.md).
- Under `[ui]`, set `theme` to `"terminal"` (default), `"rose"`, `"absinthe"`, `"azur"`, `"dore"`, `"ambre"` or `"cassis"`. Set `theme = "Shift+T"` under `[keys]` to preview the [collection](themes.md) with Shift+T. Run `vibes setup` to install matching terminal presets.
- Older files with `follow_terminal = true` still select Terminal theme. Remove that line before choosing a named preset in the file. Replace `"midnight"` and `"contrast"` with a collection theme. For monochrome, remove `theme = "mono"` and launch with `NO_COLOR=1`. Run `vibes config check` after editing.
- Set `nerd_font = true` in `[ui]` for [Nerd Font playback controls](themes.md#playback-controls) if your terminal has a compatible font. The default is `false`. Use `--plain` for ASCII controls in either mode.
- Set `audio_cache = true` in `[ui]` **only with permission to store the music**. This option starts off. It takes effect after a new private playback agreement. See [retention, storage and deletion](authentication.md#optional-audio-cache).
- Set `album_radio = false` in `[ui]` to disable automatic radio after the last track. It defaults to true. Demo album endings and local queues started with `--album` use the existing catalog once per session. With [authorized in-app audio](authentication.md#private-audio-preview) and repeat off, the optional catalog helper can refill the queue with related songs. If radio was disabled at consent, sign in again to enable automatic lookups.
- In `[ui]`, `padding = true` leaves one column on each side and one row above and below the player outside Minimal when the terminal has at least 24 rows. Set `padding = false` to reclaim the space or use [terminal padding](themes.md#window-padding). This setting reloads while the player is running.
- The defaults include `keymap = "left"` and `mouse = true`. Set `keymap = "vim"` for right-hand movement. [Older Classic settings](keybindings.md#migrating-from-classic) now select Left. If upgrading, remove old `actions`, `palette`, `mark`, `search`, `back` and `forward` overrides. Use `erase` to remap deletion in text fields. Set `mouse = false` to keep native terminal selection. `--keymap` selects the base preset before applying `[keys]`. It stays in force across reloads, as do `--no-mouse`, `--theme` and `--plain`.
- Choose a trusted regular UTF-8 file up to 16 KiB. Paths containing symlinks or `..` are rejected. The default file and its immediate directory must belong to you and deny group and other write access. Keep secrets out of settings.

## Sign-in and cache

Select [Remember me](authentication.md#remember-a-sign-in) during sign-in for automatic return with `vibes`. The user state file `remember-youtube` holds only the lookup preference. The OS keyring holds the refresh token. The Desktop client file is separate from TOML. Changing the audio, radio or cache options can require a new agreement. The [playlist cache](authentication.md#playlist-cache) uses a private OS cache directory and survives a restart. Use `login --no-cache` to bypass it for one session.

## Proposed extensions

The example below illustrates later phases. The offline parser rejects the additional fields.

Use a versioned TOML file with a terminal or built-in theme. Store under the application subdirectory of XDG_CONFIG_HOME on Linux and Application Support on macOS. Use XDG_STATE_HOME for session state, XDG_DATA_HOME for durable library data, XDG_CACHE_HOME for replaceable caches and XDG_RUNTIME_DIR for validated runtime objects. On macOS use Application Support, Caches and a private user-specific temporary runtime directory. Use a distinct application directory and verify ownership before writing. Check for [name collisions](product.md) before installation. Only absolute validated roots are eligible.

```toml
schema_version = 1

[ui]
theme = "rose"
artwork = false
mouse = false
animations = false

[keys]
filter = ["/"]

[cache]
metadata_mib = 50
artwork_mib = 100
lyrics_mib = 10

[ai]
enabled = false
provider = "ollama"
allow_cloud_fallback = false
max_tool_calls = 8
timeout_seconds = 45

[ai.privacy]
share_history = false
share_library = false
persist_conversations = false
```

Credentials, request headers and signed locations never belong here. Reject unknown schema versions and invalid types, limits, destinations, [bindings](keybindings.md) and [themes](themes.md). Parse and validate a candidate in isolation. Apply all changes in one event or keep the last valid settings and identify the offending field without printing its value. No background file polling.

Future CLI commands include `vibes config preview`, `reload`, `migrate` and `reset`. Preview changes without writing. Require confirmation for reset or destructive migration, make a private validated backup, write a same-directory temporary file, synchronize and atomically replace. Never overwrite an unreadable or newer configuration.
