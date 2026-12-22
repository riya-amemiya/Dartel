# Search

`Finder` of `dartel-term` keeps the text of the scrollback and the screen
between searches, in one byte buffer with the start offset of each row. A row
that is not `wrapped` ends with `\n`, so a match can cross a soft wrap and
cannot cross a hard line break. The matches are byte ranges in that buffer,
and `Finder::spans` maps the matches of the asked lines to line and column,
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

`Finder::scan` needs no lock. It scans from the end of the last scan to the
end of the buffer and stops at the limit of matches, so the matches are the
first ones of the text, and a row that leaves the scrollback makes room for
the scan to continue. `Finder::set_query` drops every match and starts the
next scan at the first row.

```mermaid
flowchart TB
    key["Key in the search prompt"] --> follow1["Term::follow under the lock"]
    follow1 --> query["Finder::set_query"]
    query --> scan1["Finder::scan of the whole buffer without the lock"]
    frame["Each frame while the prompt is open"] --> follow2["Term::follow under the lock"]
    follow2 --> scan2["Finder::scan of the changed text without the lock"]
    scan2 --> follow3["Term::follow under the lock of the frame"]
    follow3 --> spans["Finder::spans of the visible lines"]
    spans --> scene["Overlay of Scene::compose"]
```

`Grid` counts every row that leaves the top of the screen in
`Grid::scrolled`, and `Stamp` keeps that count, so `scrolled_since` gives the
exact number of rows even when more rows than the grid holds go by between
two frames. `Term::reset` carries the count over to the new grid.

The search prompt of a pane keeps its `Finder` while it is open, and an empty
prompt sets no query, so nothing is scanned. A key runs
`Term::follow`, which reads only the changed rows after the first key, then
scans the whole buffer outside the lock. Each frame runs `Term::follow` and
scans the new text before it takes the lock of the frame, and then runs
`Term::follow` again under that lock, so the matches on the screen belong to
the rows that the frame draws. Rows that arrive between the two leave text
unscanned, and `Finder::pending` asks for the next frame. Only the matches of
the visible lines are mapped to columns.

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
as context, so `^` and word boundaries see the text before the offset. The
chunks of a parallel search come from `split_chunks` of `hc-internal`, and the
number of workers from its `tree_threads`.
