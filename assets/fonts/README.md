# Optional terminal fonts for Vibes

Both editions come from [Vibes Mono 1.02](https://github.com/petolofsson/vibes-mono/tree/v1.02). Install the files you want and select the family in your terminal settings. Each has seven upright weights from ExtraLight (200) through ExtraBold (800). The player works with your existing font and leaves the terminal settings alone.

- **VibesMono Nerd Font** includes the playback icons. Install the [single collection](vibes-mono-nerd-font/VibesMonoNerdFont.ttc) and set `nerd_font = true` under `[ui]` in your Vibes config. This build uses Nerd Fonts 3.5.1. See the [font license](vibes-mono-nerd-font/OFL.txt) and [icon notices](vibes-mono-nerd-font/LICENSES.txt).
- **Vibes Mono** uses the standard controls. Install the [individual TTF files](vibes-mono/) for the weights you use. See the [Open Font License](vibes-mono/OFL.txt).

Both families draw on Martian Mono and Atkinson Hyperlegible Mono. Keep the matching notices with any copies. To verify these files on Linux, run `sha256sum -c SHA256SUMS` from this folder.
