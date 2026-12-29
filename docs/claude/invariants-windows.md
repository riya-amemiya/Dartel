# Invariants of Threads, Windows, Tabs, and the Control Socket

- The reader thread parses into `Term` while it holds the mutex. Keep the work
  under that lock short and never block on I/O there. An image is decoded
  between two locks of one read buffer, and `Term::complete` applies the
  `Decoded` under the second lock before the parse goes on, so the reader
  thread never parses a byte while a `Decode` waits. The request threads of
  the control socket lock it through a `Handle`, copy what they need, and
  unlock before they write to the socket. A `Handle` reaches the PTY only
  through the `Foreground` in `Shared`, a copy of the master that
  `Pty::foreground` made when the session started, so a request asks the
  foreground process group without the UI thread and without the `Pty` that
  `Session` owns.
- A pane starts its shell with `Starter::begin`, which returns before the shell
  runs when a helper waits, so the UI thread then waits neither for a program
  nor for its error. `Pty::spawn` of `dartel-pty` is the only code that uses
  `CommandExt::pre_exec`, which is `unsafe` and makes the standard library copy
  the whole process with `fork`. The window starts only its first shell that
  way, before it holds much memory, and on macOS also one that finds no waiting
  helper.
- `Session::spawn` calls `Starter::prepare_next` after each shell, so a
  `dartel-start` waits for the next one. No helper is prepared for the first
  shell of a process, because it does not start earlier through one. `run`
  creates the only `Starter` of a window process, and every shell takes a
  reference of it, because the waiting helper belongs to that `Starter`.
- `dartel_pty::MODE` and the fields of the request to `dartel_pty::start`, which
  [The start of a shell](../architecture/shell-start.md) lists, stay the same
  in every version, because an update that replaces the files makes the new
  `dartel-start` or, on macOS, the new `dartel` the helper of a Dartel that
  still runs. `main` handles the mode before it reads any other argument.
- `dartel-start` uses `dartel-pty` and no other crate, because the loader maps
  every library that an executable links before the shell can start, and the
  frameworks that `dartel` links take several milliseconds on macOS.
- The `dartel-start` of the Linux packages is a static musl executable, so code
  that `dartel_pty::start` runs must do the same with musl as with glibc.
- The output of a command can hold secrets, so the file of `output.rs` is
  created with mode 0600 and loses its name before the first byte is written.
  No other code writes the text of a tab to a file on its own.
  `Session::close` and a load that turns the control socket off call
  `Keeper::keep` with `false`, which closes the file.
- `Keeper::collect` gets exactly the bytes that `advance_until_paused` parsed
  since the last call, in the same lock, and before the next call parses more,
  so a mark of the `Term` belongs to the end of those bytes. It copies them and
  does nothing else on the reader thread: turning them into text, and every
  write to the file, stay on other threads.
- The UI thread never waits on the control socket. A request thread reaches
  `App` only by sending a `Call` on the channel and `Signal::Control`
  through the event loop proxy, and the `Call` carries the sender of its
  reply. `App::answer` clones handles, opens, selects, closes, and renames
  tabs, and does nothing that waits. `Signal` stays `Copy`, so a new request
  that needs the windows adds a `Call` variant, not data in `Signal`.
- A `Tab` holds one or more `Pane`s, and everything that belongs to one shell
  is a field of `Pane`. The keys, the menus, and the palette act on
  `View::pane`, the pane with the focus of the active tab. The pointer acts on
  the pane that `View::under` names. Code that starts from a session id finds
  its place with `View::position`, a pair of the index of the tab and the
  index of the pane, and passes the pair on. A place holds only until a pane
  or a tab opens, closes, or moves, so code that waits keeps the id instead.
- `Pane::key` names a pane in `Tab::layout`, and the index of a pane in
  `Tab::panes` is no key, because closing a pane moves the later ones. The
  order of `Tab::panes` is the order of the leaves of `Tab::layout`, which
  `View::lay` relies on, so a swap changes both.
- A pane leaves a tab only through `Tab::detach` and enters another one only
  through `Tab::attach`, which gives it a new `Pane::key`, because the keys of
  two tabs overlap. `View::eject` and `View::hand` drop `Ask::Tab` and
  `Ask::Rename` through `View::withdraw`, because both name a tab by the
  session id of one of its panes, and that pane may be the one that moves.
- `Pane::kept` holds the text that `dartel read --selection` prints. A new way
  to select text calls `View::keep` once the selection is complete, not for
  each step of a drag, because it copies the text on the UI thread, and it
  copies nothing while `Common::socket` is `None`. Only `View::click` clears
  it, so typing, a new layout, and output, which take the highlight away or
  move its rows, leave the text for the agent that the user asks next.
- Every request of the control socket passes `Gate::admit`, which compares
  `Request::reach` with `Config::control_scope`. `Request::reach` names every
  variant and has no wildcard arm, so a new request does not compile without a
  class. A request that returns text, state, or a picture of one tab, or waits
  for it, is `Reach::Read`, one that types into a tab, runs something in it, or
  changes how it looks or where it is shown is `Reach::Change`, one that opens
  a tab is `Reach::Open`, and one that names no tab and reports on several, as
  `list` does, or picks one itself, as `read --selection` without an id does,
  is `Reach::Tabs`. A request with an option that changes a tab gets
  `Reach::Change` for that option too.
- `Link::serve` takes an `Admitted`, which only `Gate::admit` makes, so do not
  give it a `Request`. A reply that is about more than the tab the request
  names takes its tabs from `Gate::entries`, which leaves out the tabs that
  the scope `"opened"` hides, and never reads the entries of `Tabs` in another
  way.
- `load::now` returns `None` while no `dartel stats` runs, and `Meter::span`
  then records nothing, so the reader threads, the frames, and the event loop
  pay one read of an atomic for each measurement. A new measurement takes both
  of its times from `load::now` and never from `Instant::now`. A `Meter` keeps
  sums for each of the last 16 seconds and `Meter::sum` clears nothing, so
  several `dartel stats` read the same seconds.
- `processes::Table::read` runs on the `dartel-request` thread of a
  `dartel stats`, never on the UI thread, because it waits for `ps` on macOS.
- Every path on which the control socket opens a tab or a pane calls `Handle::claim`
  before it sends the id, because `"opened"` allows nothing on a tab without
  it. Every input that the control socket gives a tab goes through
  `Handle::send`, which sets the mark `Shared::typed`, and through
  `Link::deliver` from a request thread, which wakes the window for the first
  mark. No other code sends through a `Handle`, so the keys of the user never
  set the mark.
- `dartel screenshot` draws on the UI thread through `Call::Screenshot` and
  `View::shoot`, because the `Scene` and the `Gpu` of a window live there, and
  gets back a `Shot`, a copy of the picture that the GPU still has to finish.
  The request thread waits for it in `Shot::read` and encodes the PNG, so the
  UI thread is held for about the time of one frame. `View::shoot` locks the
  `Term` with `Session::term` and takes no damage, so the next frame of the
  window still redraws every row that changed. A pane inside a synchronized
  update answers `Snapshot::Updating`, and the request thread asks again every
  5 ms until the update ends or `SYNC_TIMEOUT` has passed, after which it is
  drawn as it is. The picture holds that one pane and nothing of the window
  around it, also in a split tab, because `control.scope` admits the request
  as `Reach::Read` of its id.
- The start and the stop of the remote host from the window run on a
  `dartel-host` thread that `hosting::spawn` starts, never on the UI thread,
  and come back the same way, as `Call::Hosted` with the `WindowId` and
  `Signal::Control`. The start runs `dartel serve` as a child and waits for
  it, so the starter is the parent of the host and the window never holds
  the host as a child.
- A tab label and the window title show `Tab::heading`, which is
  `Tab::named` while `dartel title` or the prompt of a double click has set
  it and `Pane::title` of the pane with the focus, the title of its shell,
  otherwise. Both set it through
  `View::rename` with `named`. `Pane::title` follows the shell while `Tab::named` is
  set, so clearing it shows the current title of the shell.
- `Early::start` spawns the shell of the first tab before the event loop, the
  GPU thread, and the font scan exist, so nothing it calls takes the event
  loop proxy, a window, or a font. A thread that can run before `App::new`
  sends its signals through the `Waker`. `Waker::wake` drops a wake-up while
  the proxy is missing, and `App::new` sends one for the early session after
  `Waker::connect`, while `Waker::exit` and `Waker::control` wait for the
  proxy, so the end of a shell and a request are never lost. Neither is called
  on the UI thread before `App::new`. The signals arrive after `App::resumed`,
  because winit delivers no user event before it, so `App::locate` finds the
  tab of the session.
- The early session gets the grid of the settings and the cell size of
  `cell.txt`, which `recall` accepts only while the font settings beside it
  equal those of the `Config`. A new setting that changes the size of a cell
  goes into `early::record`. `View::open` takes the session from
  `Common::first` with the size it was spawned with as its `Pane::fit`, so
  `View::fit` corrects a wrong size, and a program in the start-up files of
  the shell never sees a size of 0 pixels.
- `App` holds a `Control` exactly while `Config::control` is on and the socket
  could be opened. `Early::start` opens it first, because the shell of the first
  tab needs its path, and `App::steer` runs in `App::new` and after every
  `App::apply`. When the first attempt fails, no shell starts early, and
  `App::steer` tries again and reports the reason. Dropping a `Control` connects to its own socket to wake the
  accept and then removes the file, so a `Control` is never replaced while
  another one lives at the same path. `App::finish` drops it before the event
  loop exits. `Common::socket` holds its path, which every new shell gets as
  `DARTEL_SOCKET`.
- Everything that reads or writes the clipboard or the primary selection runs
  on one `dartel-clipboard` thread per process, never on the UI thread or a
  reader thread, because `take` and `put` of `clipboard.rs` wait for a
  platform command, and `wl-paste` and `xclip` wait for the program that owns
  the selection. That thread runs the jobs of every session and window one at
  a time in the order `clipboard::submit` received them, so a paste after a
  copy reads the text of that copy. `take` and `put` give a command up and
  kill it when it stays silent for `LIMIT`, 5 seconds, so a program that
  hangs ends its own paste and never the thread. The time of a paste starts
  when it is asked for, in `Common::read`, so pastes that queue up behind one
  that hangs do not add their limits up. The pipes are `UnixStream` pairs,
  whose timeouts need no `unsafe`.
- The reader thread takes the OSC 52 write and query after each read, next to
  the reply bytes, and submits the write before the query after it unlocks.
  `Outbox` keeps one write and one query of one read. The UI thread has no
  part in OSC 52, so neither waits for a frame, and a window that is not
  drawn still copies and answers.
- A copy in a window calls `clipboard::write`, which submits a `Job::Write`.
  `main::run` calls `clipboard::finish` after the event loop, which waits for
  the jobs in the queue, at most `LIMIT`, so a copy made just before the last
  window closes is not lost. On Linux, the left release that ends a selection
  and y or Enter of copy mode call `View::offer`, which submits a
  `Job::Select`. A middle press that is not reported pastes the primary
  selection through `View::fetch`, the path of the Paste shortcut, and
  swallows its release. Keep the primary selection code under
  `cfg(not(target_os = "macos"))`, because macOS has none.
- A paste has two halves. `Common::read` numbers it, submits a `Job::Read` or
  a `Job::ReadPrimary`, and returns the number, and the text comes back as
  `Call::Pasted` with that number over `App::calls` and `Signal::Control`.
  Whoever asked keeps the number until then: `Session::wait` for a shell,
  `Search::wait` for the search prompt, and `Settings::wait` for the settings
  window. `App::deliver` gives the text to the one that `waits` for the
  number, and a text whose tab, prompt, or window is gone is dropped.
- Keys never overtake a paste. While a session waits for one,
  `Session::send` holds every byte string of the UI thread behind the last
  paste that waits, and `Session::arrive` hands the held ones out with the
  text. Send what the user does in a tab through `Session::send`, and call
  `Session::pass`, which skips the hold, only for a paste that arrived and
  the keys that `arrive` returned. The hold belongs to one session, so the
  other tabs, the shortcuts, the replies of the reader thread, and
  `dartel send` go on.
- `View::resize`, which `WindowEvent::Resized` and `View::rescale` call, only
  keeps the size in `View::resized` and asks for a frame, and
  `View::reshape` at the start of `View::redraw` applies the last one, so
  the surface, the layout, and the grid change at most once per frame
  however many sizes arrive in between. `View::size` stays the size of the
  last frame until then, because the hit tests of the tab bar read the
  layout of that frame with it.
- `View::arrange` resizes only the shown panes of the active tab, which
  `Tab::span` names. `View::fit` resizes a pane
  when the size that `View::fitting` gives differs from `Pane::fit`, the size
  its `Term` and PTY last got, and `View::select` calls it through `View::lay` before
  `View::find`, so a background tab and a pane behind an enlarged one are
  reflowed, get their `SIGWINCH`, and
  are searched again only when they are shown. `Pane::fit` starts as the size the
  session was spawned or connected with, so a new tab or pane is not resized twice.
  `View::fit` does nothing while `View::resized` holds a size, because the next
  frame fits the panes to that size. `View::new` puts the size of the window
  there when it does not hold the grid of the settings yet, as under a window
  manager of X11 that resizes the window a moment later, so the early session
  gets one size of the window and not the one before it too.
  `Scene::invalidate` runs when the active tab changes, because `Scene`
  caches the rows of the shown `Term`s.
- `View::lay` is the one place that calls `Scene::arrange` and sets
  `View::arrangement`, so the hit tests, the sizes of the shells, and the
  picture read one layout. Every change of `Tab::layout`, `Tab::whole`, the
  size of the window, or the size of a cell runs it, through `View::relay`
  when panes come or go. `View::arrangement` is empty while one pane fills the
  tab, and `Scene` then takes the path without a clip rectangle, so check
  `Tab::divided` and not the number of the panes.
- `View::relay` drops `Grip::Border`, `Grip::Thumb`, `View::spot`,
  `View::grasped`, and `View::reported`, because they hold the index of a border
  or of a pane, or a distance in the old layout. A new field of `View`
  that holds such an index is dropped there too.
- A pointer move while `Grip::Border` holds a border only asks for a frame,
  and `View::tug` applies the last position once in `View::redraw` and once at
  the release, because each shift resizes every pane beside the border.
  `Grip::Thumb` works the same way through `View::slide`, because each scroll
  marks every line of the pane stale. It acts on the pane with the focus, so
  `View::land` drops it when the focus moves.
- `Session::resize` leaves the older rows of the scrollback at their earlier
  width, and `View::rewrap` rewraps them once `Pane::rewrap` is due.
  `Session::term` rewraps them before it returns the `Term`, so code that runs
  for each frame of a resize takes the lock with `Session::frame` or reads the
  modes with `Session::modes`. `Handle::term` of the control socket does not
  rewrap, so a request that reads rows above the view, numbers rows, as
  `list` does, or compares rows with an earlier look, as `wait --text` does,
  calls `Term::rewrap` first. `View::fit` rewraps a pane with a `Pane::mode`
  at once, because search and copy mode hold row numbers.
- `Pane::idle` is the time at which `View::pack` packs the scrollback of a pane
  without output, and it stays out of `View::deadline`, because `new_events`
  draws a frame for a deadline that is due. `Session::pack` takes the lock with
  `Session::frame`, so the next output sends a `Signal::Wake` also from a
  window that draws no frames, and the wake sets `Pane::idle` again.
- A `Signal::Wake` of a shown pane never asks for a frame directly.
  `View::wake` puts a `Settle` in `View::quiet`, and `View::rest`, which
  `new_events` runs when a timer is reached, asks for the frame once
  `Tab::fed`, the sum of `Session::fed` over the shown panes, stayed the same
  for 1 ms or 8 ms have passed, so a redraw
  that a program sends in several writes is shown in one frame. The one
  exception is the first wake-up after input: a key press that sends bytes,
  text that `View::ime` commits to the tab, `View::pour`, and `View::nudge`,
  which sends the arrow keys or the mouse report of a click on a prompt, put
  the id of the session in `View::echo`, and `View::wake` of a shown pane with that
  id clears it, drops `View::quiet`, and asks for the frame at once, so the
  echo of a key is drawn without the wait. Any new path that sends what the
  user types to a tab sets `View::echo` too.
  `View::deadline` leaves `View::quiet` out, and `about_to_wait` adds it, so
  `new_events` asks for a frame only for a view whose own deadline is due
  and the timer of a `Settle` draws nothing early.
- The blink of the cursor lives in `View`, because `Term` has no clock.
  `View::redraw` sets `View::blinking` only while the window has the focus
  and the cursor of the pane with the focus is visible and blinking, and
  `View::deadline` asks for the next blink only while it is set, so a steady
  cursor or a window without the focus draws no frame for the cursor. A blink
  marks no damage and rebuilds no line, because the cursor is an overlay over
  the cached lines of `Scene`. The other panes show a hollow cursor that never blinks.
- A tab opened with `Place::Background` never runs `View::select`,
  `View::leave`, or, while the size of the grid stays the same,
  `View::arrange`, so the keys, the selection, the search, and the IME text of
  the user stay in the active tab. Code after `View::open` finds the new tab
  by the index it returns, never through `View::active`.
- `View::labels`, `View::states`, `View::progress`, and `View::typed` hold one
  entry per tab, `View::enumerate` rebuilds them after a tab opens or closes, and
  `View::shift` rotates them with `View::tabs` when a tab moves, because
  `View::wake` indexes them by the position of the tab. An entry stands for
  all panes of its tab, so code writes the result of `Tab::state`,
  `Tab::shown`, and `Tab::typed` there and never that of one pane.
- `View::grip` is set by a left press on a tab and cleared by the release of
  the left button and by the loss of focus, because a pointer move while it
  holds `Grip::Holding` moves the active tab. A left press on a border between
  two panes sets it to `Grip::Border` and keeps the focus where it is, and one
  on the scroll position bar sets it to `Grip::Thumb`.
- The window hit-tests the tab bar only through `Scene::part_at`, the text
  only through `Scene::over_text` with the place of the pane, the scroll
  position bar only through `Scene::thumb_at`, the borders
  between panes only through `View::border`, which reads `View::arrangement`,
  and the context menu of Linux only through
  `Scene::over_popup` and `Scene::popup_item_at`, which read the layout of
  the last frame, so a click, the pointer shape, and what is drawn agree on
  the new tab button, the close area of each tab, the scroll position bar,
  the banner, the borders, and the rows of the menu. A change to where the bar draws a
  control changes `Scene::controls` or `part_at` with it, and a change to the
  rows of the menu changes `Scene::popup_rows` with it.
- A pointer becomes a cell only through `View::cell`, which adds
  `Session::slide`, because the text sits between two rows of the grid after a
  trackpad moved it. `View::cell` locks the `Term` of the pane, so it runs
  before a caller locks the same `Term`.
- An item of the context menu runs its action through `View::perform`, the
  path of its shortcut, the command palette, and the menu bar, and the menu
  reads its labels from `Words` and its hints from `Config::keys` each time it
  opens. While the menu of Linux is open, `View::popup` takes every key, IME
  commit, dropped file, and press, and a press is swallowed with its release,
  as is the right press that opens it, so no event reaches the shell or a
  mouse report. `View::focus` closes it.
- The context menu of macOS returns its choice as `Signal::Context` with the
  row index, which keeps `Signal` `Copy`. `App::context` keeps the
  `ContextMenu` with the `WindowId` it opened in, and `App::choose` runs the
  choice on that `View`, never on the focused one, then serves its request
  and calls `App::finish`.
- `App::window_event` serves `View::request` after every window event, so an
  action that a click or a key starts reaches `App` in the same event.
- `View::hover` changes only through `View::skim` and `View::grab`, and a
  frame is requested only when it changes, so a pointer move inside one part
  of the bar draws nothing. `View::enumerate` runs `View::skim`, because a tab
  that opens or closes moves the parts under a still pointer.
- `View::grasped` is the pane whose scroll position bar the last frame drew
  wider, and only `View::redraw` sets it, from `View::grasping`. `View::brush`
  asks for a frame only when the two differ, so a pointer move along the bar
  draws nothing. The wider bar covers every pixel that picks the narrow one up,
  because the two would otherwise take turns under a still pointer.
- `View::aim` takes the pointing hand over the close area and the new tab
  button from `View::hover`, and `View::redraw` runs `View::aim` after every
  frame, so the frame that a change of `View::hover` asks for also sets the
  shape, with or without the link modifier. `Grip::Holding` returns from
  `View::aim` first, so a held tab keeps `CursorIcon::Grabbing`.
- A key press that types into the tab pays one comparison for hiding the
  pointer: `View::conceal` acts only while `View::hiding` is
  `Hiding::Armed`, and calls `Window::set_cursor_visible` once per hide.
  Keep the setting check out of `View::key`. `View::arm`, which `View::new`
  and `View::apply` call, arms it while the setting is on and shows a hidden
  pointer while the setting is off, and `View::expose`, at the start of
  `View::point` and `View::press`, shows a hidden pointer and arms it again,
  so no path leaves the pointer hidden with the setting off.
- `View::show` calls `Window::set_cursor` only when the shape differs from
  `View::icon`. A pointer move without the link modifier never looks a link
  up, and with it asks for a frame only when `View::spot` changed, so the
  link lookup runs at most once per cell. `View::aimed` takes the point under
  the pointer before it locks the terminal for `Term::link_at`, because
  `View::pointed` locks it too and the mutex is not reentrant. The guard of
  `Session::term` in the middle of an expression lives until the end of the
  statement, so an argument after it never calls a method that locks the same
  session.
- `Ask::Rename`, `Ask::Close`, `Ask::Tab`, and `Ask::Paste` name the pane by its session
  id, so a pane that moves or closes in between never takes the answer of
  another, and `View::forget` drops each when that pane closes. `Ask::Close`
  closes that pane, and `Ask::Tab`, the question of the close button in the
  tab bar, closes the tab with every pane. `Ask::Host`
  holds the address it saves instead, so its answer stays valid after the
  tab closes.
- Every paste into a tab goes through `View::fetch` and `View::pasted`: the
  Paste action of the shortcut, the menu bar, the context menu, and the
  command palette through `View::paste`, and the middle click on Linux
  through `View::paste_primary`. While `Config::paste` has `confirm` set,
  `View::pasted` puts `Ask::Paste` with the text, its line count, and the
  held keys in `View::ask` instead of sending text that `unsafe_lines` finds
  a control character other than `\t` in, unless the tab has
  `Modes::BRACKETED_PASTE`, and moves the focus to the pane with `View::visit` first when another one is
  active. Enter sends the text and then the keys to that tab through
  `View::pour`, whose `typed` reads the mode again, and Escape drops both.
  `View::pour` is the one place where a paste reaches a tab, and it returns
  the view of that tab to the bottom first. While `View::ask` holds
  `Ask::Paste`, `View::fetch` returns at its start, and a paste of the same
  tab that was already on its way adds only its held keys to the question,
  so a second paste never replaces the question and never reaches the tab
  before Enter or Escape. A new way to paste calls `View::fetch`.
  `View::type_text` never asks, because Run Command Again and a dropped file
  are not pastes. `dartel send --paste` never asks either. Its request thread
  takes the bytes from `input::pasted`, as `typed` does, because a question
  in the window would leave the command without a reply until someone answers
  it.
- `dartel send --keys` encodes every key with `input::press` on its request
  thread, from the modes and the keyboard flags that it reads under one lock of
  the `Term`, and sends the bytes of all keys as one input. A key without a
  sequence in that mode fails the whole request before anything is sent.
  `input::press` calls the same `legacy::named`, `legacy::control_code`, and
  `dartel_keys::encode` as `input::encode` does for a key event, so a change of
  the encoding reaches both.
- The close request of a window and Quit Dartel on macOS ask on the banner
  before they close a busy tab. The close request runs `View::close_window`,
  and Quit Dartel is a menu item of its own that sends `Signal::Quit` to
  `App::quit`, never the predefined item of `muda`, whose `terminate:` ends
  the process without reaching `App`. Both call `Session::running` for every
  pane they would close, those of the inactive tabs included. `App::exit`
  empties `App::views`, so `App::finish` looks the window up with `get`.
- The blue dot of a tab, the question before closing a tab, a window, or
  Dartel, Run Command Again, the running field of `dartel list`, and
  `dartel wait` use one predicate, `Shared::running`, which is false once
  `ended` is set and otherwise `Term::running` or `Foreground::busy`. A
  remote session has no `Foreground`, so it rests on `Term::running` alone.
  `Session::running` and
  `Handle::running` call it and add nothing. `Pane::running` takes it in
  `redraw` for a shown pane and in `wake` for a hidden one, the close
  paths and Run Command Again call it at the moment they act, and a request
  thread of the control socket calls it with the `Term` it locked for `list`
  and for each look of `wait`. The one exception is a `wait` that starts
  while `Handle::settled` is false, the wait for the command of a `send`, an
  `open`, or a `split`, which reads `Term::running` alone, so that command
  ends it even while a shell started inside the tab holds the foreground.
  A `wait` with a condition also ends when it is met, `--text` through
  `Term::watch`, `--idle` through `Shared::fed`, and `--password` through
  `Foreground::hides_input`, which calls `tcgetattr` on the request thread
  after it has unlocked the `Term`. `Shared::feed` raises `fed` before it
  unlocks, so text and count of one look belong together, and
  `Handle::send` stores `Shared::viewed` before the input is sent, so a new
  way to send input for a request goes through `Handle::send`.
  `Foreground::busy` calls `tcgetpgrp`, so it runs only on the UI thread and
  on the request threads, and only after `Term::running` was found clear,
  never on the reader thread, in the parser, or from a timer of the UI
  thread. A command that prints nothing therefore shows its dot at the next
  frame or wake-up of its tab, and no timer wakes an idle process to find it
  sooner.
- `run` and `wait` rest in `Handle::rest`, which waits on `Shared::changed`
  with the lock of the `Term`. A change that can end their rest is made under
  that lock and followed by `notify_all`, or the rest lasts its 100 ms.
  `Shared::tell` does this for the output that `Shared::feed` parses, and
  `Shared::end` for the end of a session, so set `ended` only through it.
  `notify_all` is a system call even when nobody waits, so the reader thread
  calls it only when a shell mark moved or `Shared::awaited` was set, never for
  every read. A `wait` that wakes for output that carries no mark returns only
  when `Handle::reads_keys` finds the shell at its command line, because a
  loop of the shell prints between two programs while none holds the
  foreground.
- `dartel run` types only at an input line that `Term::input_line` calls
  empty, and `Link::enter` arms the trace under the same lock as that check.
  Keep the check before every byte that it types, because the user may be
  typing in the tab. `Link::run` calls `Term::untrace` on every way out, since
  a trace that stays would refuse every later `run` in that tab.
- The reader thread alone decides whether a tab stays open after its shell
  exits. It fills `Shared::held` from `Leader::wait` and `Shared::hold`
  before it sets `ended`, and the UI thread and the request threads only read
  `held`, so a request never sees a tab as closed that the window keeps.
  `Leader::wait` passes `WNOWAIT`, so the shell stays a zombie until
  `Session::close` reaps it with `try_wait`. The control socket and
  `App::find` use `Session::closing`, which is `ended` without `held`, and
  `wait` answers a held tab with its exit code before it reads the `Term`,
  except that a `wait --text` looks at the text once more first when the
  reader thread did not panic.
  A remote session fills `held` through `Shared::finish` in the same order,
  from the `Exit` of the host on its reader thread, or with `Exit::Code(1)`
  through `Shared::fail` on the thread that met a failure. Every
  `dartel-read` thread runs its loop inside `Shared::panicked`, which fills
  `held` with `Ending::Panicked` in the same order whatever `Shared::hold`
  says, because a tab that closed would never show where the report is.
- Every path that ends a session calls `Term::end_command` before it sets
  `ended`, so `dartel history` of a held tab shows no command as running.
  `Shared::finish` passes the exit code of the shell, and
  `Shared::panicked` and `Shared::fail` pass none. The first call ends the
  command, and a later one changes nothing.
- After a panic of the reader thread the `Term` may break the invariants its
  methods rely on, so `Session::report` writes to it through `recover`,
  which resets it and writes again when the first write panics. A panic there
  would end every window, because `View::end` runs on the UI thread.
- A remote session connects on its `dartel-remote` thread, never on the UI
  thread, and `Session::connect` returns before the first byte is sent. The
  key of the host is checked against `known-hosts.txt` before any frame is
  written, and no error, `Debug` form, or text in the tab holds a secret
  key. Closing its tab sends `Detach` and shuts the writer down, and never
  `Kill`, so the shell stays on the host.
- `View::select` calls `View::wake` for each shown pane of the tab that leaves
  the foreground, and `View::enlarge` for each pane that it hides.
  A wake-up that arrived while that pane was shown waits for a frame, the
  frame no longer draws the pane, and the reader thread sends no
  `Signal::Wake` while `wake_pending` is set, so only this read clears it. A
  new path that hides a pane calls `View::wake` for it.
- `App` holds one `View` per window, and each `View` owns its window, `Gpu`,
  `Scene`, and tabs. The `Gpu` of every window holds the same `Graphics`, the
  wgpu device and the glyph atlases, through an `Rc`, and `Common::graphics`
  keeps only a weak reference, so the device closes with the last window. Session ids come from one counter in the `Common` that
  `App` shares with every `View`, so an id names one session in the whole
  process, and the control socket names tabs by these ids.
  `Signal::Wake` and `Signal::Exit` reach the `View` that holds the session,
  and a `WindowEvent` reaches the `View` whose window has its `WindowId`. A
  `View` asks `App` for work on other windows through `View::request`.
- The font size in use lives in `Common::font_size`, and `View::config` keeps
  `font.size` of the settings. A font size action only sets `Request::Zoom`,
  and `App::zoom` sets the shared size and runs `View::zoom` on every `View`,
  so the shortcut, the menu item, and the command palette change every window
  together, and a new window builds its `Scene` at that size. `App::apply`
  sets it only when `font.size` changes. A save, the state file, and the
  settings window read `Config`, so the zoomed size is never written.
- `Pane::mode` holds the search prompt or copy mode, and at most one of them.
  Key events, the frame, and the overlay check that one field, and the work
  of copy mode runs only inside the arm for `Mode::Copy`, so a pane without
  copy mode pays no more checks per frame or per key than a tab without the
  search prompt did. `CopyMode` keeps a `Stamp` from `Grid::stamp` and asks
  `Grid::scrolled_since` on every frame and before every key how many rows
  entered the scrollback and how many left it since then. The answer is
  `None` when the screen size or the history limit differs from the stamp or
  the history is shorter than it was, which covers a resize, an erase of the
  saved lines, and the switch to the other screen, and copy mode then only
  keeps its points inside the grid. `Grid::scrolled` counts every row that
  leaves the top of the screen, so more rows than the grid holds between two
  stamps are counted in full. The search prompt keeps a `Finder` and runs
  `Term::follow` on every frame and before every key, under the same lock as
  the frame, so the matches it draws belong to the rows of that frame, and
  `Finder::scan` runs outside the lock. A scan starts at the last row and goes
  back, and the `Finder` keeps the current match as an offset in its text and
  not as an index, because matches are added before and after it. A path that
  moves the view, the wheel, a page or prompt jump, a selecting drag, and Run
  Command Again, calls `View::settle_pane` or `View::settle` first, so rows that
  arrived before the move are never counted against the view after it.
- `crash::install` runs before `run` starts any thread, so a panic on any
  thread of the window appends its message, location, thread name, and
  backtrace to `crash.log` next to the state file, and then the previous hook
  prints the message. The hook works only while a thread panics, so it costs
  nothing on the hot paths. `crash::log` is the one place that names the file,
  for the hook and for the line that `View::end` writes.
