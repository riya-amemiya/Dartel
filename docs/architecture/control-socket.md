# Control socket

While `Config::control` is set, `App` holds a `Control`, which owns the
socket file `control-PID.sock` in the directory of the state file and a
`dartel-control` thread that accepts connections on it. Each connection gets
a short-lived `dartel-request` thread. The `list`, `stats`, `read`, `history`,
`screenshot`, `send`, `open`, `split`, `run`, `wait`, `focus`, `close`,
`title`, and `connect` subcommands of the same binary are the clients. `dartel-control`
holds `Request`, `Reply`, their wire format in `wire`, and the clients in
`remote`, and the `dartel` crate holds the socket and its threads. The reload
socket `reload-PID.sock` in the same directory is open whatever
`Config::control` says, carries no data, and has a `dartel-reload` thread of
its own and a short-lived `dartel-notify` thread for each load or settings
change, which [Settings](settings.md) describes.

```mermaid
sequenceDiagram
    participant CLI as dartel subcommand
    participant Request as dartel-request thread
    participant UI as UI thread
    participant Term as Term behind a Mutex
    participant PTY as master side of the PTY
    participant Write as dartel-write thread

    CLI->>Request: NUL-separated fields, then shutdown of the write side
    Request->>Request: Gate::admit compares Request::reach with control.scope, and asks Call Tabs for the tab with "opened"
    Request->>UI: Call Tabs, Screenshot, Open, Split, Focus, Close, Title, or Connect on the channel, then Signal Control
    UI-->>Request: one Entry per pane with a Handle, a Snapshot, a new id, or the next id for a missing tab
    Request->>Term: lock, take the text, the title, the state, or the modes, unlock
    Request->>PTY: tcgetpgrp through Foreground for list and wait, while the Term is locked and Term::running is clear
    Request->>PTY: tcgetattr through Foreground for wait with --password, with the Term unlocked
    Request->>Write: bytes of the text, the keys, the paste, or the command through the Handle
    Request-->>CLI: ok, lost, ended, timeout, report, or error line, then the payload until EOF
```

- `Signal` stays `Copy`. A request that needs the windows sends a `Call` on
  an mpsc channel that `App` drains when `Signal::Control` arrives, and the
  `Call` carries the sender of its own reply. `Call::Tabs` returns an `Entry`
  for every pane of every tab, and a tab without a split has one. An `Entry`
  holds its window number, tab number, whether it is active, which holds for
  the pane with the focus of the active tab,
  whether its window is the one that `App::near` picks, which has the focus
  or had it last, the title that `dartel title` set in `Entry::title`, the
  selected text in `Entry::picked`, and a `Handle`, and
  the id the next session will take, so an id below it names a closed tab.
  `Call::Open` opens a tab through `View::open` and returns its id, with
  `Place::Background` when `Opening::background` is set, which
  [Tabs](tabs.md) describes. `wire` writes such a request with
  `open-background` as its first field and the other fields of `open`.
  `Call::Split` carries a `Splitting` with the id of the pane to split, the
  side, the directory, the input, and whether the focus stays.
  `App::split_pane` answers with the next id when no pane has the id, as the
  calls below do, and with an error text when `View::roomy` finds the pane too
  small or the shell does not start. Otherwise it takes the directory of the
  split pane when none was given, opens the pane through `View::split`, which
  [Panes](panes.md) describes, and returns the id of its session. The active
  tab of the window stays. `wire` writes the request with `split` as its first
  field, then the id, `1` or `0` for the lower half, `1` or `0` for a focus
  that stays, and then the directory and the input as `open` writes them.
  `Call::Connect` carries a `Connecting` with the host, the port when one was
  given, and the tab of `DARTEL_SESSION`, fills a missing port with
  `Config::remote.port`, opens a tab through `View::connect` in the window
  that `Call::Open` would pick, and returns its id at once, before the
  connection, which [Remote mode](remote.md) describes.
  `Call::Focus`, `Call::Close`, and `Call::Title` carry the session id and
  reply with `Ok(())`, or with `Err` holding the id the next session will
  take when no open tab has the id, and the request thread turns that into
  the same message as `Call::Tabs`. The UI thread only clones handles, draws
  a pane for `screenshot`, and opens, splits, selects, closes, and renames
  tabs, so a slow or silent client never holds it.
- `Config::control_scope` says what the socket allows, and `control/gate.rs`
  is the one place that checks it. `Control` and every `Link` share a `Gate`,
  an atomic byte with the `Scope`, and `App::steer` stores a new value in it
  with `Control::limit`, so a change applies to the next request without
  closing the socket. `Request::reach` in `dartel-control` classifies a
  request as `Reach::Tabs` for `list`, `stats`, and `read --selection` without an
  id, `Reach::Read` or `Reach::Change` with the id of the tab, which `split`
  is with the id of the pane that it splits, or `Reach::Open` for a new tab. It
  matches every variant without a wildcard arm, so a new request does not
  compile until it has a class. `Gate::admit` refuses with the text of the
  error, or wraps the request in an `Admitted`, whose field is private to
  `gate.rs`, and `Link::serve` takes nothing else, so no request reaches a
  tab without the check. The entries of `Tabs` are private there too.
  `Gate::entries` returns the ones that the scope shows, for `list`, `stats`, and
  `read --selection` without an id, and `Tabs::entry` returns the one tab that
  a request names.
- `Shared::opened` marks a session that the socket opened. `Handle::claim`
  sets it in `App::open_tab`, `App::split_pane`, and `App::connect_tab`, on the
  UI thread before
  the id is sent, and nothing clears it. With `Scope::Opened`, `Gate::admit`
  reads it through one `Call::Tabs`, and with the other scopes it asks
  nothing. An unknown or a closed tab keeps its own message there.
- `Shared::typed` marks a session that got input through a `Handle`, which
  only the control socket uses. `Handle::send` sets it for bytes that are not
  empty, once the session has not ended, and nothing clears it. The first such
  `send` of a tab also sends `Signal::Wake`, so the mark that
  [Tabs](tabs.md) describes shows without waiting for output of the tab.
- `screenshot` sends `Call::Screenshot`, and `View::shoot` answers it on the UI
  thread with a `Snapshot`. It locks the `Term` of the pane, composes it with
  `Scene::portray`, unlocks, and starts the drawing with `Gpu::shoot`, which
  [Rendering](rendering.md) describes, without a wait for the GPU. The
  `Shot` in the reply holds the buffer that the GPU fills. The request thread
  waits for it in `Shot::read`, writes the pixels as a PNG with
  `dartel_png::encode`, and answers with the bytes of the PNG, which the
  client saves to the file. While the program holds a synchronized update, the
  reply is `Snapshot::Updating`, and the request thread asks again after 5 ms,
  until `SYNC_TIMEOUT` has passed and the call says that it is late. The call
  leaves `Damage`, `wake_pending`, and the bell of the `Term` to the next
  frame of the window.
- `stats` answers with `ok` and then, in `Link::stats`, with a block of lines
  for each second until a write fails or the socket closes, so its request
  thread lives as long as its client, and the client copies the lines to
  standard output as they arrive. While a `load::Watch` exists, `load::now`
  gives the time, and otherwise `None`, which records nothing. The `Meter` of
  `Shared` gets the time of each lock in which the reader thread parsed, with
  the bytes, the `Frames` of a `View`, which every `Entry` carries, the times of
  `View::redraw` up to `Scene::flush` and from there to the end of `Gpu::draw`,
  the time from a key to the next `Signal::Wake` of its pane, and the time from
  there to the end of the frame, and `load::TURNS` the time from `new_events` to
  the end of `about_to_wait`. A `Meter` is a ring of 16 sums, one for each
  second since the first measurement, and `Meter::sum` reads the seconds that
  ended since the last block without clearing them, so several clients read the
  same values. `processes::Table::read` lists every process with its parent, its
  CPU time, and its resident memory, from `/proc` on Linux and from `ps` on
  macOS. `Table::shares` takes the CPU time that each process used since the
  table before, and adds it to Dartel, to the tab whose shell, named by
  `Foreground::shell`, is the process or one of its ancestors, or to the rest.
- `focus` selects the tab, and in a split tab the pane, through `View::visit`
  and calls `focus_window` on its window. `close` sends its reply first and then closes the tab through
  `View::close`, which closes one pane of a split tab, and `App::finish`, as the
  Close Pane or Tab action does once it
  closes, without the question for a running command, so the last tab of the
  last window ends the event loop. `title` replaces control
  characters with spaces and keeps the text in `Tab::named`, and an empty
  text clears it. `list` prints `Entry::title` when it is set and
  `Term::title` otherwise, and `Handle::running` in its running field. The
  `Term::visible_lines` rows that a tab shows start `Term::display_offset`
  rows above the first row after the scrollback, and `list` reads them, the
  count of all rows, and the other fields of a tab under one lock.
- A `Handle` is a clone of the `Arc` that the threads of a session share and
  of the sender of its writer thread. A request thread locks the `Term`
  through it, copies what it needs, and unlocks before it writes to the
  socket. It does not set `frame_waiting`, which belongs to the UI thread.
- The `Arc` holds `Shared`, which keeps a `Foreground` that
  `Pty::foreground` made at the start of a local session: a copy of the
  master side of the PTY and the pid of the shell. A remote session has
  none, and `Foreground::busy` never runs for it. `Handle::running` and
  `Session::running` both call `Shared::running`, which is false once
  `ended` is set and otherwise `Term::running` or `Foreground::busy`, so the
  running field of `list`, the blue dot of a
  tab, the question before closing, Run Command Again, and every `wait`
  except one for the command of a `send`, an `open`, or a `split` use one
  check.
  A request thread calls it with the `Term` it has locked, and
  `Foreground::busy` calls `tcgetpgrp` only when `Term::running` is clear, so
  a request reads the foreground process group without the UI thread, and
  still unlocks before it writes to the socket.
- `read` takes the span of `Term::tail`, the last lines up to the last row
  with text, and copies it with `Term::text`. `read --output` copies
  `Term::last_output`. `read --json` sends `Request::Screen` and prints what
  `Term::screen_json` writes, which
  [Terminal state](terminal-state.md#screen-as-json) describes. `read
  --visible` copies the rows between the same bounds as `list` with
  `Term::text`. `send` puts the bytes on the channel of the writer thread, as
  a key press does. `send --keys` arrives as `Request::Keys` with the names of
  the keys, which the client has already parsed as `Shortcut`s, so an unknown
  name fails before the socket is opened. The request thread reads
  `Term::modes` and `Term::keyboard` under one lock, joins the bytes of
  `input::press` for every key, and sends them as one input, or answers with
  the first key that has no sequence in that mode and sends nothing. `send
  --paste` arrives as `Request::Paste` and becomes the bytes of
  `input::pasted`, with `input::press` of Enter after them for `--enter`.
  `open` and `split` write the command line to the new session right after
  `Session::spawn`, and the PTY keeps it until the shell reads it.
- `read --position` arrives as `Request::Position` and answers with
  `Term::position` on a line before the text. `read --since` arrives as
  `Request::Since` and answers with the next `Term::position` on a line before
  the text of `Term::since`, which
  [Terminal state](terminal-state.md#output-since-a-position) describes. The
  request thread takes the text and the position under one lock, so no output
  falls between them. The window keeps nothing about a reader, so any number
  of readers follow one tab.
- `read --selection` prints an `Entry::picked`. `View::keep` copies the
  selected text into `Pane::kept` with the time when a selection ends, on the
  left release, on y or Enter of copy mode, and when the command palette
  selects a line, and only while `Common::socket` holds a path. The highlight
  in `Pane::selection` goes away on a key press, on a new layout, and when copy
  mode ends, and its rows move with the output, so the copy is what a client
  reads. A click in the text clears it. `View::picked` clones the `Arc` of the
  copy as `Picked::Kept`. While copy mode has a mark, it settles the
  selection and returns it as `Picked::Marked`, and the request thread reads
  its text from the `Term`, so the UI thread copies no text for a request.
  Without an id, the request thread takes the entry with the least
  `Picked::age` among those of `Gate::entries`.
- `run` arrives as `Request::Run` with the command and the timeout, and one
  request thread does all of it, in `Link::run` of `control/run.rs`.
  `Link::enter` locks the `Term` every 100 ms for up to 5 seconds until
  `Term::input_line` is `InputLine::Empty`, and under the same lock takes the
  bytes to type and calls `Term::trace`. It answers with an error at once
  while a command runs, and after the 5 seconds with the reason that `unready`
  names. A tab that got input whose command has
  not ended, so `Handle::settled` is false, has to be ready in two looks in a
  row, because the shell may not have read that input yet. `keystrokes` wraps
  the command in the markers of a bracketed paste and adds a carriage return,
  so the shell takes several lines as one command line and runs no completion
  for a tab character. While the shell has bracketed paste off, a command with
  a newline or a tab is not typed. `Link::follow` then reads `Term::stage`
  until the trace is settled, the timeout passes, the shell exits, or the
  socket closes, and rests in `Handle::rest` between two looks, so it looks
  again as soon as the stage changes. A command that
  has printed no `C` after 5 seconds, or whose shell shows a new prompt
  without one, as for a syntax error, is an error. The output comes from the
  trace, which
  [Shell marks](shell-marks-links-and-the-working-directory.md) describes, and
  not from `Term::last_output`, so a command that the user starts right after
  it changes nothing. `Link::run` calls `Term::untrace` whichever way it ends.
  A second `run` in the same tab finds a stage other than `Stage::Idle` and is
  refused as for a running command.
- `history` sends `Request::History`, and the request thread writes one line
  for each `Command` of `Term::commands` with `entry` of `control/history.rs`,
  which turns the start into a date and a time in UTC without a time zone
  library. `read --command` sends `Request::Command` and prints
  `Term::command_output`. When that gives nothing, the message tells a number
  that `Term::commands` still lists, whose output is gone, from a number that
  the tab does not know. [Shell marks, links, and the working
  directory](shell-marks-links-and-the-working-directory.md) describes the
  record of commands. A command that still runs when the session ends is ended
  through `Term::end_command`, by `Shared::finish` with the exit status of the
  shell, or 128 plus the signal, and without a code when the reader thread
  panicked or a remote session failed.
- `Handle::rest` is the pause between two looks of `Link::follow` and
  `Link::wait`. It waits on the `Condvar` `Shared::changed`, which belongs to
  the lock of the `Term`, for at most 100 ms, and returns early when the
  condition of its caller holds or the session has ended. The reader thread
  compares `Term::stage`, `Term::running`, and `Term::finished` before and
  after each part of the output that it parses, and notifies `changed` when
  one of them moved, and `Shared::end` notifies it with the end of a session.
  So `run` and `wait` answer when the mark that ends the command arrives. The
  100 ms remain for everything that no output tells: the closing of the
  socket, and a foreground process group that changes in silence.
- `Link::wait` in `control/wait.rs` locks the `Term` at each look to read the
  running state, `Term::last_status`, and `Term::finished`, the count of
  `OSC 133 ; D` marks, and stops when the command ends, a condition of its
  `Until` is met, the timeout passes, the shell exits, or the socket closes.
  For a tab that `Session::held` keeps open, it answers with the exit status
  of the shell, or 128 plus the signal, as soon as it has read `ended` as set,
  because the reader thread fills `held` before it sets `ended`. It reads
  `ended` before it looks at the text, so the last text of a shell still ends
  a wait for it. `list` reports `0` as running
  for a tab whose session has ended, and `send` to a held tab fails with
  `the process in tab ID has exited`. For a tab whose reader thread
  panicked, `wait` answers 1 and `send` fails with
  `the thread that reads the output of tab ID panicked`. `Handle::send` keeps the count at the time of
  the input, and `Handle::settled` holds a `wait` until the count has moved
  past it, so a `wait` right after `send`, `open`, or `split` does not end
  before the shell starts the command. A `wait` that finds the count still at
  the input when it starts reads `Term::running` alone, so the command of that
  input ends it even while a shell started inside the tab holds the foreground
  and `Foreground::busy` stays set. Any other `wait` reads `Handle::running`, so
  it waits for a program that holds the foreground without shell integration,
  and a shell started inside the tab holds it until that shell exits. Without
  shell integration the count never moves, so a `wait` after `send`, or after
  `open` or `split` with a command, lasts until its timeout.
- Without shell integration no mark tells the end of a program, but the shell
  prints its prompt right after it. A `wait` that reads `Handle::running`
  therefore sets `Shared::awaited`, which makes the reader thread notify
  `changed` for the next output as well and clears itself with that. It is
  set again only after 5 ms, so a flood of output wakes the request thread at
  most once in that time. Such a wake-up ends the `wait` only when no command
  runs and either `Term::finished` has moved or `Handle::reads_keys` finds the
  terminal with `ICANON` off, as bash, zsh, and fish turn it while they read a
  command line. A loop of the shell that prints between two programs leaves
  `ICANON` on, so only a look after 100 ms can find it without a program.
- `Until` holds the conditions of `wait`, `--text`, `--idle`, and
  `--password`. A met condition answers `Reply::Success` with its name. The
  end of the command answers `Reply::Success` without a condition and
  `Reply::Ended` with one, so a client tells the two apart by the exit status.
  - `--text` looks with `Term::watch`, which
    [Terminal state](terminal-state.md#text-that-a-wait-looks-for) describes,
    for text that is not in a `Viewed`: the rows a request thread has seen,
    with the value of `fed` at that look. `Handle::send` stores a `Viewed` in
    `Shared::viewed` before the input reaches the shell, so text printed
    before the `wait` starts is found, and a `wait` that finds its text stores
    the rows up to the end of that text, so the next one goes on behind it.
    The first `wait` in a tab without a `Viewed` stores one itself. When `fed`
    has not moved since the last look, `Viewed::look` only takes the rows as
    they are, so the reflow of a resize makes no old text new. The reader
    thread raises `fed` while it still holds the lock of the `Term`, so the
    rows and the count of one look belong together.
  - `--idle` ends when `fed` has not moved for the given time, counted from the
    start of the `wait`. The rest between two looks is cut to the time left.
  - `--password` asks `Foreground::hides_input`, which reads the attributes of
    the terminal with `tcgetattr` from the master side. It is true while
    `ECHO` is off and either `ICANON` or `ECHONL` is on. `sudo`, `ssh`, and
    `getpass` read a line with `ICANON` on, and the `sudo` of sudo-rs reads key
    by key with `ECHONL` on, while a line editor and a full-screen program
    turn off all three. Two looks in a row have to agree, because a program
    can turn off the echo for a moment while it changes the attributes. A
    remote session has no `Foreground`, so the request fails there.
- Once the first row of the last output has left the scrollback,
  `Term::last_output` gives nothing, and `Keeper::read` in `output.rs` answers
  `read --output` from the bytes that the reader thread has kept. Under the lock
  of the `Term` it takes a copy of the `Replay` that the output starts from, the
  sizes that the tab had, and the bytes that are still in memory, and, past the
  limit of 16 MiB, the text of the rows after the cut. `Link::output` then waits
  with `Output::wait` until the `dartel-output` thread has written the other
  bytes, and fails with the reason when it could not. `Answer::write` sends
  `ok` and calls `Output::write`, which reads the file in blocks of 256 KiB,
  feeds them to the `Replay`, and sends the text of each block, so parsing the
  output a second time happens on the request thread and only for a request.
  [Threads and data flow](threads-and-data-flow.md) describes the file and
  [Terminal state](terminal-state.md#replay-of-an-output) the `Replay`.
- The client reads the first line of a reply and then the payload into memory
  until EOF before it prints anything, so a pager that stops reading the
  output of `dartel read` does not run into the write timeout of the socket.
- The socket opens in `Early::start`, before the shell of the first tab and
  the event loop, because that shell gets its path as `DARTEL_SOCKET`. A
  request that arrives before the event loop runs waits in `Waker::control`.
  It also opens in `App::new` and after every `App::apply`, the path of a
  load and of a change in the settings window, when the setting is on and no
  `Control` exists, and closes when the setting is off. Dropping `Control`
  sets its stop flag, connects to the socket once so that the blocked accept
  returns, and removes the file. `App::finish` drops it before the event loop
  exits.
- The socket file is created with mode 0600 after a leftover file at the same
  path is removed, and the directory is created with mode 0700 when it is
  missing. The path of the open socket is kept in `Common` beside the session
  counter, and `View::open` passes it to `Starter::login_shell` of
  `dartel-pty`, or to `Starter::program` for the program of `shell.program`, with the session
  id, which sets `DARTEL_SOCKET` and `DARTEL_SESSION`.
- A request is read with a timeout of 10 seconds and a limit of 16 MiB. A
  reply starts with `ok`, `lost`, `ended`, `timeout`, `report`, or `error` and a
  message on one line, and the payload of every reply but `error` follows until
  the end of the stream. `lost` answers only `Request::Since`, when lines
  written after its position left the scrollback before the read, and `ended`
  only a `Request::Wait` with a condition, when the command ended first.
  `report` answers only `Request::Run`. Its line holds the exit status, nothing
  without one, or `running` after the timeout, then the duration in
  milliseconds, and `1` when the start of the output has left the scrollback or
  `0` otherwise, and its payload is the output.

```mermaid
flowchart TD
    cli["dartel list, stats, read, history, screenshot, send, open, split, run, wait, focus, close, title, or connect"] --> parse["Parse the arguments into a Request"]
    parse --> find{"--socket, DARTEL_SOCKET, or one control-*.sock in the state directory"}
    find -- none or several --> fail["One line on standard error, exit 1, or 125 for run"]
    find -- found --> connect["Connect, write the Request, shut down the write side"]
    connect --> reply{"First line of the reply"}
    reply -- ok --> out["Payload to standard output, for stats as it arrives, or to the file of screenshot, exit 0"]
    reply -- lost --> gone["Payload to standard output, a warning on standard error, exit 0"]
    reply -- timeout --> late["Payload to standard output, exit 2"]
    reply -- ended --> early["Payload to standard output, exit 3"]
    reply -- report --> ran["Payload to standard output, the status and the duration on standard error, exit with the status, 124 while the command runs, or 125 without a status"]
    reply -- error --> fail
```
