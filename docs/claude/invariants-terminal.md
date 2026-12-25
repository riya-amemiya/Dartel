# Invariants of the Parser, the Terminal State, and the Grid

- `Cell` is 8 bytes, one `u64` whose zero value is the default cell. Do not
  add a field without measuring throughput.
- `Row::used` is an upper bound on the leading cells that differ from the
  default cell, and `Row::wide` is set once a wide character was written.
  Every method of `Row` that writes cells keeps both, because clearing a row,
  the check for a split wide character, and `Scene::compose_row` rely on
  them. `Scene::compose_row` reads no cell past `Row::used`.
- `Row` is 40 bytes. Combining marks, image tiles, and the number and the
  command line of the command whose output starts on the row live in
  `Extras` behind `Row::extras`, which is `None` unless the row holds one of
  them. A method that can empty them calls `Row::prune`, because
  `Row::release` takes the slow path for every row whose `extras` is set. Do
  not add a field without measuring throughput. The wrap flag is the bit
  `WRAPPED` of `Row::tags`, which `Row::tags()` leaves out, because the
  epoch took the last free bytes of the 40.
- The number of a command never changes and is never given twice, because
  `dartel read --command` finds the output by the number that
  `dartel history` printed earlier. `Commands::start` alone gives new numbers,
  `Term::reset` carries `Term::commands` over the new `Term` it builds, and
  only a snapshot writes `OSC 133 ; H` and the `number` of `OSC 133 ; C`,
  which bring the numbers of the host to an attached view. A `C` that a shell
  prints tags its row with the number of the record it starts.
- `Grid::row_mut` stores `Grid::epoch` in the row, which is how `Term::since`
  finds the rows written after a position, so an edit of the text of a row goes
  through it and never through `Grid::rows`. A path that drops a row because of
  the history limit raises `Grid::lost` to the epoch of that row, which
  `Grid::lose` does for a cut after a resize and `History::lost` for the rows
  that `History::push` and `History::shed` push out, and one that blanks a row without a write
  sets its epoch to 0. A path that replaces a grid keeps the epoch of the old
  one with `Term::count_epochs_from`.
- `Grid::rows` is a ring of `Row`s. `Grid::slot` maps an index into it to its
  place in the `Vec`, and a method that changes the number of its rows calls
  `Grid::settle` first. It holds the screen and, when the history limit is at
  most `RECENT`, 10,000 rows, the scrollback. With a higher limit it holds the
  screen alone, and `Grid::pack_first` packs every row that leaves the screen
  into `Grid::old`, a `History`, whose rows come before those of the ring.
  `Term::rewrap` and `Term::pack` pack the rows of a low limit too, so no code
  takes `old` for empty because the limit is low. `Term::pack` changes no row
  number, epoch, or `Stamp`, and it runs only for a pane whose output has
  stopped, because packing each row while output arrives made it slower.
- `Grid::absolute` and `Grid::span` return a `Line`, which is a `Row` of the
  ring or a packed one. Take the tags, the text, the tiles, the epoch, and the
  occupied width from the `Line`, and call `Line::row` only for the cells,
  because it builds a new `Row` from a packed one. A loop over many rows goes
  through `Grid::span` or `Grid::rows` and not through `Grid::absolute`, which
  looks up the block of each row.
- A packed row gives back the cells up to the last one that differs from the
  default cell, the marks, the tiles, the command, the tags, and the epoch of
  the row. A new flag bit of `Cell` or a new field of `Row` or `Extras` needs
  its place in `Open::append`, `Open::push_plain`, and `Kept::decode`, and
  `history_test.rs` compares the rows of a long scrollback with those of a
  short one.
- The text of a `Block` is the text that `Finder` searches, byte for byte what
  `push_cells` writes for the row, and a row that is not wrapped ends with
  `\n` in it. A block ends with the last row of a logical line unless it has
  512 rows or a resize split it there, and `Stream::share` joins the texts of
  the blocks that a logical line runs through, so every text that a search
  reads ends at a hard line break.
- `Grid::scrolled` is the number of rows that left the top of the screen,
  computed as `passed + head`. `Grid::advance` moves `head` and adds the
  number of rows to `passed` only when `head` wraps, `Grid::feed` adds one to
  `passed` for each row it pushes, and `Grid::settle` adds `head` to `passed`
  before it puts `head` back to 0. `Grid::scrolled_since` reads the
  rows that entered and left the scrollback from that count, so a new path
  that moves a row into the scrollback keeps it exact too. `Term::reset`
  carries the larger count of both grids over to the new grid with
  `Grid::count_from`, so a `Stamp` taken before the reset counts the old rows
  as dropped. `Finder` keeps the text of scrollback rows between frames, so a
  row of the scrollback never changes its text.
- After `Term::resize_view` the first rows of the scrollback, which
  `Grid::stale` counts, keep the line breaks of an earlier width and can be
  wider than the grid until `Term::rewrap` runs. Code that reads or numbers
  rows above the view calls `Term::rewrap` first. `Grid::take_stale` takes the
  count before a change to the rows, and `Grid::leave_stale` stores it with a
  new `Stamp` after it, or cuts the scrollback to the history limit when it is
  0. The rows that are counted end with the last row of a logical line, so a
  logical line is never rewrapped in part.
- A `Replay` parses the bytes of an output again and must place every character
  where the `Term` placed it. New state of `Term` that changes where text lands,
  such as a mode, a margin, or a width rule, is copied in `Term::replay`. A
  sequence that reads or changes anything outside the `Term`, as an image sent
  as the path of a file does, must do nothing in a `Replay`.
- The cut tag of a row survives `Row::clear` and `Grid::clear`, unlike the other
  tags, because `Term::output_after_cut` starts at it. A recycled row loses it.
  It can stay on a row of a later command line, so `Term::typed` masks it.
- A row of the scrollback in the ring whose cells up to the last one that
  differs from the default cell fill at most half of its width stores only
  those cells, and `Line::row` of a packed row holds no cell past that one,
  so `Row::cells` of a scrollback row can be shorter than the grid. Read a
  column of a row that can be in the scrollback through `Row::cell`, which
  gives the default cell past the stored cells, and take the width from the
  grid. `Row::stow` is how a row enters the scrollback of the ring in
  `Grid::turn`, `Grid::feed`, and `Grid::keep`, and `Row::assemble` builds the
  rows of a reflow at the same widths. A scrollback row that returns to the
  screen is widened by `Row::resize`. `Grid::scroll_up` calls `Row::stow` or
  `History::push` for each line, so measure throughput after changing one of
  them, with a history limit of 10,000 and with one above it.
- A change to `pen.style` is followed by `Term::restyle`, which makes the next
  character intern the style again.
- A wide character is a wide cell followed by a spacer cell. Row edits go
  through `Row::release`, which blanks the other half of a split wide
  character and drops combining marks in the edited range.
- Every change to visible content marks damage through `Term::touch` or
  `damage.full`. `Scene` rebuilds only damaged lines, so a missed mark leaves
  stale pixels.
- A linefeed that scrolls the whole screen moves the damage marks up with the
  rows and counts the rows in `Damage::shift` instead of setting
  `damage.full`, and `Scene` moves its cached lines by that count.
  `Term::reset_damage` follows every `Scene::compose`, because a shift that
  stays would move the cached lines twice. `Term::scroll_up` only reads
  `damage.full` while it is set, so measure throughput after changing it.
- The field `slide` of `Term` can hold the pixels of an earlier view while
  `display_offset` is 0, so read it through `Term::slide`, which gives 0
  there. The rows in view are `Term::visible_lines`, and `Term::visible_row`
  takes the row after the last one of the screen only while `Term::slide` is
  above 0. A path that shows a certain row calls `Term::scroll_to`, and one
  that moves the view by a distance `Term::scroll_display` or
  `Term::scroll_pixels`.
- A `StyleId` is an index into `StyleTable`, and ids change when the table is
  compacted. Nothing outside `Term` keeps a `StyleId` between frames.
- `Term::compact_styles` visits every cell of both grids, so it runs only
  when `StyleTable::limit` is reached. `Reclaim::finish` sets the next limit
  to at least twice the styles in use and at least one style for each 16
  visited cells. A limit that is not above the styles in use makes every new
  style visit all cells, which took about a second for a line of 200 cells
  with 65,536 styles in use.
- A new place that holds a `StyleId` in `Term` between two characters, as
  `Pen::id` and `Pen::blank` do, passes it through `Reclaim::keep` in
  `Term::compact_styles`.
- `Style::link` is an id of `Links`, and `Term::release_links` gives the id of
  a link that no cell shows to a new URI once all 65535 ids are taken. Nothing
  outside `Term` keeps a link id between frames, and a new field of `Term`
  that keeps a `Style` is passed to `Kept::keep` there, as `Pen::interned` and
  both `Saved::pen` are. `Kept` stops at 49149 links, so every release frees
  at least 16386 ids and the scan of the rows stays rare. When it stops, the
  cells of older rows lose their link through `StyleTable::unlink`, which
  clears the link of each such style and builds `slots` again before the id is
  used for another URI. That leaves thousands of equal styles, so
  `StyleTable::index` gives equal styles one slot.
- `spread` multiplies the upper half of a style key first, because the link id
  is in the top 16 bits of the key and a multiplication moves bits only
  upward. With the upper half last, the low 16 bits of the hash were the same
  for every link, and each new link searched through all earlier ones.
- `Outbox::trace` holds the command that `dartel run` follows. Only
  `Term::shell_mark` moves it on, and it copies the output at the end mark,
  before the parser reads the next byte, so a command that follows in the same
  read never replaces the output. Do not move the copy to the request thread,
  and do not check the trace in the write path. `Term::reset` carries the
  `Outbox` over, so `reset` in a traced tab still ends the trace. A trace that
  starts, moves on, or is taken calls `Term::rewrap` first, because it compares
  a `Stamp` and reads rows above the view.
- `Term::intern` reaches `StyleTable` at offset 0 of `Term`. A new field of
  `Term` that rustc places first costs an instruction per call there, so
  compare the instruction counts of the parser benchmark in callgrind after
  adding one. That is why `Term::last_status` keeps an `Option<i32>`, which
  sorts after the table, and not an `Option<i64>`.
- The NEON and SSE2 implementations of `scan::printable_run` return the same
  value as the scalar one for every input. Both read each chunk of 16 bytes
  as a little-endian `u128`, so the NEON one is built only on little-endian
  aarch64, and big-endian aarch64 takes the scalar one.
- `Term::ambiguous` is read once per `Term::write_chars` and `Term::write_char`
  call, which pick the instantiation of `write_run` or `write_one` for its
  value, so the setting costs two instructions per call. The `Wide` arm of
  `Term::write_chars` calls `std::hint::cold_path`, because while both arms
  were equally likely, rustc stopped inlining `width` into the loop of the
  `Narrow` arm, which cost 7% of the instructions of the `cjk` input of the
  throughput benchmark in callgrind. `wide_width` is a function of its own,
  because a `width` with a const generic was not inlined into `write_run`
  for either value. Compare the instruction counts of the `cjk` input with
  `ambiguous=wide` and without it after a change to the write path.
  `Term::write_ascii` is the same as before the setting, and `write_one`
  gives a character of the DEC special graphics set one cell, so neither the
  ASCII path nor the line drawing of curses changes with
  `font.ambiguous-wide`. `wide_width` keeps
  the characters that `Scene` draws as masks, U+2500 to U+259F and U+E0B0 to
  U+E0B3, at one cell, because a mask covers one cell. `Term::reset` carries
  `Term::ambiguous` over the new `Term` it builds.
- While mode 2027 is off, the write path pays one test of `Modes::GRAPHEME`
  in `Term::write_chars` and one in `write_one`, each with
  `std::hint::cold_path` on the side of the mode, and one store of
  `Term::cluster` in `write_one`, so measure throughput after changing them.
  `Term::cluster` names the cell that `write_one` wrote last, and a character
  with a width joins only that cell. `execute`, `esc_dispatch`,
  `csi_dispatch`, `osc_dispatch`, `hook`, and `apc_dispatch` of `Perform`
  clear it, and so do `Term::resize_view` and the part of
  `Term::write_ascii` that wraps, so a cell that another write or a scroll put
  before the cursor never takes a joined character. The single-line path of
  `Term::write_ascii` leaves it as it is, because the cursor stays after the
  copied text. `Term::reset` carries `Term::graphemes` over the new `Term` it
  builds, and the panes of `dartel-mux` refuse the mode.
- An answer to XTGETTCAP or DECRQSS never repeats bytes of the query except a
  name that consists of hexadecimal digits, because the reply is typed into
  the shell. `TN` and `name` in `CAPABILITIES` of `request.rs` are the `TERM`
  that `dartel-pty` sets, and an entry is added only for a sequence that
  `Term` implements.
- `Term::base_shape` and `Term::base_blink` hold the cursor of the settings.
  DECSCUSR 0 and `Term::reset` return to them, and `Term::reset` carries them
  over the new `Term` it builds. `Term::set_default_cursor` moves the cursor
  to the new values only while it still has the earlier ones, so a cursor
  that a program set survives a change of the settings.
