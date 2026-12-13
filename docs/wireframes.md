# vibes layout comparison

[Compare the pictures side by side](previews/index.html) or open any full-size PNG below. These are design mockups rendered on a fixed text grid. They show the proposed color theme, with the `vi` in vibes highlighted as a nod to the keyboard controls. A · Columns was approved for Phase 1.

View the **implemented demo** at [120×35](previews/phase1-120.png) and [80×24](previews/phase1-80.png). Both images render the actual Ratatui cells for the marked album from the [snapshot test](../tests/offline.rs), with a fixed font. Terminal font metrics may differ. The table below preserves the three original alternatives.

| Layout | Wide | Compact |
|---|---|---|
| A · Columns | [120×35](previews/columns-120.png) | [80×24](previews/columns-80.png) |
| B · Stack | [120×35](previews/stack-120.png) | [80×24](previews/stack-80.png) |
| C · Focus | [120×35](previews/focus-120.png) | [80×24](previews/focus-80.png) |

All three use the same [compact lyrics overlay](previews/lyrics-80.png).

All six frames use the same original, fictional album. Window Seat is playing. The cursor is on Signal Lights. Tracks 6 and 7 are marked and have yet to be appended. The queue contains the playing track and two others. Timed text illustrates the later lyrics experience. The prototype can use plain fixture text.

| Direction | At 120×35 | At 80×24 | Main trade-off |
|---|---|---|---|
| **A · Columns** | Navigation, track table, lyrics or queue | 16 rows, temporary context | Best for frequent page switches. Long titles get less space when both sides are open. |
| **B · Stack** | Top destinations, full-width table, bottom context | 13 rows, context replaces list | Long names stay visible. Fewer tracks and lyric lines fit. |
| **C · Focus** | Expanded current row, queue preview above lyrics, navigation drawer | 12 rows and next tracks | More detail while choosing songs. Expansion changes the position of nearby rows. |

**Approved direction A.** The navigation rail and context can close independently. The cursor stays in the same column as songs change. It gives the most rows in the compact frame and preserves a clear place to return after lyrics. B suits wide titles. C favors seeing the queue while reading.

The pictures use a cyan focus label, amber cursor, green play indicator and a cross for each mark. The plain text examples use `[Tracks]` for focus, `>` for the cursor, `x` for a mark, `*` for the playing track and `=` for the active lyric. Reserve independent cells when states coincide. These views show the selection just before confirmation. In the keyboard test, the cursor finishes the selection on track 7.

## A · Columns

![Navigation, 24 tracks and lyrics in three columns](previews/columns-120.png)

### 120×35

```text
 vibes    /  Search  /  Night Lines                                                Demo    /night    f ferry    Offline
------------------------------------------------------------------------------------------------------------------------
 Browse         |  [Tracks]    6 / 24                            2 marked            |  Lyrics
                |  Night Lines    North Ferry    2026    24 tracks                   |  Window Seat    /    Follow on
 Home           |                                                                    |
                |      #   Title                        Artist                 Time  |        Glass catches the sky
 Playlists      |     01   Sleepers                    North Ferry            2:17   |        A town slips by
 Search         |     02   East Platform               North Ferry            3:21   |
                |     03   South of Dawn               North Ferry            5:03   |  01:04 Green lights on the river
 Saved          |   * 04   Window Seat                 North Ferry            4:18   |  01:11 Hands on the rail
                |     05   Railway Glass               North Ferry            2:28   | =01:17 Count every window
 Bus rides      |  >x 06   Signal Lights               North Ferry            3:46   |  01:23 Watch the light turn pale
 After dark     |   x 07   Twin Rivers                 North Ferry            4:01   |
 Rainy days     |     08   Semaphore                   North Ferry            3:18   |        Wheels on the wire
                |     09   The Last Bridge             North Ferry            5:22   |        A bell in the rain
 Queue (3)      |     10   Green Lamp                  North Ferry            2:36   |
                |     11   Westbound                   North Ferry            1:15   |        Hold the door open
                |     12   Snow in May                 North Ferry            2:38   |        Till we meet again
                |     13   Lost Minutes                North Ferry            3:13   |
                |     14   Overpass                    North Ferry            2:56   |  j/k Scroll    Enter Seek
                |     15   Near Home                   North Ferry            3:37   |  Esc Close
                |     16   First Birds                 North Ferry            3:52   |
                |     17   Half Past Blue              North Ferry            4:30   |
                |     18   Footpath                    North Ferry            3:06   |
                |     19   Red Letters                 North Ferry            2:34   |
                |     20   Old Harbour                 North Ferry            1:56   |
                |     21   Beyond the Mill             North Ferry            3:25   |
                |     22   Morning Shift               North Ferry            2:57   |
                |     23   End of the Line             North Ferry            4:05   |
                |     24   A Quiet Return              North Ferry            3:33   |
                |                                                                    |
                |  v Mark    V Range    a Actions    Enter Play                      |
------------------------------------------------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                                                          01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

### 80×24

```text
 vibes    /  Search  /  Night Lines                              Demo   Offline
 [Tracks]    6 / 24       2 marked       z Queue (3)
 Night Lines    North Ferry    2026    24 tracks
--------------------------------------------------------------------------------
    01   Sleepers                                North Ferry            2:17
    02   East Platform                           North Ferry            3:21
    03   South of Dawn                           North Ferry            5:03
  * 04   Window Seat                             North Ferry            4:18
    05   Railway Glass                           North Ferry            2:28
 >x 06   Signal Lights                           North Ferry            3:46
  x 07   Twin Rivers                             North Ferry            4:01
    08   Semaphore                               North Ferry            3:18
    09   The Last Bridge                         North Ferry            5:22
    10   Green Lamp                              North Ferry            2:36
    11   Westbound                               North Ferry            1:15
    12   Snow in May                             North Ferry            2:38
    13   Lost Minutes                            North Ferry            3:13
    14   Overpass                                North Ferry            2:56
    15   Near Home                               North Ferry            3:37
    16   First Birds                             North Ferry            3:52
 v Mark    V Range    Enter Play    Backspace Search
--------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                  01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

## B · Stack

![Wide table showing 16 tracks with lyrics underneath](previews/stack-120.png)

### 120×35

```text
 vibes    /  Search  /  Night Lines                                                                     Demo    Offline
 Home     Library     Playlists     Search / album
------------------------------------------------------------------------------------------------------------------------
 [Tracks]   6 of 24     North Ferry / 2026                                             2 marked     v Mark    a Actions
    #    Title                                                                         Artist                 Time
    01   Sleepers                                                                      North Ferry            2:17
    02   East Platform                                                                 North Ferry            3:21
    03   South of Dawn                                                                 North Ferry            5:03
  * 04   Window Seat                                                                   North Ferry            4:18
    05   Railway Glass                                                                 North Ferry            2:28
 >x 06   Signal Lights                                                                 North Ferry            3:46
  x 07   Twin Rivers                                                                   North Ferry            4:01
    08   Semaphore                                                                     North Ferry            3:18
    09   The Last Bridge                                                               North Ferry            5:22
    10   Green Lamp                                                                    North Ferry            2:36
    11   Westbound                                                                     North Ferry            1:15
    12   Snow in May                                                                   North Ferry            2:38
    13   Lost Minutes                                                                  North Ferry            3:13
    14   Overpass                                                                      North Ferry            2:56
    15   Near Home                                                                     North Ferry            3:37
    16   First Birds                                                                   North Ferry            3:52
                                           8 more tracks
------------------------------------------------------------------------------------------------------------------------
 Lyrics   /   Window Seat                                                     Follow on   j/k Scroll    Esc Close

                          01:04   Green lights on the river
                          01:11   Hands on the rail
                         =01:17   Count every window
                          01:23   Watch the light turn pale

                          L Focus lyrics    Tab Switch pane

------------------------------------------------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                                                          01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

### 80×24

```text
 vibes    /  Search  /  Night Lines                              Demo   Offline
 Home     Library     Playlists     Search / album
--------------------------------------------------------------------------------
 [Tracks]   6 of 24     North Ferry / 2026          2 marked
    01   Sleepers                                                       2:17
    02   East Platform                                                  3:21
    03   South of Dawn                                                  5:03
  * 04   Window Seat                                                    4:18
    05   Railway Glass                                                  2:28
 >x 06   Signal Lights                                                  3:46
  x 07   Twin Rivers                                                    4:01
    08   Semaphore                                                      3:18
    09   The Last Bridge                                                5:22
    10   Green Lamp                                                     2:36
    11   Westbound                                                      1:15
    12   Snow in May                                                    2:38
    13   Lost Minutes                                                   3:13
                              11 more tracks
--------------------------------------------------------------------------------
 L Lyrics   Window Seat     z Queue (3)     Tab Focus
 Enter Play    v Mark    Backspace Search
--------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                  01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

## C · Focus

![Expanded selection beside a queue preview and lyrics](previews/focus-120.png)

### 120×35

```text
 vibes    /  Search  /  Night Lines                                                                     Demo    Offline
------------------------------------------------------------------------------------------------------------------------
 [Tracks]   6 / 24     Night Lines  /  North Ferry                     |  Up next  /  Queue (3)
                                                                       |
    01   Sleepers                                              2:17    |  *  04   Window Seat         01:18
    02   East Platform                                         3:21    |     12   Snow in May          2:38
    03   South of Dawn                                         5:03    |     08   Semaphore            3:18
  * 04   Window Seat                                           4:18    |
    05   Railway Glass                                         2:28    |  z Edit queue
 -------------------------------------------------------------------   | --------------------------------------------
 >x 06   Signal Lights                                         3:46    |  Lyrics
         North Ferry  /  Night Lines                                   |  Window Seat    /    Follow on
         Marked 2     a Actions     Enter Play                         |
 -------------------------------------------------------------------   |        Glass catches the sky
  x 07   Twin Rivers                                           4:01    |        A town slips by
    08   Semaphore                                             3:18    |
    09   The Last Bridge                                       5:22    |  01:04 Green lights on the river
    10   Green Lamp                                            2:36    |  01:11 Hands on the rail
    11   Westbound                                             1:15    | =01:17 Count every window
    12   Snow in May                                           2:38    |  01:23 Watch the light turn pale
    13   Lost Minutes                                          3:13    |
    14   Overpass                                              2:56    |        Wheels on the wire
    15   Near Home                                             3:37    |        A bell in the rain
    16   First Birds                                           3:52    |
    17   Half Past Blue                                        4:30    |        Hold the door open
    18   Footpath                                              3:06    |        Till we meet again
    19   Red Letters                                           2:34    |
    20   Old Harbour                                           1:56    |  L Focus lyrics     Tab Switch pane
    21   Beyond the Mill                                       3:25    |
    22   Morning Shift                                         2:57    |  g h Home     g l Library     g p Playlists
    23   End of the Line                                       4:05    |
    24   A Quiet Return                                        3:33    |
------------------------------------------------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                                                          01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

### 80×24

```text
 vibes    /  Search  /  Night Lines                              Demo   Offline
 [Tracks]   6 / 24    North Ferry    g h Home    g l Library    g p Playlists
--------------------------------------------------------------------------------
    01   Sleepers                                                       2:17
    02   East Platform                                                  3:21
    03   South of Dawn                                                  5:03
  * 04   Window Seat                                                    4:18
    05   Railway Glass                                                  2:28
 ----------------------------------------------------------------------------
 >x 06   Signal Lights                                                  3:46
         North Ferry  /  Night Lines
         Marked 2     a Actions     Enter Play
 ----------------------------------------------------------------------------
  x 07   Twin Rivers                                                    4:01
    08   Semaphore                                                      3:18
    09   The Last Bridge                                                5:22
    10   Green Lamp                                                     2:36
    11   Westbound                                                      1:15
    12   Snow in May                                                    2:38
                           12 more tracks
 Up next    Snow in May    /    Semaphore                  z Queue (3)
--------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                  01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

## Shared lyrics overlay

![Compact lyrics overlay with the player still visible](previews/lyrics-80.png)

### 80×24

```text
 vibes    /  Search  /  Night Lines                              Demo   Offline
 [Lyrics]   Window Seat    /    North Ferry               Follow on   Esc Close
--------------------------------------------------------------------------------

          00:48   Glass catches the sky
          00:55   A town slips by

          01:04   Green lights on the river
          01:11   Hands on the rail
         =01:17   Count every window
          01:23   Watch the light turn pale

          01:30   Wheels on the wire
          01:37   A bell in the rain

          01:44   Hold the door open
          01:51   Till we meet again


 Up/Down Scroll    Enter Seek to line    a Actions
 Esc Return to Night Lines    2 marked
--------------------------------------------------------------------------------
 * PLAY   Window Seat  /  North Ferry                  01:18 / 04:18    vol 64%
 Space Pause   a Actions   z Queue   L Lyrics   ? Help   q Quit
```

Only the top layer receives input. Escape restores the exact underlying list. At 60×15 keep title, cursor, status and a one-line player. Below that, progressively drop secondary fields and show the [safe exit](navigation.md).
