# Invariants of Threads, Windows, Tabs, and the Control Socket

- The reader thread parses into `Term` while it holds the mutex. Keep the work
  under that lock short and never block on I/O there. The request threads of
  the control socket lock it through a `Handle`, copy what they need, and
  unlock before they write to the socket.
- The UI thread never waits on the control socket. A request thread reaches
  `App` only by sending a `Call` on the channel and `Signal::Control`
  through the event loop proxy, and the `Call` carries the sender of its
  reply. `App::answer` clones handles, opens, selects, closes, and renames
  tabs, and does nothing that waits. `Signal` stays `Copy`, so a new request
  that needs the windows adds a `Call` variant, not data in `Signal`.
- A tab label and the window title show `Tab::heading`, which is
  `Tab::named` while `dartel title` has set it and `Tab::title`, the title of
  the shell, otherwise. `Tab::title` follows the shell while `Tab::named` is
  set, so clearing it shows the current title of the shell.
- `App` holds a `Control` exactly while `Config::control` is on and the socket
  could be opened, and `App::steer` runs in `App::new` and after every
  `App::apply`. Dropping a `Control` connects to its own socket to wake the
  accept and then removes the file, so a `Control` is never replaced while
  another one lives at the same path. `App::finish` drops it before the event
  loop exits. `Common::socket` holds its path, which every new shell gets as
  `DARTEL_SOCKET`.
- OSC 52 writes and queries run on one `dartel-clipboard` thread per process,
  never on the UI thread or the reader thread, because `clipboard::read` and
  `clipboard::write` wait for a platform command. That thread runs the jobs of
  every session one at a time in the order `clipboard::submit` received them.
  The reader thread takes the write and the query after each read, next to
  the reply bytes, and submits the write before the query after it unlocks.
  `Outbox` keeps one write and one query of one read. The UI thread has no
  part in OSC 52, so neither waits for a frame, and a window that is not
  drawn still copies and answers. Copies the user starts in the window stay
  on the UI thread.
- Every tab is resized with the window, and `Scene::invalidate` runs when the
  active tab changes, because `Scene` caches the rows of one `Term`.
- `View::labels` and `View::states` hold one entry per tab, and
  `View::arrange` rebuilds both after a tab opens or closes, because
  `View::wake` indexes them by the position of the tab.
- `View::select` calls `View::wake` for the tab that leaves the foreground.
  A wake-up that arrived while that tab was active waits for a frame, the
  frame now draws another tab, and the reader thread sends no
  `Signal::Wake` while `wake_pending` is set, so only this read clears it.
- `App` holds one `View` per window, and each `View` owns its window, `Gpu`,
  `Scene`, and tabs. Session ids come from one counter in the `Common` that
  `App` shares with every `View`, so an id names one session in the whole
  process, and the control socket names tabs by these ids.
  `Signal::Wake` and `Signal::Exit` reach the `View` that holds the session,
  and a `WindowEvent` reaches the `View` whose window has its `WindowId`. A
  `View` asks `App` for work on other windows through `View::request`.
- `crash::install` runs before `run` starts any thread, so a panic on any
  thread of the window appends its message, location, thread name, and
  backtrace to `crash.log` next to the state file, and then the previous hook
  prints the message. The hook works only while a thread panics, so it costs
  nothing on the hot paths.
