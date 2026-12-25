# Tabs

One window holds a list of tabs and draws the active one. A tab holds one or
more panes, each a session with its own title, selection, and search state,
and [Panes](panes.md) describes how a tab is split. The window, the `Gpu`,
and the `Scene` are shared by all tabs of the window.

```mermaid
flowchart TD
    key["Command+T or Ctrl+Shift+T"] -- Place::Beside --> spawn["Spawn a session with the next id"]
    plus["Click on Part::New"] -- Place::End --> spawn
    spawn --> place{"Place"}
    place -- Beside --> beside["The new tab takes the place right of the active tab"]
    place -- End --> last["The new tab takes the last place"]
    beside --> active["The new tab becomes the active tab"]
    last --> active
    click["Click on Part::Tab"] --> active
    click --> twice{"Second click on the same session within 500 ms"}
    twice -- yes --> rename["Ask::Rename with the session id and the heading"]
    rename -- Enter --> label
    rename -- Escape --> same["Keep the title"]
    twice -- no --> wait["Grip::Waiting until 500 ms after the press"]
    wait -- release --> loose["Grip cleared"]
    wait -- deadline or a pointer move after it --> grab["Grip::Holding and a grabbing pointer"]
    grab --> shift["The active tab moves to the place under the pointer"]
    shift -- pointer move --> shift
    shift -- release or loss of focus --> loose
    digit["Command or Ctrl+Shift with a digit"] --> active
    cycle["Command or Ctrl+Shift with Left or Right"] --> active
    shut["Command+W or Ctrl+Shift+W in the last pane"] --> busy{"Term of a pane running or a foreground process group other than its shell"}
    cross["Click on Part::Close"] --> busy
    busy -- no --> close
    busy -- yes --> ask["Ask::Close or Ask::Tab with the session id on the banner"]
    ask -- Enter --> close
    ask -- Escape --> keep["Keep the tab"]
    focus["dartel focus"] --> active
    remove["dartel close of the last pane"] --> close
    name["dartel title"] --> label["Label and window title from the set title, or from the shell title when it is cleared"]
    active --> stale["Scene drops its cached rows"]
    wake["Signal Wake with a session id"] --> which{"Session of a pane that is shown"}
    which -- yes --> frame["Request a frame"]
    which -- no --> drain["Take the title, the bell, and the running state"]
    exit["Signal Exit with a session id"] --> held{"Session held an exit"}
    held -- no --> only{"Last pane of the tab"}
    held -- yes --> stay["Write the exit line, set Pane exit, gray or red dot, exited title"]
    stay -- "key that encodes, IME text, or a close" --> only
    only -- yes --> close["Remove the tab and reap its shells"]
    only -- no --> rest["Remove the pane and give its space to its neighbor"]
    close --> left{"Tabs left"}
    left -- yes --> active
    left -- no --> quit["Close the window"]
```

- Every session has an id, and `Signal::Wake` and `Signal::Exit` carry it, so
  a signal finds its window and its tab after other tabs and windows have
  closed.
- A wake-up from a background tab draws no terminal content. The UI thread
  takes the title change, the bell, and the progress change from that `Term`
  and the running state from `Session::running`, and redraws only when the tab
  label, the tab state, the progress, or the mark of input through the control
  socket changed. An OSC 52 write of that tab
  reaches the clipboard through the reader thread, not through this wake-up.
- `View::typed` holds `Tab::typed` of each tab for the `Chrome`, which is
  true once the control socket typed into a pane of the tab. `redraw` reads
  the active tab and `wake` a background tab. `Scene::compose_tabs` draws the
  mark as a solid quad along the top edge of the tab, two strokes high, in palette
  color 5, away from the progress line at the bottom edge. Without a tab bar,
  `Scene::compose_lone_tab` draws it along the top of the window and moves the
  progress line down by its height.
- `Pane::title` holds the title of the shell, and `Tab::named` the title that
  `dartel title` set. `Tab::heading` returns `Tab::named` while it is set and
  the `Pane::title` of the pane with the focus otherwise, and the labels and
  the window title are built from it, in `View::enumerate`, in `View::rename`,
  and where a title change is taken. A title change of the shell still updates
  `Pane::title`, so clearing `Tab::named` shows the current title of the
  shell. No frame reads `Tab::named` unless the shell title changed.
- `Term::take_progress_change` reports every `OSC 9 ; 4`, a repeated value
  included, and the clearing at `OSC 133 ; A` and at a full reset.
  `Pane::progress` keeps the reported `Progress` with the time it arrived, and
  `View::progress` holds the shown one of each tab for the `Overlay`. `Term`
  has no clock, so the 15 second timeout lives in `View`: `View::deadline`
  includes the earliest expiry, and `redraw` drops every expired progress
  before it composes.
- `Signal::Exit` runs `View::end`. When `Session::held` is `None` it closes
  the pane through `View::close`, and the tab with its last pane. Otherwise
  the reader thread decided to keep the pane, and `View::end` writes the exit
  line into the `Term` through `Session::report`, sets `Pane::exit`, clears
  `Pane::running`, stores `Tab::state` in `View::states`, and runs
  `View::retitle`, which rebuilds the label and, for the active tab, the
  window title. `Pane::heading` puts `Words::exited_tab` before the title
  while `Pane::exit` is set, and `Pane::state` returns
  `TabState::Exited` for status 0 and `TabState::Failed` otherwise, ahead of
  every other state of that pane. The line ends with `Words::close_key`, which
  says that a key closes the tab, or the pane when the tab has others. The
  exit line resets the character set and the
  attributes, turns `DECAWM` on, starts a new line unless the cursor is in
  the first column,
  writes the text in reverse video, and hides the cursor with `DECTCEM`, so
  the shell left no state that changes how it looks.
- A tab whose reader thread panicked arrives in `View::end` as
  `Ending::Panicked`, which counts as status 1. `farewell` then builds the
  line from `Words::panicked_log` and the path of `crash::log`, or from
  `Words::panicked` when no such file exists. The panic can leave the `Term`
  in a state that panics again, so `recover` catches a panic of
  `Session::report` on the UI thread, resets the `Term` with `RIS`, and writes
  the line again.
- `View::key` checks `Pane::exit` after the shortcuts, the palette, the
  question, and the modes, so those keep working on a held tab. Any other
  press for which `input::encode` returns bytes closes the pane, and so does
  `Ime::Commit` when no prompt takes the text, while a modifier key alone
  encodes nothing and leaves it.
- `Pane::running` holds `Session::running`, which is false once the reader
  thread has set `ended`, and otherwise `Term::running`, set by OSC 133
  between `C` and the end of the command, or else `Foreground::busy`, the
  check of the foreground process group. The question before closing and
  Run Command Again ask the same function, and the control socket asks the
  same check through `Handle::running`, so the blue dot, the question, the
  refusal, `dartel list`, and `dartel wait` agree, apart from a `wait` for the
  command of a `send`, an `open`, or a `split`, which the control socket
  explains, and a held tab never asks. `Pane::attention` is set by a bell
  that rings while the pane is not shown or its window has no focus. Showing the pane in a focused
  window, or focusing the window that shows it, clears it.
  `View::states` holds one `TabState` per tab
  for the `Overlay`, with `Attention` ahead of `Running`, and a tab with
  several panes combines their states as [Panes](panes.md) explains. `redraw`
  reads the shown panes before it composes, and `wake` reads a pane that is
  not shown, each under the lock of the `Term` it already takes.
  `Foreground::busy` runs only
  while `Term::running` is clear, so on the UI thread `tcgetpgrp` runs at most
  once per frame for each shown pane and once per wake-up of a pane that is
  not shown.
  The request threads of the control socket call it for `list` and on every
  look of `wait`, and it never runs on the reader thread or in the parser. The
  shell gives the terminal to a command after it echoes the command line, so
  the frame that draws the echo can come first. No timer asks again, so a command that prints nothing,
  such as `sleep 30`, then shows its dot at the next frame of the window, or
  at its next output while its tab is in the background.
- `View::open` and `View::connect` hand the new session to `View::adopt`,
  which inserts its tab at the place `slot` returns for a `Place` and selects
  it. `Place::Beside` is one right of the active index, and the shortcut, the
  menus, the command palette, `dartel open`, and `dartel connect` use it, so
  they put the tab right of the tab that was active. `Place::End` is the
  length of the list, and `Part::New` uses it, so the new tab button puts the
  tab after the last tab. `View::arrange` then rebuilds `View::labels`,
  `View::states`, `View::progress`, and `View::typed` through
  `View::enumerate`, because
  every tab right of a new tab moved one place and a label starts with the
  number of its place. `View::adopt` returns the place of the new tab, and
  `Call::Open` and `Call::Connect` reply with the id of its only pane.
- `Place::Background`, which `dartel open --background` uses, is also the
  length of the list, so no other tab changes its number. `View::adopt` then
  calls neither `View::leave` nor `View::select`, so the active tab, its
  focus report, and the text of an input method stay as they were. While the
  size of the grid stays the same, it runs `View::enumerate` alone in place of
  `View::arrange`, which would clear the selection and move the view to the
  current match of an open search. The second tab of a window makes the tab bar
  appear, so that one runs `View::arrange`.
- The previous-tab and next-tab actions step the active index by one and wrap
  around at the ends, and do nothing with one tab.
- `Scene::part_at` names the part of the bar under a pixel: `Part::Tab`,
  `Part::Close` with the index of its tab, or `Part::New`. A left press runs
  `View::tap`, which opens a tab through `View::new_tab` with `Place::End`
  for `Part::New`, where the New Tab action passes `Place::Beside`, and runs
  `View::close_tab` with the index for `Part::Close`, which closes the tab with
  all of its panes. A press on `Part::Tab` selects the tab. When the
  previous press was on the same session within 500 ms, which `View::tapped`
  keeps, it runs `View::ask_title` instead of starting a grip.
- `View::ask_title` puts `Ask::Rename` with the session id of the pane with the
  focus and `Tab::name` in `View::ask`, so the banner shows the prompt with the
  title, and typed text, Backspace, and IME text edit it as they edit a
  settings path. Enter finds the tab by the id and runs `View::rename` with
  `named` of the text, the same two functions as `dartel title`, so empty
  text clears `Tab::named`. `View::forget` drops the prompt when that pane
  closes first.
- A left press on `Part::Tab` without a double click sets `View::grip` to
  `Grip::Waiting` with the time 500 ms later, so the tab that moves is always
  the active one.
  `View::deadline` returns that time, and `App::new_events` runs `View::grab`
  when it passes with the button still down, as `View::point` does for a
  pointer move after it. `View::grab` sets `Grip::Holding`, turns the pointer
  into `CursorIcon::Grabbing`, and runs `View::shift` at once, so a pointer
  that moved during the wait moves the tab when the wait ends. While
  `Grip::Holding` is set, a pointer move runs `View::shift` and reaches
  neither the selection nor the mouse reports. `View::shift` takes the place
  of the `Part::Tab` or `Part::Close` under the pointer from
  `Scene::part_at`, or the last place over `Part::New` and past the right
  edge of the window, rotates `View::tabs`, `View::states`, `View::progress`,
  and `View::typed` over the places in between with `carry`, rebuilds the labels of those places,
  because a label starts with the number of its place, and moves the active
  index with the tab. The panes of the active tab stay the same, so the
  `Scene` keeps its cached rows. The release of the left button and the loss
  of focus run `View::loosen`, which clears `View::grip`, takes the hovered
  part again, and puts back the pointer of the place under it. `View::grip`
  also holds `Grip::Border` while a border between two panes is dragged, and
  `Grip::Thumb` while the scroll position bar is dragged.
- The tab bar is drawn while two or more tabs are open. It takes one cell
  height plus the padding at the top of the window, so opening the second tab
  and closing it resize the shown panes and leave the others to `View::fit`
  when they are shown.
- `Scene::controls` gives the width of the new tab button and of the close
  area of a tab, both the height of the bar, and the button never takes more
  than half of the window. The button takes the right end of the bar, and the
  tabs share the width `room` left of it. The tab at place `i` of `n` starts
  at the pixel `ceil(i * room / n)` that `edge` returns and ends where the
  next one starts, so the last tab ends at the button and the pixels that do
  not divide go one each to some tabs. `tab_at` returns `x * n / room`,
  rounded down, which is the place whose edges hold the pixel `x` for every
  pixel, and `None` from the button on, where `part_at` returns `Part::New`
  up to the right edge of the window. The close area is the right end of a
  tab, at most half of it, so a narrow tab keeps a half that selects it.
- `View::hover` holds the part under the pointer, and `View::skim` sets it
  from `Scene::part_at` on a pointer move over the bar, after
  `View::enumerate`, after a grip ends, and when the pointer leaves the window,
  and asks for a frame only when it changes. `View::aim` reads it, so the
  pointer is a pointing hand over `Part::Close` and `Part::New` and an arrow
  over `Part::Tab`. A pointer move inside one part draws nothing.
  `View::grab` clears it, so a moving tab shows no button.
- `View::lay` runs after `Scene::show_tabs` and calls `Scene::arrange` with the
  size of the window. The height that the padding, the tab bar, and the whole
  lines leave over in a pane is split by `slack`, half of it above the grid in
  `Sheet::lift` and the rest below, so the last line never sits on the full
  leftover. `Scene::top` adds the lift of the pane, and every vertical
  position of the grid, the overlays, and `Scene::cell_at` goes through it. A
  change of the lift marks the pane stale.
- Only the panes that are shown are resized with the window. The panes of a
  background tab keep the size in `Pane::fit` until `View::select` shows them,
  and `View::fit` then resizes each `Term` and its PTY once to its size at that
  moment, so dragging the edge of a window with many tabs reflows only the
  shown grids and sends no `SIGWINCH` to the shells that are not shown.
- `Session::resize` rewraps only the rows that the next frame shows, through
  `Term::resize_view`, and `View::fit` sets `Pane::rewrap` to 200 ms later when
  older rows are left. Each new size moves that time, `View::deadline` wakes
  the event loop at it, and `View::rewrap` rewraps the older rows once and
  asks for a frame. A key, a click, the wheel, a search, or a command of the
  control socket that reads text needs the older rows earlier, so
  `Session::term` rewraps them before it returns the `Term`. A pane in search
  or copy mode has all its rows rewrapped at each size, because both modes
  hold row numbers.
- The scrollback of a pane, shown or not, is packed when its output has stopped
  for 10 seconds. `Pane::stir`, which `View::wake` calls for every
  `Signal::Wake`, sets `Pane::idle` to that time and to the `Session::fed` of
  now unless it is set already, and `View::idle` wakes the event loop at it.
  `View::pack` then compares `Session::fed` with the kept one. When output
  arrived in between, it waits for 10 seconds more. Otherwise it packs 1,024
  rows through `Session::pack` and leaves the time due while more are left, so
  the event loop handles its events between two parts. It takes one pane at a
  time and asks for no frame, because the rows look the same.
- `WindowEvent::Resized` only keeps the new size in `View::resized`, and the
  next frame applies the last kept size through `View::reshape` before it
  draws, so the many sizes of one drag between two frames resize the surface
  and each shown grid once.
- Closing a tab calls `Session::close`. The shell is reaped at once when it has
  exited. Otherwise `Pty::kill_job` sends `SIGKILL` to the foreground process
  group of the terminal when that group is not the shell, the process group
  of the shell gets `SIGHUP`, and a `dartel-reap` thread waits for the shell.
  A tab on a shell of another machine sends `Detach` instead, and the shell
  keeps running on the host.
- The Close Pane or Tab action runs `View::close_pane` on the pane with the
  focus, and the close button runs `View::close_tab` with the index of its
  tab. Both lock the `Term` of each pane that would close and call
  `Session::running` at that moment, so they ask for a
  command whose dot has not been drawn yet. `Foreground::busy` reads the
  foreground process group with `tcgetpgrp` on a copy of the master that
  `Pty::foreground` made when the session started, and compares it with the
  pid of the shell, which leads its own group after the `setsid` of its
  [start](shell-start.md). A shell with job
  control gives each job its own group, so a running program counts without
  shell integration, and a builtin running in the shell counts only through
  `Term::running`, which needs shell integration. A busy pane gets
  `Ask::Close` with its session id instead of closing, and a tab with a busy
  pane gets `Ask::Tab` with the id of its pane with the focus. The banner
  shows the question, and Enter finds the pane or the tab by the id, so a tab
  switch in between closes no other tab.
  `View::forget` drops the question when that pane closes first. The
  control socket closes without asking. The close request of a window and
  Quit Dartel on macOS ask in the same way for every pane they would close.
- A new session starts in the directory that the shell of the pane with the
  focus reported with OSC 7, when the host in the report is empty,
  `localhost`, or the name of this machine. `Term::directory` holds the report.
- `Session::spawn` and `Session::resize` pass the cell size in pixels to
  `Term::set_cell_size`, and the PTY window size carries the pixel size of the
  text area, so applications can size images.
