Here is how **vibes currently handles resizing**, from the largest terminal down to the smallest, assuming YouTube Music, native playback and both sidebars pinned.

All dimensions are measured in terminal columns × rows.

## 1. Full layout — 160 × 50 and above

```text
┌─────────────────────────────────────────────────────────┐
│                       Top menu                          │
├──────────┬─────────────────────────────┬────────────────┤
│          │ # Title        Artist  Time │                │
│          │                             │                │
│   Left   │                             │     Right      │
│ Sidebar  │          Main view          │    Sidebar     │
│          │                             │                │
│          │                             │                │
├──────────┴─────────────────────────────┴────────────────┤
│                        Playbar                          │
│                                                         │
└─────────────────────────────────────────────────────────┘
  WASD Nav   Space play/pause   Enter Select   ...
```

- Left sidebar occupies 16 columns, expanding up to 32.
- Right sidebar occupies approximately one-third of the available width, between 39 and 47 columns.
- Main view receives all remaining space.
- Full column headings.
- Full playbar with square volume indicators.
- Outer padding enabled.
- All available shortcut hints displayed when they fit.

There is no maximum size. Additional space primarily benefits the main view.

## 2. Shrinking down to 112 × 30

The full layout remains intact.

- Main view becomes narrower.
- Song titles are truncated when necessary.
- The artist column disappears if the main list becomes narrower than 53 columns.
- Shortcut hints progressively disappear as space becomes limited.
- Fewer songs are visible vertically.

Both sidebars remain pinned.

## 3. Below 112 × 30, down to 100 × 24

```text
┌────────────────────────────────────────────┐
│                 Top menu                   │
├────────┬─────────────────────┬─────────────┤
│        │                     │             │
│  Left  │      Main view      │    Right    │
│        │                     │             │
├────────┴─────────────────────┴─────────────┤
│                  Playbar                   │
└────────────────────────────────────────────┘
  WASD Nav   Space play/pause   ...
```

- The dedicated column heading row disappears.
- Both sidebars can still remain pinned.
- The full playbar remains.
- Outer padding remains.
- The main view continues to compress.

## 4. Below 100 columns, down to 80 × 24

```text
┌─────────────────────────────────────┐
│              Top menu               │
├────────┬────────────────────────────┤
│        │                            │
│  Left  │         Main view          │
│        │                            │
├────────┴────────────────────────────┤
│              Playbar                │
└─────────────────────────────────────┘
  WASD Nav   Space play/pause   ...
```

- **Right sidebar collapses.**
- Navigating into it opens it temporarily as an overlay.
- Left sidebar remains pinned.
- Main view reclaims the available space.
- Full playbar and square volume indicators remain.

## 5. Below 80 columns OR 24 rows

```text
┌───────────────────────────────┐
│           Top menu            │
├───────────────────────────────┤
│                               │
│           Main view           │
│                               │
├───────────────────────────────┤
│ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ │
│ ◀  ▶  ▶   Song       VOL 80% │
└───────────────────────────────┘
  WASD Nav   Space play/pause
```

This is the biggest layout transition.

- **Both sidebars collapse.**
- Both become temporary overlays when navigated into.
- Outer padding disappears.
- The separate five-row playbar becomes a compact two-row playbar integrated into the main frame.
- Square volume indicators become a percentage.
- Playback time changes to elapsed and total duration.
- Shortcut hints continue to adapt.

## 6. Below 60 columns

- Volume indicator disappears entirely.
- Mouse wheel volume control over the indicator becomes unavailable.
- Keyboard volume controls remain functional.
- Playback controls become more compact.
- Song titles become increasingly truncated.

## 7. Below 20 rows

- Additional vertical spacing disappears.
- The separator underneath the list summary disappears.
- The secondary information column disappears.
- More space is dedicated to displaying songs.

## 8. Minimum functional size — 40 × 10

```text
┌────────────────────────────┐
│ Top menu                   │
│ Main view                  │
│ Song 1                     │
│ Song 2                     │
│ Song 3                     │
├────────────────────────────┤
│ ━━━━━━━━━━━━━━━━━━━━━━━━━━ │
│ ◀ ▶ ▶  Song                │
└────────────────────────────┘
  WASD Nav   ...
```

This is the smallest supported interactive layout.

## 9. Below 40 columns OR 10 rows

The application enters its minimum-size safety screen.

```text
  vibes

  Enlarge to continue

  Playing: Song title
```

- Normal interaction is suspended.
- Mouse interaction is disabled.
- Playback continues.
- Quit and cancellation remain available.
- Enlarging the terminal restores the interface.

## Summary of breakpoints

| Minimum size | Behaviour |
|---|---|
| 112 × 30 | Full layout with column headings |
| 100 × 24 | Both sidebars, simplified main view |
| 80 × 24 | Left sidebar only, full playbar |
| 60 × 20 | No inline sidebars, compact playbar |
| Below 60 columns | Volume indicator disappears |
| Below 20 rows | Reduced vertical spacing |
| 40 × 10 | Minimum interactive layout |
| Below 40 × 10 | Enlarge-to-continue screen |

## Important behaviour

Width and height are evaluated independently. A terminal measuring **160 × 23** will therefore collapse both sidebars and compress the playbar, despite having plenty of horizontal space.

Pinned sidebars remember their state and automatically return when sufficient space becomes available.

There is also a current inconsistency between providers. Local music and demo mode use different breakpoints.

| Feature | YouTube Music | Local / Demo |
|---|---:|---:|
| Full layout | 112 × 30 | 120 × 35 |
| Left sidebar | 80 × 24 | 120 × 35 |
| Right sidebar | 100 × 24 | 100 × 28 |

**My assessment:** The two things worth discussing are the provider-specific breakpoints and how aggressively reduced height affects horizontal layout. Both can produce surprising behaviour when resizing.

These are the current implementation rules in [visibility.rs](src/app/visibility.rs), [list.rs](src/ui/list.rs) and [playbar.rs](src/ui/playbar.rs). I haven't changed anything.
