# Terminal state

```mermaid
classDiagram
    class Term {
        Grid grid
        Grid inactive
        StyleTable styles
        Links links
        Pen pen
        Palette palette
        Modes modes
        Graphics graphics
        Damage damage
        Commands commands
        usize display_offset
        u32 slide
    }
    class Grid {
        Vec~Row~ rows
        History old
        usize head
        usize lines
        usize cols
        usize history_limit
        u32 epoch
        u32 lost
    }
    class History {
        VecDeque~Block~ blocks
        Open open
        usize front
        usize len
        u32 lost
    }
    class Block {
        usize first
        Arc~bytes~ text
        Look look
    }
    class Look {
        Vec~Entry~ entries
        Vec~u8~ lengths
        Vec~u32~ ids
        VecDeque extras
    }
    class Row {
        Vec~Cell~ cells
        Box~Extras~ extras
        u32 epoch
        u16 used
        bool wide
        u8 tags
    }
    class Extras {
        Vec marks
        Vec~Tile~ tiles
        Started command
    }
    class Cell {
        u64 bits
    }
    class StyleTable {
        Vec~Style~ styles
        Vec~u32~ slots
        Array recent
        usize limit
    }
    class Links {
        Vec uris
        HashMap ids
        Vec free
    }
    class Damage {
        Vec~bool~ lines
        bool full
        usize shift
    }
    Term *-- Grid
    Term *-- StyleTable
    Term *-- Links
    Term *-- Damage
    Grid *-- Row
    Grid *-- History
    History *-- Block
    Block *-- Look
    Look o-- Extras
    Row *-- Cell
    Row o-- Extras
    Cell ..> StyleTable : StyleId is an index
    StyleTable ..> Links : a style holds a link id
```

- `Cell` is one `u64`. The low 32 bits hold the code point, the next 3 are
  the flags for wide characters, the spacer cell after a wide character, and
  attached combining marks, and the 29 bits above them hold the `StyleId`.
  The default cell is zero.
- `Row` stores combining marks outside the cells, as `(column, char)` pairs,
  with at most 8 marks per cell, `tiles` holds the parts of images that the
  row shows, and `command` holds the number and the command line of the
  command whose output starts on the row. All of them live in `Extras`. A row
  allocates it for the first of them and frees it when none is left, so
  `Row::extras` is `None` for a row of plain text and a `Row` is 40 bytes.
  `Row::marks` gives the marks of one cell, and `Row::mark_entries` gives all
  pairs of the row in the order they were added. `tags` holds the shell marks
  of the row and the bit `WRAPPED`, which records that the row continues on
  the next row, and `epoch` tells when the row was last written.
- `Row::used` counts the leading cells that may differ from the default cell,
  so clearing a row and erasing to the end of a line write only those cells.
  `Row::wide` records that the row may hold a wide character. A write looks
  for a wide character to split only when `wide` is set and the write starts
  inside the used cells, and it looks at marks and tiles only when the row has
  `Extras`.
- `Grid` holds a ring of rows, a `Vec<Row>` and the index `head` of its oldest
  row. The last `lines` rows are the screen. A line feed at the bottom clears
  the oldest row and advances `head`, so that row becomes the last row without
  a move. Scrolling inside a region rotates that part of the `Vec`. A change
  to the number of rows first rotates the ring until `head` is zero.
- With a history limit of at most 10,000 rows, the rows of the ring before the
  screen are the scrollback until `Term::pack` packs them. With a higher limit
  the ring holds the screen alone, and a line feed packs the top row of the
  screen into `History`, which [Packed scrollback](#packed-scrollback)
  describes. `Grid::absolute` gives a
  row of either kind as a `Line`, which answers for its text, tags, tiles, and
  width, and `Line::row` builds the cells of a packed row when a caller needs
  them.
- A row that enters the scrollback of the ring stores only its cells up to the
  last one that differs from the default cell when they fill at most half of its
  width, and keeps all of its cells otherwise, so a scrollback row holds at
  most twice the cells it uses and an empty one holds none. The line feed
  moves those cells out of the screen row, which leaves it blank, into the
  buffer of the oldest row, or into a new buffer when that one holds fewer
  cells or more than twice as many, and the oldest row takes the buffer of
  the screen row and becomes the last row. While the scrollback grows, the
  new last row takes that buffer the same way. `Row::cell` gives the default
  cell past the stored cells. A reflow builds the scrollback rows at the
  same widths, the rows that leave a screen that loses lines are shortened
  the same way, and a row that returns to the screen holds every column
  again.
- `Grid::stamp` records the length of the scrollback, `head`, the screen
  size, and the history limit. `Grid::scrolled_since` compares a stamp with
  the grid and returns a `Scrolled` with the rows that entered the scrollback
  and the rows that left it. While the scrollback grows, `added` is its
  growth plus `head` and `dropped` is `head`. Once it is full, both are the
  distance that `head` moved, so more rows than the grid holds are counted
  modulo its number of rows. It returns `None` when the size or the history
  limit differs from the stamp, the scrollback is shorter than it was, or
  `Term::rewrap` rewrapped older rows since the stamp.
- `Term` owns two grids, one for the primary screen and one for the alternate
  screen. `grid` is whichever is active and `inactive` is the other, and
  switching screens swaps them. The alternate grid keeps no scrollback.
- A `Color` is one `u32`. The top byte tells the default color, a palette
  index, and a direct color apart, and the low bytes hold the index or the
  three channels.
- `StyleTable` interns each distinct `Style`. The key joins the three colors,
  the attributes, and the link id into a `u128` without converting them. A
  `StyleId` is an index into `styles`, and `slots` is an open-addressing hash
  table of those indexes that is at most half full, so a style is stored
  once. A direct-mapped array of 16 recent keys answers a repeated lookup
  before `slots`.
- When `styles` reaches `limit`, `Term::compact_styles` visits every cell of
  the rings of both grids and every style run of their packed rows once.
  `Reclaim` numbers the styles anew in the order in which they name them and
  leaves out the rest. The next limit is the largest of 65,536 styles, twice
  the styles that stayed, and one style for each 16 cells and runs visited. So
  at least half of the limit is new styles before the next visit, and at least
  one new style comes for each 32 cells and runs that a visit reads, also with
  a long scrollback. The limit is at most 2^29, the number
  of styles that a `Cell` can name, and a new style past that number becomes
  the default one.
- `Pen` defers interning. SGR sequences only change `pen.style` and mark the
  pen as stale, and the style is interned when the next character is written.
- `Damage` marks the lines a frame has to rebuild. Another first row of the
  view or a resize sets `full`.
- `Term::display_offset` counts the rows from the first row of the screen up
  to the first row of the view, and `Term::slide` the pixels that the top of
  the view cuts from that row, always fewer than the height of a cell.
  `Term::scroll_pixels` moves the view by pixels. `Term::scroll_display` moves
  it by rows and keeps `slide`, so a page jump skips no part of a row, and
  `Term::scroll_to` and `Term::reset_display` go to a whole row, as a resize
  and a new cell height do. While `slide` is above 0, the bottom of the view
  cuts a row too, so `Term::visible_lines` is one more than the rows of the
  screen, and `Term::first_whole_line` is the row below the one that the top
  cuts.
- A move of the view inside a row leaves `full` clear. `Damage` has a mark for
  each row of the screen, and `Damage::line` is true for the row after them,
  so a frame of such a move rebuilds only the row that the bottom cuts.
- `Term::cursor_shape` and the `CURSOR_BLINK` mode are the cursor that
  `Term::cursor` reports. DECSCUSR 1 to 6 set both, and DECSCUSR 0 and a full
  reset return to `Term::base_shape` and `Term::base_blink`, the cursor of the
  settings. `Term::set_default_cursor` sets those two and moves the cursor to
  them only while it still has the earlier ones, so a cursor that a program
  set stays until the program changes it. The cursor is drawn over the cached
  lines, so none of these changes marks damage.
- A linefeed that scrolls the whole screen keeps `full` clear. The marks move
  up with their rows, the rows that came in at the bottom are marked, and
  `shift` counts the rows the screen moved since the last frame. `full` is set
  instead when the screen moved by its whole height, when a scroll region is
  set, or while the view shows history. While `full` is set, a scroll only
  reads the flag.

Printable ASCII takes a short path through `Term::write_ascii`. While insert
mode is off and the active character set is ASCII, a run is copied into the
row in one loop per line without a width lookup. Other characters arrive in
runs through `Term::write_chars`. Under the same two conditions it writes the
characters that end before the last column into the cursor row in one loop. A
character that needs a wrap, reaches the last column, or has no width goes
through `Term::write_char`, which handles width, wide characters at the right
margin, and combining marks. A range check decides the width of the common
CJK, Latin, Greek, Cyrillic, and box drawing characters before the table of
`dartel-width` is read.

`Term::ambiguous` holds the width of the characters whose East Asian Width is
ambiguous, which `Term::set_ambiguous` sets from `font.ambiguous-wide`.
`Term::write_chars` and `Term::write_char` read it once per call and run
`write_run`, `write_span`, and `write_one` with the const generic `WIDE`, so
the loop over the characters has no extra branch. `WIDE` off reads `width`,
which takes `dartel_width::width` after the range check. `WIDE` on reads
`wide_width`, which takes `dartel_width::width_cjk` after the same range check,
except that
box drawing characters, block elements, and the Powerline arrows, the
characters that `Scene` draws as masks of one cell, stay one cell. The
`Wide` arm of `Term::write_chars` is marked as the cold path, so the loop of
the `Narrow` arm compiles as it did before the setting. `Term::write_ascii`
did not change, and a character that the DEC special graphics set gives
stays one cell in `write_one`, so the ASCII path is the same in both widths.
The width
lives only in the cells that a character takes, so the grid, reflow,
selection, search, text extraction, and `Scene` follow it without reading
the setting, and a change leaves the characters already written as they
are.

`dartel-width` holds no code from outside the workspace. Its `width` and
`width_cjk` give `None` for the C0 and C1 control characters and DEL, one cell
for printable ASCII, and read the rest from `tables.rs`. `NARROW` and `WIDE`
hold one byte for each block of 128 code points, which picks one of 181
leaves of 32 bytes in `LEAVES`, and each leaf byte packs the widths of four
code points in 2 bits each, so a lookup is two loads and a shift. The tables
were built from the `width` and `width_cjk` of `unicode-width` 0.2.3, which
Dartel used before, for every character of Unicode 18.0.0, and give the same
value for each of the 1,112,064 characters. `WIDE` counts the characters of
ambiguous East Asian Width as two cells, except 193 of them, mostly Latin,
Greek, and Cyrillic letters and modifier letters such as U+00C6 and U+0391,
which `unicode-width` kept at one cell, and it also gives two cells to 55
characters of other East Asian Widths, such as U+0387 and U+2150 to U+215A.
U+17D8 is the only character of three cells.

```mermaid
flowchart LR
    chars["Term::write_chars"] --> setting{"Term::ambiguous"}
    setting -- Narrow --> narrow["write_run with WIDE off, width"]
    setting -- "Wide, cold path" --> wide["write_run with WIDE on, wide_width"]
    ascii["Term::write_ascii slow path"] --> char["Term::write_char"]
    char --> one["write_one with the WIDE of the setting"]
    narrow --> span["Row::write_span with the spans of a run"]
    wide --> span
    one --> cells["Row::write with a span of 1 or 2"]
```

Mode 2027, which `CSI ? 2027 h` sets, makes a cell hold a whole grapheme
cluster. While it is on, `Term::write_chars` hands every character to
`Term::write_char`, and `write_one` asks `cluster` for the width before it
writes. A character with a width joins the cell before the cursor when
`Term::cluster`, the cell that the last printed character went into, is that
cell, and the grapheme break rules of Unicode put no boundary between the
characters of the cell and the new one. `ucd::grapheme_break` and
`ucd::grapheme_joins` of `hc-internal` give those rules, and `joins` adds the rule
for an emoji after a zero width joiner and the rule for pairs of regional
indicators. A joined character becomes a mark of the cell, and a cell holds
at most 8 characters, so a character past them starts a new cell. A cluster
takes the width of its first character, except that a regional indicator
starts a cluster of two cells, a joined character of two cells widens a cell
of one, and U+FE0F widens a cell of one whose first character has the Emoji
property. A cell widened in the last column moves to the start of the next
line when autowrap is on, and a cell widened in insert mode pushes the rest of
the line one cell to the right. Every control function clears
`Term::cluster`, so a sequence between two characters ends the cluster.
ASCII text that `Term::write_ascii` copies sets no `Term::cluster`, and its
part that wraps clears it, so only a cell that `write_one` wrote takes joined
characters with a width.
Characters without width other than U+FE0F go to the cell before the cursor
as they do without the mode. With the mode off, the write path gains one test
of the mode in `write_chars` and one in `write_one`, both on the cold path,
and one store of `Term::cluster` in `write_one`.
`Term::set_grapheme_clusters(false)` refuses the mode, so `CSI ? 2027 h`
changes nothing and DECRQM reports the mode as unknown, and a reset keeps the
refusal.

`request.rs` answers the two queries that arrive as device control strings.
`Perform::hook` tells them apart by the intermediate, `$` for DECRQSS and `+`
for XTGETTCAP, and stores a `Request` in `Outbox`, apart from
`Graphics::pending`, so a query between two chunks of a kitty transmission
leaves the transmission alone. `Perform::put` adds the bytes and
`Perform::unhook` writes the answer into the reply buffer that the other
queries use.

```mermaid
flowchart LR
    hook["Perform::hook"] -- "DCS q" --> sixel["Term::sixel_begin"]
    hook -- "DCS $ q" --> setting["Request of a setting"]
    hook -- "DCS + q" --> names["Request of capabilities"]
    setting --> unhook["Perform::unhook, Term::request_end"]
    names --> unhook
    unhook -- "m, r, or SP q" --> state["pen.style, scroll region, or cursor style"]
    unhook -- "each name" --> table["CAPABILITIES"]
    state --> reply["Outbox::reply"]
    table --> reply
```

- XTGETTCAP gets one answer per name, as in kitty, and an unknown name does
  not end the list. xterm puts every name into one answer and stops at the
  first unknown one, which would hide the names after it.
- An answer repeats a name only when it consists of hexadecimal digits, and
  the answer to an unknown setting repeats nothing, so output cannot make the
  terminal type text of its choice into the shell.
- A string value is the terminfo source with `\E` for the escape character, as
  kitty writes strings that take parameters.
- `Ms`, the capability of OSC 52, is unknown on purpose. A program that finds
  it can also paste through an OSC 52 query, which stays unanswered while
  `clipboard.read` is `false`.
- DECRQSS writes colors with colons, `38:2::r:g:b` and `38:5:n`, because
  Neovim looks for that form. The snapshot keeps the shorter form with
  semicolons, and both take the attribute codes from `ATTRS` in `sgr.rs` and
  the cursor style from `Term::cursor_style`.

Resizing rewraps the primary screen when the column count changes. Rows joined
by `WRAPPED` are merged into logical lines and split again at the new width,
and the cursor follows its cell. The alternate screen is truncated or padded
instead, because full-screen applications redraw it themselves.

`Term::resize_view` rewraps only what a frame shows, and `Term::rewrap`
rewraps the rest later, so a window whose edge is dragged does not pay for its
whole scrollback at every size. `Term::resize` runs one after the other.

- `Grid::reflow` rewraps the screen together with the rows above it that
  belong to its first logical line, and `Grid::refresh` as many logical lines
  above them as a taller or wider screen needs to be full.
- `Grid::stale` counts the rows at the start of the scrollback that still have
  the line breaks of an earlier width, next to a `Stamp`. Rows that output
  pushed out of a full scrollback since then are subtracted through
  `Grid::scrolled_since`, so the path that scrolls a line does nothing for it.
- When the view is scrolled up into those rows, `Grid::refresh_view` rewraps
  the logical lines in view, and the row at the bottom of the view stays
  there. `Grid::refresh_all` keeps it there too.
- Packed rows are rewrapped without their cells. `Strip` joins the text, the
  style runs, and the spacer bits of the rows of a logical line and cuts them
  at the new width into the open block, and copies the text of a run of one
  style as bytes. A logical line with marks, tiles, or a command is turned into
  cells and goes the way of the ring rows. A block whose rows all end their
  logical line and fit the new width stays as it is.
- `Grid::refresh_all` packs the ring rows of a short scrollback before it
  rewraps them, and the rows of the ring that follow push them out again.
- The scrollback is cut to the history limit when no such row is left, so
  between the two calls it can hold a few more rows than the limit. Output in
  that time pushes out the oldest rows at their earlier width.
- `Term::is_stale` tells whether `Term::rewrap` has rows left to rewrap.

## Packed scrollback

With a history limit above 10,000 rows, a row that leaves the screen becomes
text at once. A row of 120 cells takes 960 bytes as cells and about its length
in UTF-8 plus 16 bytes when packed, so 1,000,000 rows of 96 characters take
111 MiB instead of 969 MiB.

With a limit of at most 10,000 rows, the rows stay cells while output arrives,
and `Term::pack` packs them once the output of the pane has stopped, which
[Tabs](tabs.md) describes. 10 tabs with 10,000 rows of 97 characters each take
13 MiB instead of 100 MiB.

- `Term::pack` packs up to a given number of the oldest rows of the ring and
  tells whether more are left, so the lock of the `Term` is held for one part
  at a time. It takes the primary screen also while the alternate one is
  active, and leaves rows of an earlier width to `Term::rewrap`. The number
  of a row, its epoch, and a `Stamp` stay as they are, so no line is marked
  as damaged and a `Finder` keeps its matches.
- Rows that arrive after that enter the ring through `Grid::feed`, behind the
  packed ones, and `History::shed` drops the oldest packed row for each of
  them at the limit. Once no packed row is left, the ring turns again.
- When the last part is packed, `Grid::pack_recent` copies the rows of the
  screen into new buffers. The reader thread wrote the old ones after the rows
  of the scrollback, and glibc gives memory back only from the end of a heap,
  so one of them would keep the freed rows before it in the process.

- `History` holds the rows in `Block`s of 256 rows. The block that is being
  filled, `Open`, goes on past 256 rows until a logical line ends, and is
  sealed at 512 rows at the latest. A sealed block keeps its text in an
  `Arc<[u8]>`, which `Finder` shares.
- The text of a row is its characters and their combining marks in UTF-8, with
  a space for each blank cell before the last cell in use, and `\n` after a row
  that is not `wrapped`.
- `Look` holds the rest. `Entry` has the end of the text of a row, the end of
  its runs, its epoch, the number of its cells, and its tags. A run is a length
  of up to 255 cells in `lengths` and a `StyleId` in `ids` with a bit that
  tells blank cells from written spaces. A row of the default style without
  blank cells inside has no runs. An entry of `lengths` that is 0 marks a word
  of `ids` with one bit for each of 32 columns, set for the spacer cells of
  wide characters, and `extras` holds the `Extras` of the few rows that have
  them.
- A row of the default style is packed 8 cells at a time. The code points of
  the cells are gathered into one word, and a check of that word tells whether
  all 8 are ASCII. A run of wide characters of 3 bytes in UTF-8 is packed 4
  characters at a time. Every other cell takes the path of one character at a
  time.
- `front` numbers the oldest row, and a full `History` drops a row by adding 1
  to it. The block leaves when its last row does, and the memory of its text
  with it, unless a `Finder` still shares it.
- A taller screen takes rows back with `Grid::pull`, which unpacks them, and
  the snapshot, the selection, and `Scene` read a packed row through `Line`.

```mermaid
flowchart LR
    feed["Line feed at the bottom"] --> limit{"History limit above 10,000"}
    limit -- no --> stow["Row::stow into the ring"]
    limit -- yes --> push["History::push"]
    stow -- "Term::pack after 10 s without output" --> push
    push --> plain{"Default style and ASCII"}
    plain -- yes --> group["8 cells at a time into the text"]
    plain -- no --> runs["Text, style runs, and spacer bits"]
    group --> open["Open block"]
    runs --> open
    open -- "256 rows and the end of a logical line" --> seal["Block with its text in an Arc"]
    seal --> finder["Stream of Finder"]
    seal --> line["Line, for the view and the text"]
```

## Output since a position

`Term::position` and `Term::since` in `find/fresh.rs` answer
`dartel read --position` and `dartel read --since`. `Grid::epoch` is a counter
that starts at 1, and `Grid::row_mut`, the way to every edit of a row,
stores it in `Row::epoch`. `Term::position` returns the counter and raises it
by one, so a row written before the call has an epoch up to the returned
position, and a row written after it a larger one. A row that scrolls in blank
has epoch 0 until something is written to it.

`Term::since` finds the first row with an epoch above the position, goes back
to the start of its logical line, and copies the text from there to the last
row with text. Nothing is kept for a reader, and a row carries its epoch
through scrolling, into the scrollback, and through a resize, where a reflow
gives every row of a logical line the largest epoch of its rows, so a position
stays valid through all of them. `Term::reset` carries the counter over. Both
grids count together, and while the alternate screen is active, the changed
rows of the primary screen come first and those of the alternate screen after
them. A position that the counter has not passed was never returned, and
`Term::since` answers `None` for it.

`Grid::lost` is the largest epoch of the rows that the history limit dropped,
which `Grid::turn` and `Grid::leave_stale`, the cut to the history limit after
a resize, update. `History::lost` adds the epochs of the
packed rows that were pushed out, and reads those of the oldest block only
when it is asked or when the block leaves. When the larger of both is above
the position, rows were dropped before the reader saw them, and `Fresh::lost`
is set. Rows that a program erases, as `CSI 3 J` does, are not counted, and
neither are those that leave the alternate screen.

## Text that a wait looks for

`Term::seen` and `Term::watch` in `find/watch.rs` answer
`dartel wait --text`. A `Seen` holds the text of the rows of the screen,
from the start of the logical line at its top, with the `Stamp` of the grid,
once for the primary screen and once for the alternate screen while it is
active. `Term::watch` moves those rows by `Grid::scrolled_since` and compares
each row from the first one to the last one with the text it had. The part of
a row behind the common start of the two texts is new, and so is every row
after the last seen one, so a line that grows is new only at its end. The
text is searched with `memchr::memmem::Finder` of `hc-internal`, and a match
counts when at least one of its bytes is new. The epochs of `Term::since` do
not tell that, because they mark a whole row.

The rows of the command line, from a row that `OSC 133 ; B` marked to the row
that `OSC 133 ; C` marked, or to the end while no command runs, are left out,
so the echo of a command does not end the wait for its output. After a match,
the `Seen` keeps the text up to the end of the match and the older text of the
rows below, so the next search finds what follows it. Without a match, it
takes the rows as they are. When the scrollback dropped all of the seen rows,
every row that is left is new. When `Grid::scrolled_since` cannot follow the
stamp, as after a resize, only the rows of the screen are searched, all as new.

## Screen as JSON

`Term::screen_json` in `json.rs` writes the screen as one JSON object with
`to_string` of `hc_internal::json`, for `dartel read --json`. It reads
`Grid::row`, the rows that the program writes to, so the scroll position of
the view changes nothing. A row ends at its last occupied cell, and a row
without one is left out, so a screen that a program filled with a background
color stays short. The cells of a row are split into runs where the
foreground, the background, or the attributes change, and a run of the
default style is only in the text of the row. Links and underline colors are
not reported and split no run. While `Modes::REVERSE_VIDEO` is on, `reverse`
of every run is flipped, as `look` of `dartel-render` flips the drawn cells.

## Replay of an output

`replay.rs` holds what `dartel read --output` needs to print an output whose
first rows have left the scrollback. The reader thread keeps the bytes of the
output as they came, and a `Replay` turns them into text when a request asks.

- `Term::follow_output` turns the marks on. A `Mark` is noted at the end of
  `OSC 133 ; C` as `Start`, at `OSC 133 ; A` as `End`, at `ESC [ 3 J` on the
  primary screen as `Clear`, and at a full reset as `Reset`. While a mark waits,
  `Perform::paused` is true, so `Parser::advance_until_paused` stops right after
  the shell mark, and the bytes on both sides of it are told apart.
  `Term::take_mark` takes the mark, and `Parser::advance` drops it and goes on.
  Printing and scrolling do nothing for the marks.
- The parser does not stop inside a run of CSI sequences, so a `Clear` is taken
  only at the end of the bytes at hand. When another mark follows it there, the
  two become `Reset`, because the place of the first one is no longer known.
- `Term::replay` copies the state that decides where text lands: the rows of the
  screen without styles, the cursor, the modes, the margins, the tab stops, the
  charsets, and the `Parser`, which may be inside a sequence. Its second
  argument adds the scrollback, which holds the rows written since a `Clear`.
  Only the tag of the last output row is copied, and the text starts at that
  row, or at the oldest row when no row has the tag.
- `Replay::advance` parses the bytes in steps of 1 KiB. Once more than 2,000 rows
  are above its screen, it writes the oldest ones as text the way `Term::text`
  does and keeps 1,000, so the memory does not grow with the output.
  `Replay::resize` applies a size that the tab took during the output, and
  `Replay::finish` writes the rest up to the next prompt row or the cursor.
- The `Graphics` of a `Replay` are sealed. They refuse an image that is sent as
  the path of a file, so a replay never reads a file and never deletes a
  temporary one. The rows of such an image are missing from the text.
- `Term::cut_output` sets the cut tag at the place where the rows of the screen
  start, or at the output row when it is still on the screen. Erasing the
  screen keeps the tag. `Replay::finish` with `cut` ends at the same place, so
  the text of the replay and that of `Term::output_after_cut` join without a gap
  or a repeated line as long as the row with the tag is in the scrollback.

## Snapshot

`Term::snapshot` in `snapshot.rs` writes the state of a terminal as bytes.
Fed through `Parser::advance` into a new `Term` with the same lines, columns,
and history limit, they rebuild the scrollback and the visible rows with
their text, wide characters, combining marks, styles, links, wrap flags, and
OSC 133 tags, the primary screen and the alternate screen, the cursor with
its pending wrap, the pen, the saved cursor of each screen, the modes, the
scroll region, the tab stops, the character sets, the kitty keyboard stacks,
the palette changes, the title, the OSC 7 directory, the progress, the
running command, the last status, and the list of commands, which
`OSC 133 ; H` carries. The bytes sit between `?2026h` and `?2026l`, so
synchronized update ends off, and they hold no query and no
OSC 52, so the receiver sends no reply and the clipboard stays untouched.

Each output row goes out with `C` and the number of its command. One
`OSC 133 ; H` per command follows after the last of these marks, because a
number of `C` does not count while a command runs. So the receiver lists every
command once, also those whose output is gone, under the number that the
output rows carry.

A wrap flag comes only from a write that wraps, so each wrapped row is
written, wrapped by one more character, and the next row is written again.
A blank cell that keeps a full style, the half of a split wide character,
comes from writing a wide character over it and then overwriting its other
half. Scrollback rows are written on the top line and scrolled up with `SU`.
A cell that only mode 2027 builds, whose wide flag differs from the width of
its first character or which holds a mark with a width, is written between
`?2027h` and `?2027l`, and the mode itself is set with the other modes after
the screens.

The snapshot leaves out what no sequence sets or what belongs to the window.

- Images, their placements, and their tiles are out of scope.
- The scroll position of the view, the damage, and the pending replies are
  state of the window, not of the screen.
- The last printed character that `REP` repeats is not kept.
- The count of finished commands grows with each `D` mark the snapshot sends.
- The duration of a command that still runs goes on from the time of the
  snapshot, so the time it spent on the way to the receiver is missing.
- Link ids and style ids are numbered again, and the URIs and styles stay.
- The receiver keeps its own ambiguous width, base palette, base cursor,
  and clipboard setting, and measures each character by its own width rules.
- The cursor outside the scroll region in origin mode, or a pending wrap
  with autowrap off, comes only from `DECRC`, so the cursor keeps its place
  but loses that state.
- A pending wrap on a row whose last cell is blank is lost.
- On a screen of one or two lines, the wrap flag of the bottom row, and on a
  screen of one line, a styled blank in the last cell of a wrapped row, are
  lost.
- A row of styled blanks only keeps a plain last cell.
- The running command and the last status are set by marks on rows where
  they change nothing else, or on a visible row without marks that is
  deleted again, and when neither exists they can differ.
- Combining marks on blank cells are dropped, and the marks of a row are
  kept in column order.
