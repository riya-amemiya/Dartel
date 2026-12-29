# Input

In a split tab, the keys go to the pane with the focus and the pointer acts on
the pane under it, which [Panes](panes.md) describes.

- `input::encode` turns a key event into bytes. While kitty keyboard flags are
  set it asks `dartel_keys::encode` first, and otherwise it uses the terminal
  modes for application cursor keys. A key release is encoded only for that
  protocol.
- `input::press` turns a `Shortcut` of `dartel-config` into the bytes of that
  key press, without a key event, for `dartel send --keys` and for
  `input::arrows`. It takes the same two paths as `input::encode`, and adds the
  release of every key that `dartel_keys::encode` reports one for. A character
  is a key of a US keyboard, so `?` is the key `/` with Shift for the kitty
  keyboard protocol.
  Without the protocol, a character with Ctrl becomes the control character
  that a keyboard makes of it, so `ctrl+/` is `0x1F`. A key with Cmd, and a
  character with Ctrl that has no control character, return `None` there.
- Meta is decided once per key by `input::held`, from the modifiers and
  `Config::option_as_meta`. On macOS, `Meta::Left` and `Meta::Right` read
  `Modifiers::lalt_state` and `Modifiers::ralt_state`, which winit fills from
  the device bits of the event, `Meta::Both` reads the Alt state, and
  `Meta::Neither` is never Meta. On Linux, the Alt state is Meta and the
  setting is not read. The legacy encoding puts ESC before the bytes of a key
  with Meta, and the kitty encoding sets its Alt bit.
- winit replaces the characters of a macOS key event that carries an Option
  key named by `OptionAsAlt` with the characters without modifiers, so a key
  with Meta sends `b` rather than the character that Option types.
  `view::attributes` gives a new window the `OptionAsAlt` of
  `Config::option_as_meta`, and `View::apply` sets it again through
  `WindowExtMacOS::set_option_as_alt` when a load changes the setting, so
  winit and `input::held` always name the same keys.
- Shortcuts are handled before encoding. `View::action` tries the shortcut of
  every `Action` in `Config::keys`. A shortcut applies when the held modifiers
  contain its modifiers. A letter is compared with the logical key, ignoring
  case. A digit or a symbol matches through the physical key that carries it
  on a US layout, and a symbol that needs Shift there also matches through the
  logical key. A named key is compared with the logical key. The shortcut with
  the most modifiers wins, a physical match wins over a logical one, and the
  order of `Action::ALL` breaks the remaining ties. A press with Command on
  macOS, or Super on Linux, that matches no shortcut is not sent to the shell.
  A key release that matches a shortcut is not sent either.
- A press with Command on macOS, or Ctrl+Shift on Linux, opens the target
  under the pointer. The `[keys]` table does not change this modifier. Two
  and three presses on one cell within 500 ms select a word and a line.
- A selection is a `Selection`, either `Stream`, which follows the text from
  one point to another, or `Block`, a rectangle. A drag that starts with Alt
  held, which is Option on macOS, makes a `Block` whose `Span` comes from
  `Span::block` and holds the top left and the bottom right cells.
  `Term::block_columns` widens the columns of a row over a wide character that
  either side cuts, and `Scene` draws one quad per row from it.
- A left press with Shift held in a pane that has a selection extends it.
  `opposite` picks the end of the `Selection` that is farther from the cell
  under the pointer, for a `Block` the farther row and the farther column, and
  `View::click` makes it `Pane::anchor`, so a drag that follows moves the
  other end. The press counts as a single click, so a second one never selects
  a word. While `View::captured` tells that the application would get the
  mouse without Shift, a drag with Shift has to start a new selection, so
  the press leaves the selection as it is and makes its own cell the anchor.
  The first pointer move to another cell then replaces the selection, and a
  release on the cell of the press extends it through `View::reach`.
  `View::point` calls `View::extend` for a pointer on the anchor only when
  the cell under it changed, so a pointer that trembles inside the cell of
  the press keeps the selection.
- A selecting drag that moves the pointer above or below the text starts
  `View::glide`. It scrolls the view by the rows that `overshoot` counts, one
  plus one for each full line height between the pointer and the text,
  extends the selection to the cell under the pointer, and sets
  `View::drift` 50 ms ahead, which `View::deadline` returns, so the pointer
  may rest outside the window while the view keeps scrolling.
  `App::new_events` runs it again when the deadline passes. It stops when the
  view cannot scroll further, when the pointer comes back over the text, and
  when the button is released. The text is that of the pane where the drag
  began, so a selection ends at the border of its pane.
- On Linux, `View::offer` hands the text of `Pane::selection` to
  `clipboard::select`, which submits a `Job::Select` to the
  `dartel-clipboard` thread, so the UI thread never waits for `wl-copy` or
  `xclip`. It runs on the left release that `View::press` neither reports
  nor swallows, which ends a drag, a double click, a triple click, or a click
  that extends a selection, and on
  y and Enter in copy mode after Copy. A release without a selection leaves
  the primary selection as it was. `View::copy` and `View::offer` take the
  text from `View::selected`, so both hold the same characters.
- On both systems, the same left release and y and Enter in copy mode call
  `View::keep`, which keeps the text for `dartel read --selection` while the
  control socket is open, as [Control socket](control-socket.md) describes.
- On Linux, a middle press that `View::press` does not report calls
  `View::paste_primary`, which hands `Job::ReadPrimary` to `View::fetch`, as
  `View::paste` hands `Job::Read` to it, so the search prompt and bracketed
  paste treat it as the Paste shortcut does. The press marks its button in
  `View::swallowed`, so the release is not reported when Shift goes up before
  the button. `View::offer`, `View::paste_primary`, `Job::Select`, and
  `Job::ReadPrimary` exist only on Linux, so on macOS the left release writes
  no clipboard and the middle press pastes nothing.
- A settings prompt, the prompt with the title of a tab, and the questions
  before closing a busy pane, tab, or window, before quitting, and before an unsafe
  paste, which share `View::ask`, take keys before the search prompt, and the search prompt takes them before the shell. A question takes
  Enter and Escape and drops other keys and text. Copy mode takes keys at the
  place of the search prompt, after the shortcuts, so its own shortcut leaves
  it. While it is open, no key, IME text, or dropped file reaches the shell.
- Copy mode lives in `Pane::mode` as `Mode::Copy`. Its caret and its anchor
  are absolute rows of the grid. `copy_key` turns a key into a command, and a
  move, a word jump, or a mark rebuilds `Pane::selection` from the anchor and
  the caret: `Stream` from one to the other, `Stream` over the whole logical
  lines of `Term::line_at`, or `Block`. After the command the view scrolls
  just enough to show the whole row of the caret. y and Enter copy through
  the path of Copy, and every way out clears the selection and returns the
  view to the bottom.
- On each frame and before each key, copy mode asks `Grid::scrolled_since`
  for the rows that entered and left the scrollback since its last `Stamp`.
  A view at the bottom scrolls back by the rows that entered, so output does
  not move the text under the caret, and rows that left the scrollback move
  the caret and the anchor up by the same count. A view already scrolled
  back keeps its place through `Term::scroll_up`. `View::settle_pane`, or
  `View::settle` for the pane with the focus, runs that
  count before the wheel, a page or prompt jump, a selecting drag, or Run
  Command Again moves the view, so the count never spans a move.
- Mouse events are reported to the application when it enabled a mouse mode,
  in SGR or X10 encoding. Holding Shift keeps the event for local selection.
  `Pane::mouse` is true for a new pane, and `Action::MouseReporting` flips it.
  While it is false, `View::reporting` returns `None` for the pane, so clicks,
  drags, and the wheel act as if no mouse mode were enabled.
- A left release that `View::press` neither reports nor swallows calls
  `View::nudge` when it lands on the cell of its press, the press was a
  single click, no selection exists, and no modifier is held.
  `View::nudge` asks `Term::prompt_click` what the shell wants for the cell.
  `PromptClick::Arrows` becomes that many Left or Right arrow keys through
  `input::arrows`, which encodes them as a key press of the keyboard would
  be, with the kitty keyboard flags and the application cursor mode of the
  tab. `PromptClick::Report` becomes an SGR press and release of the left
  button at the cell. Both go to the session with `View::echo` set.
- A right press that is not reported opens the context menu through
  `View::open_menu`, as [Context menu](context-menu.md) explains, and keeps
  the selection. While the menu of Linux is open, keys, IME text, dropped
  files, and presses go to it and never to the shell.
- Every press first moves the focus to the pane under the pointer with
  `View::turn`, and is then reported, or selects, pastes, or opens the menu
  there. A left press on a border between two panes grabs the border instead
  and moves no focus, except on the scroll position bar beside the border. The wheel scrolls the pane under the pointer, or is
  reported to its application, and moves no focus either. The motion of the
  pointer is reported to the application of the pane under it.
- `View::wheel` collects the movement in pixels. A trackpad reports pixels,
  the momentum of macOS included, and a notch of a wheel counts as
  `WHEEL_LINES` rows. On the normal screen without mouse reports,
  `View::roll` hands the whole pixels to `Term::scroll_pixels`, so the text
  moves as far as the fingers and the view can rest between two rows, and it
  asks for a frame only when the view moved. A program gets one mouse report,
  or one arrow key on the alternate screen, for each full cell height. The
  part below one pixel or one cell height waits for the next event.
- `View::cell` adds `Session::slide` to the height of the pointer, so a click,
  a selection, a link, and a mouse report hit the row that is drawn under the
  pointer.
- A press where `Scene::over_text` is false, on the tab bar, the scroll
  position bar, or the banner, is never reported or used for selection, and
  neither is its release. A left press on the tab bar selects a tab, closes
  one, or opens one through `View::tap`. A left press held on a tab for
  500 ms picks the tab up through `View::grip`, and until the release a
  pointer move moves the tab and is neither reported nor used for selection.
- A left press where `Scene::thumb_at` finds the scroll position bar sets
  `Grip::Thumb` with the distance of the pointer from the top of the bar and
  the pixel row of the pointer. A pointer move only asks for a frame, and
  `View::slide` scrolls the pane with the focus once in that frame, to the row
  of `Scene::thumb_row`, so a drag through a long scrollback composes each
  frame once. The release applies the last position. `View::slide` does nothing
  while the pointer stays on the pixel row it last applied, so a press alone
  keeps the view, and so does output that arrives while the button is held
  still, although it moves the bar.
- `View::grasping` names the pane whose scroll position bar is drawn wider and
  stronger: the pane with the focus while `Grip::Thumb` is held, and else the
  pane under the pointer where `Scene::thumb_at` finds the bar, unless a menu
  is open, a tab or a border is held, or a selection or a reported button is
  dragged. `View::redraw` passes it to the pane as `Overlay::grasped` and keeps
  it in `View::grasped`. `View::brush` asks for a frame when the two differ,
  after a pointer move, when the pointer leaves the window, and after each
  frame, because scrolling and output move the bar under a still pointer.
- `View::aim` picks the pointer shape through `shape`: `CursorIcon::Pointer`
  while a link would open or while `View::hover` holds `Part::Close` or
  `Part::New`, `CursorIcon::ColResize` or `CursorIcon::RowResize` over a border
  between two panes, `CursorIcon::Default` elsewhere off the text or while the
  application gets mouse reports, and `CursorIcon::Text` otherwise.
  `View::show` calls `Window::set_cursor` only when the shape differs from
  `View::icon`, and a held tab keeps `CursorIcon::Grabbing`. Without the
  link modifier a pointer
  move picks the shape at once. With it, a pointer move asks for a frame only
  when `View::spot`, the pane and the cell under the pointer and whether it is over the
  text, changed, and `View::redraw` looks the link up and picks the shape
  after it composes, from the modes it read under the same lock.
- `View::hiding` hides the pointer while typing, for `mouse.hide-while-typing`.
  It is `Hiding::Off` while the setting is off, `Hiding::Armed` while the
  next typed key hides the pointer, and `Hiding::Hidden` while the pointer is
  hidden. `View::new` and `View::apply` call `View::arm`, which turns
  `Hiding::Off` into `Hiding::Armed` while the setting is on, so the first key
  after the window opens or a load turns the setting on hides a pointer that
  has not moved, and which shows a hidden pointer and sets `Hiding::Off` while
  the setting is off. `View::key`, after `input::encode` gave bytes for a key
  press, and `View::ime`, for text committed to the tab, call
  `View::conceal`, which compares `View::hiding` with `Hiding::Armed` and
  calls `Window::set_cursor_visible` with `false` only on the first key after
  the pointer was shown, so typing costs one comparison per key. The window
  hides the pointer only while it is over the window, so a key typed while the
  pointer is elsewhere changes nothing on the screen. `View::point` and
  `View::press` call `View::expose` first, which shows a hidden pointer and
  arms it again. winit keeps the shape that `View::show` sets while the
  pointer is hidden and puts it back when the pointer is shown.
- When the application enabled bracketed paste, paste removes `ESC` from the
  text and wraps it in the markers. Otherwise it converts line breaks to
  carriage returns. `input::pasted` does both, `typed` calls it with the
  modes of one session, and `View::type_text` sends the bytes of `typed` to
  the pane with the focus. A paste goes through
  `View::pour`, which runs `View::settle_pane` for the pane that it goes to, puts the id of its
  session in `View::echo` so the echo of the paste is drawn without the wait
  of a `Settle`, returns its view to the bottom with `Term::reset_display`,
  sends the bytes of `typed` and then the keys pressed while the text was on
  its way with `Session::pass`, and asks for a frame, so text pasted while
  the view shows the scrollback is seen where the shell puts it.
- `View::fetch` is the one function that starts every paste: the Paste
  action, whether it comes from the shortcut, the menu bar, the context
  menu, or the command palette, calls it from `View::paste`, and the middle
  click on Linux from `View::paste_primary`. It asks the `dartel-clipboard`
  thread for the text and marks the pane with the focus, or its search prompt, as the
  one that waits for it. `View::pasted` gets the text later, as
  [Threads and data flow](threads-and-data-flow.md) describes, and the keys
  pressed in between are held behind it.
  While `View::ask` holds `Ask::Paste`, `View::fetch` returns at once, so
  every paste is dropped, nothing reaches a tab, and the question keeps its
  text until Enter or Escape. The same holds in `View::pasted` for a second
  paste of that tab that was on its way when the question opened, and only
  the keys after it join the question. A paste of another tab that would ask
  too is dropped, and the keys after it go to their shell. Under the other
  questions a paste takes the paths below.
  Outside the search prompt, while `paste.confirm` is on and the tab has not
  enabled bracketed paste, text in which `unsafe_lines` finds a control
  character other than the tab character, a newline, a carriage return, an
  escape, or a C1 control among them, becomes `Ask::Paste` with the session
  id of the pane, the text, its number of lines, where `\r\n`, `\n`, and a
  lone `\r` each end a line and a line break at the end starts no new line,
  and the keys pressed after the paste. When another tab or pane got the focus
  in between, `View::visit` goes back to that of the paste first, so the question shows
  over the shell it is about. The banner shows the count, Enter sends the
  text and then the keys to the pane with that id through `View::pour`, and
  Escape drops both, so a tab switch in between never pastes into another
  tab. Text whose only control characters are tab characters, text without
  control characters, a tab with bracketed paste, and the setting off go to
  `View::pour` at once. `dartel send`, with `--paste` too, Run Command Again,
  and a dropped file do not pass `View::fetch` and never ask.
- While the search prompt is open and neither the command palette nor a
  settings prompt covers it, `View::fetch` marks the prompt, and
  `Search::fill` puts the text without its control characters at the place
  where the query ended when the paste was asked for. `View::find` then runs
  as after a typed character, and nothing goes to the shell. A prompt that
  closed in between drops the text.
- The text that an input method composes, the preedit, is drawn at the cursor
  and is never sent to the shell. Committed text is sent as is. `Preedit`
  holds the text and the range of the clause that is being converted, which is
  the cursor range of `Ime::Preedit`. `Scene::compose_preedit` breaks the text
  at the right edge of the pane through `flow` and continues it at the left
  edge of the next row, where a wide character that does not fit moves as a
  whole. The rows cover the cells under them only while the text is composed.
- When the composed text needs rows below the last line, where a shell usually
  has its cursor, `Scene::raise` moves the pane up by the missing rows, and
  the pane is back in place on the first frame without them. The shell and the
  grid see nothing of it. A text with more rows than the screen keeps the row
  of its clause in view.
- The composed text has a thin underline and its clause a thick one, in the
  terminal, in the prompts, in the query of the command palette, and in the
  text fields of the settings window. An empty range is the caret of an input
  method, so it marks no clause. On macOS the range is the selected range of
  `setMarkedText`, and winit passes no text attributes, so an input method
  that sends only its caret there gets the thin underline alone. With XIM on
  X11 winit passes only the caret, so no clause is marked there.
- The window tells the input method the cell of `Preedit::spot`, so that its
  candidates open at the text. That is the first cell of the clause, or of the
  last row of a clause that takes several. Without a clause it is the first
  cell of the composed text on the row of the caret.
- winit sends one `WindowEvent::DroppedFile` for each file dropped on a
  window. `View::drop_file` hands the path to `View::enter`, the same function
  as an IME commit, so an open command palette, settings prompt, or search
  prompt takes it as typed. Without one, `input::dropped` puts a backslash
  before each space, tab, and shell metacharacter and a space after the path,
  and the text goes to the shell with the same bracketed paste as Paste. zsh,
  bash, and fish read the escaped path back unchanged, and Claude Code strips
  the backslashes and the space from a pasted image path and attaches the
  image.
