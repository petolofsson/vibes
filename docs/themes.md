# Themes and display

**Terminal theme** is the default. It keeps your terminal’s foreground and background and uses ANSI colors for focus, selection, playback and marked rows. Customize those four roles in `[roles]` as in the [example](../examples/config.toml). The meter uses text in this mode. Choose a built-in theme for RGB panels and the full Vibes Mode color effects.

Terminal theme uses bright black for muted text and borders, cyan for focus, magenta for selection, green for playback and yellow for marks. Status messages use blue for information, green for success, yellow for recovery and red for errors. These are ANSI slots, so your terminal sets the actual colors. Built-in themes use their own palettes. Status words and shortcut labels remain visible with `NO_COLOR`.

Open **F10 → Settings → Theme**. Click the row or press Enter to cycle through all seven choices without closing Settings. After Cassis you’re back at Terminal theme.

To enable theme preview, set `theme = "Shift+T"` under `[keys]` in your [configuration](configuration.md). Press **Shift+T** in the player to preview Terminal theme and the six built-in themes. Move with `w` / `s` or the arrows. Enter keeps the preview for this session. Esc restores the previous colors. You can also [remap the theme shortcut](keybindings.md#custom-shortcuts).

![Six themes on the same player screen](previews/collection.png)

| Theme | Config or CLI name | Rune and Ghostty | Alacritty |
|---|---|---|---|
| Terminal theme (default) | `terminal` | Current palette | Current palette |
| Vibes Rosé | `rose` | [Vibes Rosé](../assets/themes/vibes-rose.ghostty) | [vibes-rose.toml](../assets/themes/vibes-rose.toml) |
| Vibes Absinthe | `absinthe` | [Vibes Absinthe](../assets/themes/vibes-absinthe.ghostty) | [vibes-absinthe.toml](../assets/themes/vibes-absinthe.toml) |
| Vibes Azur | `azur` | [Vibes Azur](../assets/themes/vibes-azur.ghostty) | [vibes-azur.toml](../assets/themes/vibes-azur.toml) |
| Vibes Doré | `dore` | [Vibes Doré](../assets/themes/vibes-dore.ghostty) | [vibes-dore.toml](../assets/themes/vibes-dore.toml) |
| Vibes Ambre | `ambre` | [Vibes Ambre](../assets/themes/vibes-ambre.ghostty) | [vibes-ambre.toml](../assets/themes/vibes-ambre.toml) |
| Vibes Cassis | `cassis` | [Vibes Cassis](../assets/themes/vibes-cassis.ghostty) | [vibes-cassis.toml](../assets/themes/vibes-cassis.toml) |

Use `vibes --theme azur` for one launch. For a permanent choice, set `theme = "azur"` under `[ui]` in your [configuration](configuration.md). The player and terminal presets share the same [palette definitions](../assets/themes/collection.toml).

## Install terminal themes

Run `vibes setup` once per user. From this checkout run `cargo run --release -- setup`. Both commands add the 12 files above under `$XDG_CONFIG_HOME` or `~/.config`. Repeating setup fills in missing files and preserves existing ones. In a terminal, setup then shows the music source chooser. Press Esc to finish without switching. Use `vibes setup --check` for a read-only report. Starting the player and previewing a theme leave terminal settings alone.

- **Rune** reads `ghostty/themes/`. Choose the same Vibes name in the terminal and interface theme selectors to match both parts of the window.
- **Ghostty** reads `ghostty/themes/`. Set `theme = Vibes Rosé` in the Ghostty config, substituting any exact name above.
- **Alacritty** uses `alacritty/themes/`. Add the file to the `import` list under `[general]` in your Alacritty config. For example, use `import = ["~/.config/alacritty/themes/vibes-rose.toml"]`. Adjust that path if you use a custom config root.

A preserved file differs from the bundled preset or could not be verified. Move your copy aside before rerunning setup if you want the bundled version. Installation skips existing file links and rejects redirected directories. After a partial installation, fix permissions or the directory path and rerun setup.

## Vibes Rose

[Rosé in the player](previews/rose-app.png) uses warm red panels, a terracotta focus accent, honey gold for marked tracks and sage for playback. The [terminal palette](previews/rose-palette.png) shows all 16 ANSI colors.

Use `vibes --theme terminal` for one launch or set `theme = "terminal"` under `[ui]` to follow your terminal every time. Older files with `follow_terminal = true` still work. An explicit `--theme` takes precedence. `NO_COLOR=1` disables color, including theme previews. Use `--plain` for ASCII controls.

The [standalone Spotify streaming test](../INSTALL_SPOTIFY_STREAM.md) starts with terminal palette following enabled. Its playback tab follows the browser’s light or dark preference. The test leaves your saved settings alone.

## Playback controls

The center button shows the action a click or Space will perform. Each palette uses its green for Play and red for Pause. The symbol changes even with `NO_COLOR`. The header uses the main text color. In [Help](keybindings.md), each theme highlights task headings and shortcuts. An arrow marks the focused pane's group even with `NO_COLOR`.

Repeat and Shuffle sit three spaces after the volume percentage. The default symbols are `⇄` and `⤨`. Active icons use bold text and the playback color. A small 1 marks repeat one. Hover over either icon to see its current state and shortcut. On narrow screens the buttons disappear together and the [shortcuts](keybindings.md) still work.

Both editions of [Vibes Mono 1.02](../assets/fonts/README.md) are optional. The Linux archive keeps them in `assets/fonts/`. Homebrew puts them in `$(brew --prefix petolofsson/vibes/vibes)/share/vibes/fonts/`. Install the edition you want and select it in your terminal.

Set `nerd_font = true` under `[ui]` for [Nerd Font controls](previews/rose-controls.png) if your terminal has a compatible font such as [VibesMono Nerd Font](../assets/fonts/README.md). The entire tinted area is clickable. Glyph size depends on the terminal font.

## Window padding

The [wide player](previews/rose-120.png) and [compact player](previews/rose-80.png) leave one cell on all four sides. Below 80 columns or 24 rows the player automatically uses the full grid. [Ratatui measures margins in whole character cells](https://docs.rs/ratatui/0.30.2/ratatui/layout/struct.Margin.html). The same cell can be taller than it is wide.

For a smaller gap, set `padding = false` under `[ui]` and let your terminal supply the padding. Compare the [120×35](previews/padding-5px-120.png) and [80×24](previews/padding-5px-80.png) examples with 5 px added outside the rendered grid. Display scaling and spare space around whole cells can change the gap on your screen.

To try this in a separate window, build with `cargo build --release` and run one of these commands from the project root. Both use a [temporary choice of player settings](../examples/terminal-padding.toml) and leave your usual configuration files unchanged.

[Ghostty](https://ghostty.org/docs/config/reference#window-padding-x) measures padding in points. These [launch options](https://ghostty.org/docs/config) balance spare space and extend the edge colors into the padding.

```sh
ghostty --window-padding-x=5 --window-padding-y=5 \
  --window-padding-balance=true --window-padding-color=extend-always \
  -e "$PWD/target/release/vibes" --config "$PWD/examples/terminal-padding.toml" --demo
```

[Alacritty](https://alacritty.org/config-alacritty.html#padding) uses pixels scaled by display DPI. This [window override](https://alacritty.org/cmd-alacritty.html) sets both axes and distributes spare space evenly.

```sh
alacritty -o 'window.padding.x=5' -o 'window.padding.y=5' \
  -o 'window.dynamic_padding=true' \
  -e "$PWD/target/release/vibes" --config "$PWD/examples/terminal-padding.toml" --demo
```
