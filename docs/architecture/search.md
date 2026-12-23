# Search

`Finder` of `dartel-term` keeps the text of the scrollback and the screen
between searches, in one byte buffer with the start offset of each row. A row
that is not `wrapped` ends with `\n`, so a match can cross a soft wrap and
cannot cross a hard line break. The matches are byte ranges in that buffer,
and `Finder::marks` maps the matches of the asked lines to line and column,
which accounts for wide characters and combining marks.

`Term::follow` brings the buffer up to the grid under the lock of the `Term`.
It asks `Grid::scrolled_since` how many rows left the scrollback since the
last `Stamp`, drops their text and their matches from the front, and keeps
the rows that were already in the scrollback, because the text of a
scrollback row never changes. It reads the rows after them again, which are
the screen and the rows that entered the scrollback, and compares each with
its text in the buffer. From the first row that differs, the text is
replaced, and the matches from the start of its logical line on are dropped
and scanned again. A resize, an erase of the saved lines, and the switch to
the other screen make `scrolled_since` return `None`, and the whole buffer is
read again.

`Finder::scan` needs no lock. The matches it keeps are those of one range of
the text, `scanned`, which is empty and lies at the end of the buffer after
`Finder::set_query`. `scan` first takes in the text that arrived after the
range, and then goes back from its start until it has found the limit of
10,000 matches or reaches the first row, so a new query finds the newest
matches first and a query with many matches reads only the end of the text.
The newest match is the current one.

The current match is kept as an offset in the text, so output that arrives
and rows that leave the scrollback do not move it to another match. When the
row that holds it is replaced, the offset stays in that row, and the last
match that starts at or before it becomes the current one.

`Finder::step` moves to the next older or newer match. At the first or the
last match of the range it scans up to 10,000 matches more in that direction,
so every match of the scrollback can be reached. At the oldest and at the
newest match of the text it wraps around, and when the range does not cover
the text, the range moves to the other end and is scanned from there.
`Finder::partial` tells that the range does not cover the text, and the prompt
then draws a `+` after the number of matches, as in `10000/10000+`.

```mermaid
flowchart TB
    key["Key in the search prompt"] --> follow1["Term::follow under the lock"]
    follow1 --> query["Finder::set_query"]
    query --> scan1["Finder::scan from the last row back without the lock"]
    frame["Each frame while the prompt is open"] --> follow2["Term::follow under the lock"]
    follow2 --> scan2["Finder::scan of the changed text without the lock"]
    scan2 --> follow3["Term::follow under the lock of the frame"]
    follow3 --> spans["Finder::marks of the visible lines"]
    spans --> scene["Overlay of Scene::compose"]
```

`Grid` counts every row that leaves the top of the screen in
`Grid::scrolled`, and `Stamp` keeps that count, so `scrolled_since` gives the
exact number of rows even when more rows than the grid holds go by between
two frames. `Term::reset` carries the count over to the new grid.

The search prompt of a pane keeps its `Finder` while it is open, and an empty
prompt sets no query, so nothing is scanned. A key runs
`Term::follow`, which reads only the changed rows after the first key, then
scans from the last row back outside the lock. The view moves only when the
current match lies outside of it. Each frame runs `Term::follow` and
scans the new text before it takes the lock of the frame, and then runs
`Term::follow` again under that lock, so the matches on the screen belong to
the rows that the frame draws. Rows that arrive between the two leave text
unscanned, and `Finder::pending` asks for the next frame. Only the matches of
the visible lines are mapped to columns. When the view shows lines outside of
the scanned range, `Finder::marks` searches those lines alone, so a match on
the screen is marked wherever the view is.

```mermaid
flowchart LR
    rows["Rows of scrollback and screen"] --> flat["One byte buffer with row start offsets"]
    flat --> big{"1 MiB or more and two or more workers"}
    big -- no --> single["Scan on the calling thread"]
    big -- yes --> split["Split at line terminators"]
    split --> workers["Scoped threads, one per chunk"]
    single --> hits["Byte ranges of the matches"]
    workers --> hits
    hits --> map["Map the visible matches to line and column"]
    map --> spans["Spans"]
```

`search::Query` wraps the `RegexMatcher` of `hc-internal`, built in multi-line
mode with `\n` as the line terminator. A query that is one plain string,
matched case-sensitively or under smart case with an uppercase letter, runs
`memchr::memmem::Finder`. Everything else runs `re::Regex` of `hc-internal`.
Smart case folds only when the literal characters of the query have no
uppercase letter, so an uppercase letter inside an escape such as `\S` does
not count. `find_from` starts at a byte offset and reads the bytes before it
as context, so `^` and word boundaries see the text before the offset.
`find_before` returns the last matches of a byte range. It searches blocks of
whole lines, the last block first, and stops at the block that reaches the
limit. A block has about 64 KiB, and after a block without a match the next one
is twice as long, up to 1 MiB, so text without a match is read as fast as in
one piece. The chunks of a parallel search come from `split_chunks` of
`hc-internal`, and the number of workers from its `tree_threads`.
