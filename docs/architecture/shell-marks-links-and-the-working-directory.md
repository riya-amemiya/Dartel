# Shell marks, links, and the working directory

- OSC 133 writes shell marks into `Row::tags`. `A` tags the cursor row as a
  prompt and `C` tags it as the start of output. `D` with an exit code other
  than 0 tags the nearest prompt row at or above the cursor as failed. A
  reflow moves the tags of a logical line to its first row, and the marks are
  ignored on the alternate screen.
- `B` tags the cursor row as the start of input and keeps the column of the
  cursor in `Term::input`, one past the last column while a wrap is
  pending. `A` sets `Term::click` from its parameters: `click_events=1`
  asks for `Click::Report`, `cl=m` or `cl=line` for `Click::Arrows`, and any
  other `A` for `Click::Off`. `C` sets `Click::Off`.
- `Term::prompt_click` answers what a click on a point sends while no
  command runs and the primary screen shows. With `Click::Arrows` it gives
  `PromptClick::Arrows` with the signed count of characters between the
  cursor and the clicked cell in the logical line of the cursor, counted
  from the input row at or above the cursor. A click before `Term::input`
  counts to the start of the input, a click past the text counts to its end
  or to the cursor, whichever is further, a click on the right half of a
  wide character counts to its left half, and the blank that a wide
  character leaves at the end of a wrapped row is not counted. A click off
  that logical line, on the cursor, or on a line without an input row gives
  nothing. With `Click::Report` it gives `PromptClick::Report` with the point
  on the screen when the point is on the screen, at or below the last prompt
  row, and no output row lies between that prompt and the cursor.
  `Snapshot` writes `A` with the parameters of `Term::click` and `B` at
  `Term::input` on the input row, so an attached view answers clicks as the
  host does.
- `C` sets `Term::running`, and `A` and `D` clear it. A full-screen
  application that a command started keeps it set, because the marks are
  ignored on the alternate screen.
- `D` sets `Term::last_status` to its exit code when the code is a number
  that fits in an `i32`, and to nothing otherwise, and `C` clears it. The
  field is an `Option<i32>` because an `Option<i64>` took the first place in
  the layout of `Term`, ahead of the `StyleTable`, and `Term::intern` paid
  one more instruction per call to reach the table.
- `Term::input_line` tells `dartel run` whether the shell in the tab takes a
  command. It looks for the last input or output row at or above the cursor.
  An output row, no such row, and the alternate screen give
  `InputLine::Unmarked`, and an input row gives `InputLine::Empty` when the
  cursor is at `Term::input` on a blank cell, and `InputLine::Typed`
  otherwise. While `Term::running` is set or a trace runs, the answer is
  `InputLine::Running`.
- `Trace` in `trace.rs` captures the output of one command for `dartel run`.
  `Term::trace` arms it at an empty input line, and `Term::shell_mark` passes
  every later mark to `Term::trace_mark`, so a byte that is not part of a mark
  costs nothing. The first `C` keeps the row of the cursor and the time, and
  `D`, or an `A` without a `D`, copies the text from that row to the cursor
  with the status and the duration into a `Captured`. The copy is made inside
  the parser, because the reader thread can parse the end of the command, the
  prompt, and the start of the next command in one read, before a request
  thread gets the lock. bash prints a `C` before each line of a pasted command
  and one `D` at the end, so a `C` before the next `B` goes back to the running
  state with the first row, and only `B` settles the trace. An `A` on a lower
  row before any `C` means that the shell refused the command, as after a
  syntax error, while zsh prints an `A` on the same row when it draws its
  prompt again.
- The start row is kept as a line and a `Stamp`, and `Grid::scrolled_since`
  tells how many rows left the scrollback since then. When the start row is
  among them, the output starts at the oldest row and `Captured::cut` is set.
  After a resize, which ends a stamp, the output starts at the last output
  row, and after a program cleared the screen, at its top. zsh and fish end
  output without a last newline with a mark of their own before `D`, an inverse
  bold `%` or `#` or a U+23CE with blanks up to the end of the row, and the
  copy leaves that mark out.
- OSC 9 with a message and OSC 777 with `notify` set the same flag as the
  bell. OSC 9 with `4` as its first parameter reports progress instead:
  `Term::progress_command` sets `Term::progress` from the state and the
  value, keeps the previous value for an error, a pause, or an indeterminate
  state without one, caps the value at 100, and ignores an unknown state. `A`
  clears the progress.
- `Term::prompt_before`, `Term::prompt_after`, and `Term::last_output` read
  the tags for the prompt shortcuts and the copy of the last output.
  `Term::take_mark` tells the start and the end of an output to the code that
  keeps its bytes. `Scene`
  draws a bar in palette color 9 in the left padding of a failed prompt row.
- `C` keeps the number of the command in the `Extras` of the output row,
  beside the marks and the tiles, and with a `cmdline_url` parameter of at
  most 4096 decoded bytes also the command line. A reflow moves both with the
  tags to the first row of the logical line, `Row::clear` and `Row::reset`
  drop them with the tags, and `Row::prune` keeps `Extras` while the number is
  set.
- `Term::commands` lists the last 1,000 commands for `dartel history`, the
  oldest first. `C` adds a `Command` with the next number, the command line,
  and the time, and `D` ends it with its duration and exit code. `A` and
  another `C` end a command that still runs without an exit code. A session
  that ends calls `Term::end_command` with the exit code of the shell, or with
  none when it knows none. Numbers count from 1 and never change, and
  `Term::reset` and a cleared scrollback leave the list as it is. The duration
  comes from an `Instant`, so a clock that is set while a command runs does
  not change it.
- Without `cmdline_url`, as in bash, the command line of the record is the
  text between `Term::input` on the nearest tagged row above the output row
  and that output row, when that row carries `B`. `Term::typed` reads it only
  for the record, so the output row and Run Command Again still know no
  command line.
- `Term::command_output` finds the row with the number of a command, from the
  newest row up, and copies the text from there to the row before the next
  prompt or output row. It reads the primary screen also while the alternate
  screen shows. It gives nothing when that row left the scrollback or was
  cleared, and an empty text when a prompt was written on the same row,
  because the command printed nothing.
- `OSC 133 ; H` with a number, the start in milliseconds since 1970, the
  duration so far in milliseconds, the exit code or nothing, `1` while it
  runs, and the percent-encoded command line adds a record to the list, and
  `C` with `number=N` tags a row with a number and adds none. `Snapshot` writes
  both, and no shell does. `H` is ignored while a command runs and for a
  number that is not above the last one, and `C` takes the next number while
  a command runs, whatever `number` says.
- `Term::focused_command` names the output row of the command that the
  command actions work on: the last one at or above the cursor while the view
  is at the bottom, and otherwise the first output row after the prompt at or
  above the first visible line, up to the next prompt. `Term::output_of`
  gives the span of its output, `Term::command_line` its command line, and
  `Term::sticky_line` the row above it while that row is above the screen
  and the first visible line is still in the output.
- OSC 7 stores the host and the percent-decoded path of a `file` URL, and
  `Term::directory` returns them.
- The scripts in `crates/app/dartel/shell` print these marks for zsh, bash, and
  fish. `include_str!` embeds them in the binary, and `dartel shell NAME`
  prints one. `Session::spawn` passes `std::env::current_exe` to
  `Starter::login_shell` of `dartel-pty`, or to `Starter::program` for the program of
  `shell.program`, which sets `DARTEL_BIN` to that path when it is
  absolute and removes the variable otherwise, so the line in a startup file
  finds the executable inside `Dartel.app`. It also sets `DARTEL_SESSION` to
  the session id, and `DARTEL_SOCKET` to the path of the control socket
  while it is open, and removes `DARTEL_SOCKET` otherwise. `LANG` gets the
  `Language::locale` of `interface.language`, which is `ja_JP.UTF-8` for
  Japanese, whatever `LANG` Dartel itself has. English has no locale, so
  the shell keeps the variables of Dartel, except that macOS sets
  `en_US.UTF-8` when Dartel has none of `LC_ALL`, `LC_CTYPE`, and `LANG`.
- Each script prints `A` from the hook that runs before the prompt and `C`
  from the hook that runs before a command: `precmd` and `preexec` in zsh,
  `PROMPT_COMMAND` and `PS0` in bash, and the `fish_prompt` and
  `fish_preexec` events in fish. The command hook sets a flag, and the
  prompt hook prints `D` with the exit status only while the flag is set, so
  an empty command line and the first prompt print no `D`. The prompt hook
  prints OSC 7 when `PWD` differs from the last reported directory. The path
  keeps ASCII letters, digits, and `/ . _ ~ -`, and every other byte becomes
  `%XX`. The host is `$HOST`, `$HOSTNAME`, or `$hostname`, which Dartel
  compares with the `uname` node name. bash prepends its hook to
  `PROMPT_COMMAND` so that `$?` is still the status of the command, and its
  `PS0` sets the flag through an arithmetic expression in a substring length
  that expands to nothing. A bash without `PS0` prints neither `C` nor `D`.
- The zsh and bash scripts print `A;cl=m` and add `B` to the end of `PS1`
  when `PS1` does not hold it yet, inside `%{ %}` in zsh and `\[ \]` in
  bash, so the width of the prompt stays the same. The fish script prints
  `A;click_events=1` when `$version` is 4.1 or later, because fish moves its
  own cursor on such a click from that release on, and a plain `A`
  otherwise. fish prints `B` itself from 4.3 on. For an older one, the script
  copies `fish_prompt` to `__dartel_shown_prompt` at the first prompt, after
  the startup files have defined it, and defines a `fish_prompt` that calls
  the copy and prints `B`.
- OSC 8 interns the URI in a table of `Term` and stores its id in the `Style`,
  so a link adds no bytes to a cell. The table, `Links`, holds 65535 URIs of
  at most 4096 bytes each, and `Scene` underlines the cells that carry a link
  id. When a new URI finds the table full, `Term::release_links` reads the
  styles of the cells from the newest row to the oldest, on both screens, and
  frees the ids that no cell, pen, or saved cursor uses. It keeps at most
  49149 links, so when the scrollback shows more than that, the oldest rows
  lose their links and keep their text and colors.
- `Term::target_at` resolves a point for a modified click. A cell with an OSC
  8 link gives that link when its scheme is `http`, `https`, `ftp`, `file`, or
  `mailto`, and nothing otherwise. Without a link, `dartel_search::url_at`
  looks for a URL around the point in the logical line, and the word under
  the point is the last candidate, as a path. `opener` runs `open` or
  `xdg-open` and waits for it on a `dartel-open` thread. On a click, a
  `file://` URL whose host is empty, `localhost`, or `View::host` becomes the
  percent-decoded path of `opener::local_file`, which opens only when it
  exists, so the opener never sees the host. Other URLs go to the opener as
  they are.
- `Term::link_at` gives the same target with its span, and `Term::target_at`
  is that target alone. An OSC 8 link covers the run of cells around the
  point with the same link id, through `Term::run_at`, which also finds the
  word of `Term::word_at`. A URL covers the cells of its byte range in the
  logical line, and a path covers the cells of the path that `path_candidate`
  keeps, both mapped back by `Term::reach`. While the modifier of a link
  click is held and the pointer is over the text of the window,
  `View::redraw` asks `View::hovered` for the span and passes it as
  `Overlay::link`. `View::hovered` and the click share `View::aimed`, which
  keeps a path only when `opener::resolve` finds it on disk and a local
  `file://` URL only when its file exists, so the span and the pointing hand
  show exactly where a click opens something. `View::aimed` reads the point
  under the pointer before it locks the terminal, because the lock is not
  reentrant, locks it only for `Term::link_at`, and checks the disk after the
  lock is released. `Scene::compose_link` shades the span and underlines it
  in palette color 12 after the search matches. A change of the modifiers,
  a pointer move to another cell with the modifier held, and the pointer
  leaving the window request a frame.
- `Term::tail` gives the span of the last lines up to the last row with an
  occupied cell, so the blank rows at the bottom of the screen are left out,
  and `dartel read` copies it with `Term::text`.
- `Term::text` copies a `Stream` selection and ends a row with `\n` unless it
  is `wrapped`. `Term::block_text` copies a `Block` selection, takes the
  columns of `Term::block_columns` from every row, and puts `\n` between rows.
  Both stop a row at its last occupied cell and keep combining marks with
  their cell.
- `Term::word_at` and `Term::line_at` give the spans of a double click and a
  triple click. A word ends at a space, a tab, or one of
  `` " ' ` ( ) [ ] { } < > | ; , ``.
- `Term::next_word` and `Term::previous_word` give the first cell of the next
  and the previous word for w and b of copy mode, with the same word cells as
  `Term::word_at`. A word starts at a word cell after a cell that is not one,
  and at the first column of a row that does not continue a wrapped row, so
  both cross rows and the scrollback. They return `None` past the last or
  before the first word.
